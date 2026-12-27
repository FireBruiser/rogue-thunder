//! Direct War Thunder unpacked propeller air combat map catalog, async level
//! loader, spatially-batched rendinst/foliage renderer, and exact 1:1 terrain
//! elevation collision (`TerrainElevation`).
//!
//! Covers **all 61 War Thunder WWII & Propeller Air Combat maps** (33 Historical
//! WWII Air RB maps + 12 prop-era `air_*` maps + all 16 Air AB prop maps)
//! unpacked directly from `<WT_GAME_DIR>/levels/*.bin`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, mpsc};

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, Face, TextureDimension, TextureFormat};

use rewrite_bridge::{AlphaMode as RbAlphaMode, Image as RbImage, Scene, SceneModel};
use wt_unpack::bridge::WarThunder;
use wt_unpack::scene::{SceneLeaves, SceneOptions, TerrainElevation};

use crate::roguelike::{RoguelikeRun, RunPhase};
use crate::world::{Ground, WorldEntity};
use crate::wt_assets::WtProvider;

/// Theater / mode category for War Thunder propeller air combat maps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WtMapTheater {
    WesternEurope,
    Mediterranean,
    EasternFront,
    PacificAsia,
    ArcadeProp,
}

impl WtMapTheater {
    pub const ALL: [WtMapTheater; 5] = [
        WtMapTheater::WesternEurope,
        WtMapTheater::Mediterranean,
        WtMapTheater::EasternFront,
        WtMapTheater::PacificAsia,
        WtMapTheater::ArcadeProp,
    ];

    pub fn label(self, cjk: bool) -> &'static str {
        match (self, cjk) {
            (Self::WesternEurope, true) => "西欧历史",
            (Self::Mediterranean, true) => "地中海/北非",
            (Self::EasternFront, true) => "东线历史",
            (Self::PacificAsia, true) => "太平洋/远东",
            (Self::ArcadeProp, true) => "街机螺旋桨",
            (Self::WesternEurope, false) => "Western Europe",
            (Self::Mediterranean, false) => "Med / N. Africa",
            (Self::EasternFront, false) => "Eastern Front",
            (Self::PacificAsia, false) => "Pacific / Asia",
            (Self::ArcadeProp, false) => "Air AB Props",
        }
    }
}

/// Metadata for one War Thunder propeller air combat map (`levels/<stem>.bin`).
#[derive(Clone, Copy, Debug)]
pub struct WtAirMapInfo {
    /// File stem in `levels/<stem>.bin`.
    pub stem: &'static str,
    /// Official War Thunder Simplified Chinese map name (zero-width spaces removed, SimHei-safe).
    pub name_zh: &'static str,
    /// Official War Thunder English map name (ASCII-clean).
    pub name_en: &'static str,
    pub theater: WtMapTheater,
}

/// **All 61 War Thunder Propeller Air Combat Maps** directly unpacked from `levels/*.bin`.
pub const WT_PROP_AIR_MAPS: &[WtAirMapInfo] = &[
    // ==================== WESTERN / NORTHERN EUROPE HISTORICAL (13) ====================
    WtAirMapInfo { stem: "britain", name_zh: "不列颠", name_en: "Britain", theater: WtMapTheater::WesternEurope },
    WtAirMapInfo { stem: "dover_strait", name_zh: "多佛海峡", name_en: "Dover Strait", theater: WtMapTheater::WesternEurope },
    WtAirMapInfo { stem: "air_normandy", name_zh: "法国海岸 (诺曼底)", name_en: "Coast of France", theater: WtMapTheater::WesternEurope },
    WtAirMapInfo { stem: "bulge", name_zh: "突出部", name_en: "Bulge", theater: WtMapTheater::WesternEurope },
    WtAirMapInfo { stem: "hurtgen", name_zh: "许特根森林", name_en: "Hurtgen", theater: WtMapTheater::WesternEurope },
    WtAirMapInfo { stem: "ruhr", name_zh: "鲁尔", name_en: "Ruhr", theater: WtMapTheater::WesternEurope },
    WtAirMapInfo { stem: "berlin", name_zh: "柏林", name_en: "Berlin", theater: WtMapTheater::WesternEurope },
    WtAirMapInfo { stem: "sector_montmedy", name_zh: "马其诺防线", name_en: "Maginot Line", theater: WtMapTheater::WesternEurope },
    WtAirMapInfo { stem: "norway", name_zh: "挪威", name_en: "Norway", theater: WtMapTheater::WesternEurope },
    WtAirMapInfo { stem: "air_denmark", name_zh: "丹麦", name_en: "Denmark", theater: WtMapTheater::WesternEurope },
    WtAirMapInfo { stem: "spain", name_zh: "西班牙", name_en: "Spain", theater: WtMapTheater::WesternEurope },
    WtAirMapInfo { stem: "air_pyrenees", name_zh: "山间峡谷", name_en: "Mountain Valleys", theater: WtMapTheater::WesternEurope },
    WtAirMapInfo { stem: "air_falklands", name_zh: "福克兰群岛", name_en: "Falkland Islands", theater: WtMapTheater::WesternEurope },

    // ==================== MEDITERRANEAN & NORTH AFRICA HISTORICAL (4) ====================
    WtAirMapInfo { stem: "tunisia", name_zh: "突尼斯", name_en: "Tunisia", theater: WtMapTheater::Mediterranean },
    WtAirMapInfo { stem: "sicily", name_zh: "西西里", name_en: "Sicily", theater: WtMapTheater::Mediterranean },
    WtAirMapInfo { stem: "malta", name_zh: "马耳他", name_en: "Malta", theater: WtMapTheater::Mediterranean },
    WtAirMapInfo { stem: "air_africa_desert", name_zh: "阿拉曼", name_en: "El Alamein", theater: WtMapTheater::Mediterranean },

    // ==================== EASTERN FRONT HISTORICAL (10) ====================
    WtAirMapInfo { stem: "stalingrad", name_zh: "斯大林格勒", name_en: "Stalingrad", theater: WtMapTheater::EasternFront },
    WtAirMapInfo { stem: "stalingrad_w", name_zh: "斯大林格勒·冬季", name_en: "Winter Stalingrad", theater: WtMapTheater::EasternFront },
    WtAirMapInfo { stem: "kursk", name_zh: "库尔斯克", name_en: "Kursk", theater: WtMapTheater::EasternFront },
    WtAirMapInfo { stem: "korsun", name_zh: "科尔孙", name_en: "Korsun", theater: WtMapTheater::EasternFront },
    WtAirMapInfo { stem: "krymsk", name_zh: "库班", name_en: "Kuban", theater: WtMapTheater::EasternFront },
    WtAirMapInfo { stem: "moscow", name_zh: "莫斯科", name_en: "Moscow", theater: WtMapTheater::EasternFront },
    WtAirMapInfo { stem: "mozdok", name_zh: "莫兹多克", name_en: "Mozdok", theater: WtMapTheater::EasternFront },
    WtAirMapInfo { stem: "mozdok_winter", name_zh: "莫兹多克·冬季", name_en: "Winter Mozdok", theater: WtMapTheater::EasternFront },
    WtAirMapInfo { stem: "air_ladoga", name_zh: "拉多加", name_en: "Ladoga", theater: WtMapTheater::EasternFront },
    WtAirMapInfo { stem: "air_smolensk", name_zh: "斯摩棱斯克", name_en: "Smolensk", theater: WtMapTheater::EasternFront },

    // ==================== PACIFIC, FAR EAST & SCENIC PROP AIR (18) ====================
    WtAirMapInfo { stem: "guadalcanal", name_zh: "瓜达尔卡纳尔岛", name_en: "Guadalcanal", theater: WtMapTheater::PacificAsia },
    WtAirMapInfo { stem: "guam", name_zh: "关岛", name_en: "Guam", theater: WtMapTheater::PacificAsia },
    WtAirMapInfo { stem: "honolulu", name_zh: "瓦胡岛", name_en: "Oahu", theater: WtMapTheater::PacificAsia },
    WtAirMapInfo { stem: "iwo_jima", name_zh: "硫磺岛", name_en: "Iwo Jima", theater: WtMapTheater::PacificAsia },
    WtAirMapInfo { stem: "midway", name_zh: "中途岛", name_en: "Midway", theater: WtMapTheater::PacificAsia },
    WtAirMapInfo { stem: "peleliu", name_zh: "贝里琉岛", name_en: "Peleliu", theater: WtMapTheater::PacificAsia },
    WtAirMapInfo { stem: "port_moresby", name_zh: "莫尔兹比港", name_en: "Port Moresby", theater: WtMapTheater::PacificAsia },
    WtAirMapInfo { stem: "saipan", name_zh: "塞班岛", name_en: "Saipan", theater: WtMapTheater::PacificAsia },
    WtAirMapInfo { stem: "wake_island", name_zh: "威克岛", name_en: "Wake Island", theater: WtMapTheater::PacificAsia },
    WtAirMapInfo { stem: "khalkhin_gol", name_zh: "诺门罕", name_en: "Khalkhin Gol", theater: WtMapTheater::PacificAsia },
    WtAirMapInfo { stem: "zhengzhou", name_zh: "郑州", name_en: "Zhengzhou", theater: WtMapTheater::PacificAsia },
    WtAirMapInfo { stem: "korea", name_zh: "朝鲜", name_en: "Korea", theater: WtMapTheater::PacificAsia },
    WtAirMapInfo { stem: "caribbean_islands", name_zh: "加勒比群岛", name_en: "Caribbean Islands", theater: WtMapTheater::PacificAsia },
    WtAirMapInfo { stem: "air_equatorial_island", name_zh: "波旁岛", name_en: "Bourbon Island", theater: WtMapTheater::PacificAsia },
    WtAirMapInfo { stem: "air_mysterious_valley", name_zh: "幽邃峡谷", name_en: "Mysterious Valley", theater: WtMapTheater::PacificAsia },
    WtAirMapInfo { stem: "air_southeastern_cliffs", name_zh: "擎天石柱", name_en: "Rocky Pillars", theater: WtMapTheater::PacificAsia },
    WtAirMapInfo { stem: "air_archipelago", name_zh: "热带海岸", name_en: "Tropical Coast", theater: WtMapTheater::PacificAsia },
    WtAirMapInfo { stem: "air_race_phiphi_islands", name_zh: "披披群岛", name_en: "Tropical Island", theater: WtMapTheater::PacificAsia },

    // ==================== ALL 16 AIR ARCADE PROPELLER MAPS (16) ====================
    WtAirMapInfo { stem: "arcade_ireland", name_zh: "爱尔兰", name_en: "Ireland", theater: WtMapTheater::ArcadeProp },
    WtAirMapInfo { stem: "arcade_alps", name_zh: "阿尔卑斯牧场", name_en: "Alpine Meadows", theater: WtMapTheater::ArcadeProp },
    WtAirMapInfo { stem: "arcade_mediterranean", name_zh: "希腊", name_en: "Greece", theater: WtMapTheater::ArcadeProp },
    WtAirMapInfo { stem: "arcade_norway_fjords", name_zh: "北欧峡湾", name_en: "Fjords", theater: WtMapTheater::ArcadeProp },
    WtAirMapInfo { stem: "arcade_norway_green", name_zh: "挪威·绿色山脊", name_en: "Green Ridge", theater: WtMapTheater::ArcadeProp },
    WtAirMapInfo { stem: "arcade_norway_plain", name_zh: "挪威·山麓", name_en: "Foothills", theater: WtMapTheater::ArcadeProp },
    WtAirMapInfo { stem: "arcade_africa_canyon", name_zh: "非洲峡谷", name_en: "Canyon, Africa", theater: WtMapTheater::ArcadeProp },
    WtAirMapInfo { stem: "arcade_africa_seashore", name_zh: "沙漠海岸", name_en: "Deserted Coast", theater: WtMapTheater::ArcadeProp },
    WtAirMapInfo { stem: "arcade_asia_4roads", name_zh: "雅鲁藏布大峡谷", name_en: "Mountain Ridge, China", theater: WtMapTheater::ArcadeProp },
    WtAirMapInfo { stem: "arcade_canyon_snow", name_zh: "铁矿区", name_en: "Iron Range", theater: WtMapTheater::ArcadeProp },
    WtAirMapInfo { stem: "arcade_phiphi_crater", name_zh: "披披群岛·火山湖", name_en: "African Island, Crater", theater: WtMapTheater::ArcadeProp },
    WtAirMapInfo { stem: "arcade_phiphi_crater_rocks", name_zh: "披披群岛·秘密基地", name_en: "Pacific Hidden Base", theater: WtMapTheater::ArcadeProp },
    WtAirMapInfo { stem: "arcade_rice_terraces", name_zh: "丰收梯田", name_en: "Rice Terraces", theater: WtMapTheater::ArcadeProp },
    WtAirMapInfo { stem: "arcade_snow_rocks", name_zh: "世界之巅", name_en: "Top of the World", theater: WtMapTheater::ArcadeProp },
    WtAirMapInfo { stem: "arcade_tabletop_mountain", name_zh: "圭亚那高原", name_en: "Guiana Highlands", theater: WtMapTheater::ArcadeProp },
    WtAirMapInfo { stem: "arcade_zhang_park", name_zh: "张家界峭壁群峰", name_en: "Grave Robbers Cliffs", theater: WtMapTheater::ArcadeProp },
];

/// Look up a War Thunder propeller air map by stem (`"britain"`, `"ruhr"`, `"midway"`, ...).
pub fn find_wt_map(stem: &str) -> Option<&'static WtAirMapInfo> {
    WT_PROP_AIR_MAPS.iter().find(|m| m.stem == stem)
}

/// Maps each WWII Europe campaign node region name to its authentic historical War Thunder air map.
pub fn wt_map_for_europe_region(region_ascii: &str) -> &'static str {
    let r = region_ascii.to_ascii_lowercase();
    if r.contains("berlin") {
        "berlin"
    } else if r.contains("ireland") {
        "arcade_ireland"
    } else if r.contains("irish") || r.contains("midlands") || r.contains("britain") {
        "britain"
    } else if r.contains("dover") || r.contains("calais") {
        "dover_strait"
    } else if r.contains("normandy") {
        "air_normandy"
    } else if r.contains("ardennes") || r.contains("black forest") {
        "bulge"
    } else if r.contains("ruhr") || r.contains("stuttgart") || r.contains("nuremberg") {
        "ruhr"
    } else if r.contains("hanover") || r.contains("alsace") || r.contains("prague") || r.contains("leipzig") {
        "hurtgen"
    } else if r.contains("elbe") {
        "air_denmark"
    } else if r.contains("corsica") || r.contains("sicily strait") {
        "malta"
    } else if r.contains("toulon") || r.contains("palermo") || r.contains("rome") {
        "sicily"
    } else if r.contains("marseille") || r.contains("florence") {
        "spain"
    } else if r.contains("rhone") {
        "air_pyrenees"
    } else if r.contains("dijon") {
        "sector_montmedy"
    } else if r.contains("tunis") || r.contains("africa") {
        "tunisia"
    } else if r.contains("naples") {
        "arcade_mediterranean"
    } else if r.contains("alps") || r.contains("po valley") {
        "arcade_alps"
    } else if r.contains("vienna") {
        "korsun"
    } else {
        "britain"
    }
}

/// Optional CLI `--wt-map <stem>` override parsed once at startup.
fn cli_wt_map_override() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == "--wt-map")
        .and_then(|i| args.get(i + 1))
        .cloned()
}

/// Selection policy for War Thunder maps during a campaign or free flight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WtMapSelection {
    /// Automatically match the European campaign theater/region (default).
    AutoRegion,
    /// Cycle randomly across ALL 61 War Thunder propeller air combat maps each battle!
    RandomAllProps,
    /// Lock to a specific War Thunder map (`levels/<stem>.bin`).
    Fixed(String),
}

/// Pre-merged static geometry batch built on the background thread for blazing-fast GPU upload.
struct MergedMeshBatch {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
    material_idx: usize,
}

struct PreparedMaterial {
    base_color: Option<RbImage>,
    base_color_factor: [f32; 4],
    alpha: RbAlphaMode,
    double_sided: bool,
    clamp_uv: bool,
    roughness: f32,
    metallic: f32,
}

struct PreparedWtMap {
    stem: String,
    terrain_batches: Vec<MergedMeshBatch>,
    object_batches: Vec<MergedMeshBatch>,
    materials: Vec<PreparedMaterial>,
    water_level: Option<f32>,
    water_color: [f32; 3],
    elevation: Option<Arc<TerrainElevation>>,
    safe_floor_m: f32,
    load_ms: u128,
    total_instances: usize,
}

enum MapWorkerReply {
    Loaded(PreparedWtMap),
    Failed { stem: String, error: String },
}

/// Live Bevy resource controlling which War Thunder air combat map is active & loaded.
#[derive(Resource)]
pub struct WtMapManager {
    pub selection: WtMapSelection,
    pub active_stem: String,
    pub loading_stem: Option<String>,
    pub last_error: Option<String>,
    pub loaded_count: usize,
    /// Open/closed state of the in-game War Thunder Map Picker modal (`L` key / button).
    pub picker_open: bool,
    /// Active theater filter tab in the Map Picker modal (`None` = All 61 maps).
    pub picker_theater: Option<WtMapTheater>,
    /// Current pagination page in the Map Picker modal.
    pub picker_page: usize,
    req_tx: Mutex<mpsc::Sender<String>>,
    rep_rx: Mutex<mpsc::Receiver<MapWorkerReply>>,
    last_encounter_id: u32,
    last_node_id: Option<usize>,
}

impl WtMapManager {
    fn new(provider: Arc<WarThunder>) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<String>();
        let (rep_tx, rep_rx) = mpsc::channel::<MapWorkerReply>();

        std::thread::Builder::new()
            .name("wt-map-loader".into())
            .spawn(move || {
                // Keep only the latest queued request when user clicks quickly through maps!
                while let Ok(mut stem) = req_rx.recv() {
                    while let Ok(newer) = req_rx.try_recv() {
                        stem = newer;
                    }
                    let id = format!("levels/{stem}.bin");
                    let opts = air_combat_scene_options();
                    match provider.load_level_for_flight(&id, &opts) {
                        Ok((scene, report, leaves, elevation)) => {
                            let prepared = prepare_scene_for_bevy(
                                stem,
                                scene,
                                leaves,
                                elevation,
                                report.water_level,
                                report.water_colour,
                                report.load_ms,
                                report.instances,
                            );
                            let _ = rep_tx.send(MapWorkerReply::Loaded(prepared));
                        }
                        Err(e) => {
                            let _ = rep_tx.send(MapWorkerReply::Failed {
                                stem,
                                error: format!("{e:#}"),
                            });
                        }
                    }
                }
            })
            .expect("spawn wt-map-loader thread");

        let cli_override = cli_wt_map_override();
        let initial_stem = cli_override
            .clone()
            .unwrap_or_else(|| "britain".to_string());
        let selection = match cli_override {
            Some(s) => WtMapSelection::Fixed(s),
            None => WtMapSelection::AutoRegion,
        };

        let mut mgr = Self {
            selection,
            active_stem: String::new(),
            loading_stem: None,
            last_error: None,
            loaded_count: 0,
            picker_open: false,
            picker_theater: None,
            picker_page: 0,
            req_tx: Mutex::new(req_tx),
            rep_rx: Mutex::new(rep_rx),
            last_encounter_id: u32::MAX,
            last_node_id: None,
        };
        // Immediately kick off loading the initial WT map asynchronously (zero startup stall!).
        if !crate::p0_probe::enabled() {
            mgr.request_map(&initial_stem);
        }
        mgr
    }

    pub fn request_map(&mut self, stem: &str) {
        if self.active_stem == stem && self.loading_stem.is_none() {
            return;
        }
        if self.loading_stem.as_deref() == Some(stem) {
            return;
        }
        self.loading_stem = Some(stem.to_string());
        self.last_error = None;
        if let Ok(tx) = self.req_tx.lock() {
            let _ = tx.send(stem.to_string());
        }
    }

    pub fn display_label(&self, cjk: bool) -> String {
        let stem = self
            .loading_stem
            .as_deref()
            .or((!self.active_stem.is_empty()).then_some(self.active_stem.as_str()))
            .unwrap_or("britain");
        let name = find_wt_map(stem)
            .map(|m| if cjk { m.name_zh } else { m.name_en })
            .unwrap_or(stem);
        let loading_suffix = if self.loading_stem.is_some() {
            if cjk { " (载入中...)" } else { " (Loading...)" }
        } else {
            ""
        };
        match &self.selection {
            WtMapSelection::AutoRegion => {
                if cjk {
                    format!("{name} [战区自动]{loading_suffix}")
                } else {
                    format!("{name} [Auto]{loading_suffix}")
                }
            }
            WtMapSelection::RandomAllProps => {
                if cjk {
                    format!("{name} [全61图随机]{loading_suffix}")
                } else {
                    format!("{name} [Random 61]{loading_suffix}")
                }
            }
            WtMapSelection::Fixed(_) => format!("{name}{loading_suffix}"),
        }
    }
}

fn air_combat_scene_options() -> SceneOptions {
    SceneOptions {
        lod_distance_m: 180.0,
        object_texture_px: 512,
        colormap_mb: 192,
        playable_texel_m: 2.5,
        outer_texel_m: 24.0,
        fine_mesh_m: 12.0,
        coarse_mesh_m: 112.0,
        ground_texture_mb: 192,
        terrain_vertices_k: 1100,
    }
}

/// Samples a grid around `(0, 0)` in `[-4500m, +4500m]` to guarantee spawn altitudes clear nearby peaks.
fn compute_safe_floor(elev: &TerrainElevation) -> f32 {
    let mut max_h = elev.center_ground_level();
    for iz in -9..=9 {
        for ix in -9..=9 {
            let x = ix as f32 * 500.0;
            let z = iz as f32 * 500.0;
            let h = elev.height_at_bridge_xz(x, z);
            if h.is_finite() {
                max_h = max_h.max(h);
            }
        }
    }
    max_h
}

#[allow(clippy::too_many_arguments)]
fn prepare_scene_for_bevy(
    stem: String,
    scene: Scene,
    leaves: SceneLeaves,
    elevation: Option<TerrainElevation>,
    water_level: Option<f32>,
    water_colour: Option<[f32; 3]>,
    load_ms: u128,
    total_instances: usize,
) -> PreparedWtMap {
    let mut materials: Vec<PreparedMaterial> = Vec::new();
    let mut terrain_batches: Vec<MergedMeshBatch> = Vec::new();

    // 1. Extract terrain tiles (keep 1 mesh per tile for clean per-tile ground textures & frustum culling).
    let mut model_mat_base: Vec<usize> = vec![0; scene.models.len()];
    let mut is_terrain_or_water: Vec<bool> = vec![false; scene.models.len()];

    for (mi, sm) in scene.models.iter().enumerate() {
        let SceneModel::Inline(model) = sm else {
            continue;
        };
        if model.name == "water" {
            is_terrain_or_water[mi] = true;
            continue;
        }
        if model.name == "terrain" {
            is_terrain_or_water[mi] = true;
            let base = materials.len();
            for mat in &model.materials {
                materials.push(PreparedMaterial {
                    base_color: mat.base_color.clone(),
                    base_color_factor: mat.base_color_factor,
                    alpha: RbAlphaMode::Opaque,
                    double_sided: false,
                    clamp_uv: true,
                    roughness: 0.96,
                    metallic: 0.0,
                });
            }
            for mesh in &model.meshes {
                if mesh.positions.is_empty() || mesh.indices.is_empty() {
                    continue;
                }
                let normals = if mesh.normals.len() == mesh.positions.len() {
                    mesh.normals.clone()
                } else {
                    vec![[0.0, 1.0, 0.0]; mesh.positions.len()]
                };
                let uvs = if mesh.uvs.len() == mesh.positions.len() {
                    mesh.uvs.clone()
                } else {
                    vec![[0.0, 0.0]; mesh.positions.len()]
                };
                terrain_batches.push(MergedMeshBatch {
                    positions: mesh.positions.clone(),
                    normals,
                    uvs,
                    indices: mesh.indices.clone(),
                    material_idx: base + mesh.material.min(model.materials.len().saturating_sub(1)),
                });
            }
            continue;
        }

        // Static placed rendinst model materials.
        model_mat_base[mi] = materials.len();
        for mat in &model.materials {
            materials.push(PreparedMaterial {
                base_color: mat.base_color.clone(),
                base_color_factor: mat.base_color_factor,
                alpha: mat.alpha,
                double_sided: mat.double_sided,
                clamp_uv: false,
                roughness: 0.88,
                metallic: 0.05,
            });
        }
    }

    // 2. Spatially batch static `rendinst` objects (buildings, hangars, airfields, bridges, cliffs, trees)
    //    into `(chunk_x, chunk_z, material_idx)` merged GPU meshes so 95,000 WT placements draw at 60–120 FPS!
    const CHUNK_SIZE_M: f32 = 4000.0;
    const STRUCTURE_RADIUS_M: f32 = 24_000.0;
    const TREE_RADIUS_M: f32 = 12_500.0;
    const MAX_MERGED_TRIS: usize = 550_000;

    let mut buckets: HashMap<(i32, i32, usize), MergedMeshBatch> = HashMap::new();
    let mut merged_tris = 0usize;

    // Prioritize non-tree landmarks/buildings/airfields first, then trees!
    let is_tree_model = |name: &str| {
        let l = name.to_ascii_lowercase();
        l.contains("tree")
            || l.contains("oak")
            || l.contains("pine")
            || l.contains("birch")
            || l.contains("spruce")
            || l.contains("aspen")
            || l.contains("bush")
            || l.contains("palm")
            || l.contains("poplar")
            || l.contains("maple")
            || l.contains("willow")
    };

    for pass_trees in [false, true] {
        for inst in &scene.instances {
            if merged_tris >= MAX_MERGED_TRIS {
                break;
            }
            let mi = inst.model;
            if mi >= scene.models.len() || is_terrain_or_water[mi] {
                continue;
            }
            let SceneModel::Inline(model) = &scene.models[mi] else {
                continue;
            };
            let tree = is_tree_model(&model.name);
            if tree != pass_trees {
                continue;
            }
            let t = &inst.transform;
            let dist_sq = t.translation[0] * t.translation[0] + t.translation[2] * t.translation[2];
            let max_r = if tree { TREE_RADIUS_M } else { STRUCTURE_RADIUS_M };
            if dist_sq > max_r * max_r {
                continue;
            }
            let cx = (t.translation[0] / CHUNK_SIZE_M).floor() as i32;
            let cz = (t.translation[2] / CHUNK_SIZE_M).floor() as i32;

            let q = Quat::from_xyzw(t.rotation[0], t.rotation[1], t.rotation[2], t.rotation[3]);
            let s = Vec3::from(t.scale);
            let tr = Vec3::from(t.translation);
            let flip_winding = (s.x * s.y * s.z) < 0.0;

            for mesh in &model.meshes {
                if mesh.positions.is_empty() || mesh.indices.is_empty() {
                    continue;
                }
                let tri_cnt = mesh.indices.len() / 3;
                if merged_tris + tri_cnt > MAX_MERGED_TRIS {
                    continue;
                }
                let mat_idx = model_mat_base[mi]
                    + mesh.material.min(model.materials.len().saturating_sub(1));
                let batch = buckets
                    .entry((cx, cz, mat_idx))
                    .or_insert_with(|| MergedMeshBatch {
                        positions: Vec::new(),
                        normals: Vec::new(),
                        uvs: Vec::new(),
                        indices: Vec::new(),
                        material_idx: mat_idx,
                    });
                let base_v = batch.positions.len() as u32;
                for (vi, &p) in mesh.positions.iter().enumerate() {
                    let wp = tr + q * (Vec3::from(p) * s);
                    batch.positions.push(wp.to_array());
                    let n = mesh.normals.get(vi).copied().unwrap_or([0.0, 1.0, 0.0]);
                    let wn = (q * Vec3::from(n)).normalize_or(Vec3::Y);
                    batch.normals.push(wn.to_array());
                    batch
                        .uvs
                        .push(mesh.uvs.get(vi).copied().unwrap_or([0.0, 0.0]));
                }
                if flip_winding {
                    for tri in mesh.indices.chunks_exact(3) {
                        batch
                            .indices
                            .extend_from_slice(&[base_v + tri[0], base_v + tri[2], base_v + tri[1]]);
                    }
                } else {
                    for &idx in &mesh.indices {
                        batch.indices.push(base_v + idx);
                    }
                }
                merged_tris += tri_cnt;
            }
        }
    }

    // 3. Bake camera-facing tree leaf cards (`SceneLeaves`) into crossed 3D canopy quads within 9 km!
    const LEAF_RADIUS_M: f32 = 9_000.0;
    const MAX_LEAF_QUADS: usize = 70_000;
    let mut leaf_mat_map: Vec<Vec<usize>> = Vec::with_capacity(leaves.models.len());
    for lm in &leaves.models {
        let mut set_mats = Vec::with_capacity(lm.sets.len());
        for set in &lm.sets {
            let idx = materials.len();
            materials.push(PreparedMaterial {
                base_color: set.base_color.as_deref().cloned(),
                base_color_factor: [0.85, 0.92, 0.78, 1.0],
                alpha: set.alpha,
                double_sided: true,
                clamp_uv: false,
                roughness: 0.95,
                metallic: 0.0,
            });
            set_mats.push(idx);
        }
        leaf_mat_map.push(set_mats);
    }

    let mut leaf_quads = 0usize;
    let stride = if leaves.instances.len() > 14_000 {
        (leaves.instances.len() / 14_000).max(1)
    } else {
        1
    };
    for (inst_i, inst) in leaves.instances.iter().enumerate() {
        if inst_i % stride != 0 || leaf_quads >= MAX_LEAF_QUADS {
            continue;
        }
        let lm_idx = inst.model;
        if lm_idx >= leaves.models.len() {
            continue;
        }
        let t = &inst.transform;
        let dist_sq = t.translation[0] * t.translation[0] + t.translation[2] * t.translation[2];
        if dist_sq > LEAF_RADIUS_M * LEAF_RADIUS_M {
            continue;
        }
        let cx = (t.translation[0] / CHUNK_SIZE_M).floor() as i32;
        let cz = (t.translation[2] / CHUNK_SIZE_M).floor() as i32;
        let q = Quat::from_xyzw(t.rotation[0], t.rotation[1], t.rotation[2], t.rotation[3]);
        let s = Vec3::from(t.scale);
        let tr = Vec3::from(t.translation);
        let avg_scale = (s.x.abs() + s.y.abs() + s.z.abs()) / 3.0;

        let lm = &leaves.models[lm_idx];
        for (si, set) in lm.sets.iter().enumerate() {
            let mat_idx = leaf_mat_map[lm_idx][si];
            let batch = buckets
                .entry((cx, cz, mat_idx))
                .or_insert_with(|| MergedMeshBatch {
                    positions: Vec::new(),
                    normals: Vec::new(),
                    uvs: Vec::new(),
                    indices: Vec::new(),
                    material_idx: mat_idx,
                });
            // Keep up to 6 representative foliage cards per tree for crisp aerial canopy volume!
            let card_step = (set.cards.len() / 6).max(1);
            for (ci, card) in set.cards.iter().enumerate() {
                if ci % card_step != 0 || leaf_quads >= MAX_LEAF_QUADS {
                    continue;
                }
                let center = tr + q * (Vec3::from(card.centre) * s);
                let normal = (q * Vec3::from(card.normal)).normalize_or(Vec3::Y);
                let mut half_r = 0.0f32;
                for c in &card.corners {
                    half_r = half_r.max(Vec3::from(c.offset).length());
                }
                let r = (half_r * avg_scale * 1.15).clamp(0.8, 12.0);
                // Emit a horizontal-ish canopy crown quad (reads great from aircraft altitude!).
                let base_v = batch.positions.len() as u32;
                let tilt_x = ((ci as f32) * 1.7).sin() * 0.25 * r;
                let tilt_z = ((ci as f32) * 2.3).cos() * 0.25 * r;
                let pts = [
                    center + Vec3::new(-r, tilt_x, -r),
                    center + Vec3::new(r, -tilt_x, -r),
                    center + Vec3::new(r, tilt_z, r),
                    center + Vec3::new(-r, -tilt_z, r),
                ];
                let uvs = [
                    card.corners[0].uv,
                    card.corners[1].uv,
                    card.corners[2].uv,
                    card.corners[3].uv,
                ];
                for k in 0..4 {
                    batch.positions.push(pts[k].to_array());
                    batch.normals.push(normal.to_array());
                    batch.uvs.push(uvs[k]);
                }
                batch.indices.extend_from_slice(&[
                    base_v,
                    base_v + 1,
                    base_v + 2,
                    base_v,
                    base_v + 2,
                    base_v + 3,
                ]);
                leaf_quads += 1;
            }
        }
    }

    let object_batches: Vec<MergedMeshBatch> = buckets.into_values().collect();
    let safe_floor_m = elevation.as_ref().map_or(0.0, compute_safe_floor);
    let water_color = water_colour
        .filter(|c| c[0] + c[1] + c[2] > 0.05 && c[0] + c[1] + c[2] < 2.8)
        .unwrap_or([0.08, 0.24, 0.38]);

    PreparedWtMap {
        stem,
        terrain_batches,
        object_batches,
        materials,
        water_level,
        water_color,
        elevation: elevation.map(Arc::new),
        safe_floor_m,
        load_ms,
        total_instances,
    }
}

pub struct WtMapsPlugin;

impl Plugin for WtMapsPlugin {
    fn build(&self, app: &mut App) {
        if let Some(wt) = app.world().get_resource::<WtProvider>().cloned() {
            let mgr = WtMapManager::new(wt.provider);
            app.insert_resource(mgr)
                .add_systems(PostStartup, preload_initial_wt_map)
                .add_systems(
                    Update,
                    (sync_roguelike_wt_map, poll_and_spawn_loaded_wt_map).chain(),
                );
        }
    }
}

/// Automatically selects the matching regional War Thunder propeller map when the player enters
/// a Europe campaign briefing/encounter (or rolls a random prop map in RandomAllProps mode).
fn sync_roguelike_wt_map(
    run: Option<Res<RoguelikeRun>>,
    mut mgr: ResMut<WtMapManager>,
) {
    let Some(run) = run else {
        return;
    };
    if !run.active {
        return;
    }

    // Handle Fixed override explicitly.
    if let WtMapSelection::Fixed(ref fixed) = mgr.selection {
        let target = fixed.clone();
        if mgr.active_stem != target && mgr.loading_stem.as_deref() != Some(target.as_str()) {
            mgr.request_map(&target);
        }
        return;
    }

    let node_id = run.current_node.or(run.selected_node);
    let enc_id = run
        .active_encounter
        .as_ref()
        .map_or(run.rooms_cleared, |e| e.variant_id ^ (run.rooms_cleared << 16));

    if mgr.last_node_id == node_id && mgr.last_encounter_id == enc_id && !mgr.active_stem.is_empty() {
        return;
    }
    // Only switch maps when entering Briefing, Combat, or RouteMap (avoid reloading mid-fight!).
    if !matches!(
        run.phase,
        RunPhase::Briefing | RunPhase::InCombat | RunPhase::RouteMap | RunPhase::Hangar
    ) {
        return;
    }
    mgr.last_node_id = node_id;
    mgr.last_encounter_id = enc_id;

    let desired = match mgr.selection {
        WtMapSelection::AutoRegion => {
            if let Some(nid) = node_id {
                if let Some(node) = run.map.nodes.get(nid) {
                    wt_map_for_europe_region(&node.region_ascii)
                } else {
                    "britain"
                }
            } else {
                "britain"
            }
        }
        WtMapSelection::RandomAllProps => {
            let h = run
                .seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(enc_id as u64 * 1_442_695_040_888_963_407)
                ^ (node_id.unwrap_or(0) as u64 * 0x9E37_79B9_7F4A_7C15);
            let idx = (h as usize) % WT_PROP_AIR_MAPS.len();
            WT_PROP_AIR_MAPS[idx].stem
        }
        WtMapSelection::Fixed(_) => unreachable!(),
    };
    mgr.request_map(desired);
}

fn rb_image_to_bevy(img: &RbImage, clamp: bool) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: img.width,
            height: img.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        img.rgba.clone(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    let mode = if clamp {
        ImageAddressMode::ClampToEdge
    } else {
        ImageAddressMode::Repeat
    };
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: mode,
        address_mode_v: mode,
        anisotropy_clamp: 8,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

fn upload_batch(batch: MergedMeshBatch, meshes: &mut Assets<Mesh>) -> (Handle<Mesh>, usize) {
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, batch.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, batch.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, batch.uvs)
        .with_inserted_indices(Indices::U32(batch.indices));
    (meshes.add(mesh), batch.material_idx)
}

/// Waits for the initial War Thunder air combat map (`britain` or `--wt-map`) to finish
/// unpacking BEFORE Frame 1 renders (outside `--p0-probe`), eliminating any placeholder ocean flash!
#[allow(clippy::too_many_arguments)]
fn preload_initial_wt_map(
    mut commands: Commands,
    mut mgr: ResMut<WtMapManager>,
    mut ground: ResMut<Ground>,
    mut run: Option<ResMut<RoguelikeRun>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    existing_world: Query<Entity, With<WorldEntity>>,
    mut player_tf: Query<&mut Transform, (With<crate::aircraft::PlayerControlled>, Without<WorldEntity>)>,
) {
    if crate::p0_probe::enabled() || mgr.loading_stem.is_none() {
        return;
    }
    let reply = match mgr.rep_rx.lock() {
        Ok(rx) => rx.recv().ok(),
        Err(_) => None,
    };
    if let Some(reply) = reply {
        apply_loaded_wt_map(
            reply,
            &mut commands,
            &mut mgr,
            &mut ground,
            &mut run,
            &mut meshes,
            &mut materials,
            &mut images,
            &existing_world,
            &mut player_tf,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn poll_and_spawn_loaded_wt_map(
    mut commands: Commands,
    mut mgr: ResMut<WtMapManager>,
    mut ground: ResMut<Ground>,
    mut run: Option<ResMut<RoguelikeRun>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    existing_world: Query<Entity, With<WorldEntity>>,
    mut player_tf: Query<&mut Transform, (With<crate::aircraft::PlayerControlled>, Without<WorldEntity>)>,
) {
    let mut latest = None;
    if let Ok(rx) = mgr.rep_rx.lock() {
        while let Ok(reply) = rx.try_recv() {
            latest = Some(reply);
        }
    }
    if let Some(reply) = latest {
        apply_loaded_wt_map(
            reply,
            &mut commands,
            &mut mgr,
            &mut ground,
            &mut run,
            &mut meshes,
            &mut materials,
            &mut images,
            &existing_world,
            &mut player_tf,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_loaded_wt_map(
    reply: MapWorkerReply,
    commands: &mut Commands,
    mgr: &mut WtMapManager,
    ground: &mut Ground,
    run: &mut Option<ResMut<RoguelikeRun>>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    existing_world: &Query<Entity, With<WorldEntity>>,
    player_tf: &mut Query<&mut Transform, (With<crate::aircraft::PlayerControlled>, Without<WorldEntity>)>,
) {
    match reply {
        MapWorkerReply::Failed { stem, error } => {
            warn!("Failed to unpack WT map '{}': {}", stem, error);
            if mgr.loading_stem.as_deref() == Some(stem.as_str()) {
                mgr.loading_stem = None;
            }
            mgr.last_error = Some(error);
        }
        MapWorkerReply::Loaded(prepared) => {
            // Despawn previous world geometry (procedural or previous WT map).
            for entity in existing_world {
                commands.entity(entity).despawn();
            }

            // Upload materials.
            let mut mat_handles = Vec::with_capacity(prepared.materials.len());
            for pm in &prepared.materials {
                let tex = pm
                    .base_color
                    .as_ref()
                    .map(|i| images.add(rb_image_to_bevy(i, pm.clamp_uv)));
                let f = pm.base_color_factor;
                let alpha_mode = match pm.alpha {
                    RbAlphaMode::Opaque => AlphaMode::Opaque,
                    RbAlphaMode::Mask(c) => AlphaMode::Mask(c),
                    RbAlphaMode::Blend => AlphaMode::Blend,
                };
                mat_handles.push(materials.add(StandardMaterial {
                    base_color: Color::srgba(f[0], f[1], f[2], f[3]),
                    base_color_texture: tex,
                    perceptual_roughness: pm.roughness,
                    metallic: pm.metallic,
                    double_sided: pm.double_sided,
                    cull_mode: if pm.double_sided {
                        None
                    } else {
                        Some(Face::Back)
                    },
                    alpha_mode,
                    ..default()
                }));
            }

            let terrain_tiles = prepared.terrain_batches.len();
            let obj_chunks = prepared.object_batches.len();

            // 1. Spawn unpacked War Thunder terrain tiles!
            for batch in prepared.terrain_batches {
                let (mesh, mi) = upload_batch(batch, meshes);
                commands.spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(mat_handles[mi].clone()),
                    Transform::IDENTITY,
                    WorldEntity,
                ));
            }

            // 2. Spawn spatially-chunked War Thunder rendinst buildings, airfields, bridges, trees & foliage!
            for batch in prepared.object_batches {
                let (mesh, mi) = upload_batch(batch, meshes);
                commands.spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(mat_handles[mi].clone()),
                    Transform::IDENTITY,
                    WorldEntity,
                ));
            }

            // 3. Spawn extended ocean/water horizon plane at exact War Thunder water_level
            //    with realistic sky-reflecting PBR roughness so Atmosphere IBL shimmers on water!
            if let Some(wl) = prepared.water_level {
                let wc = prepared.water_color;
                let water_mat = materials.add(StandardMaterial {
                    base_color: Color::srgb(wc[0], wc[1], wc[2]),
                    perceptual_roughness: 0.22,
                    metallic: 0.12,
                    reflectance: 0.72,
                    ..default()
                });
                commands.spawn((
                    Mesh3d(meshes.add(Plane3d::default().mesh().size(180_000.0, 180_000.0))),
                    MeshMaterial3d(water_mat),
                    crate::lithograph::SeaSurface,
                    Transform::from_xyz(0.0, wl, 0.0),
                    WorldEntity,
                ));
            }

            // 4. Re-spawn sunlit high-altitude War Thunder cloud deck cleanly above terrain peaks!
            crate::world::build_cloud_deck_above(
                commands,
                meshes,
                materials,
                prepared.safe_floor_m,
            );

            // 5. Update exact 1:1 terrain collision heightmap and lift briefing/hangar altitudes above mountain peaks!
            ground.wt_elevation = prepared.elevation;
            ground.wt_safe_floor_m = prepared.safe_floor_m;
            let min_briefing_alt = (prepared.safe_floor_m + 360.0).max(420.0);
            if let Some(r) = run.as_deref_mut() {
                if r.briefing.base_alt_m < min_briefing_alt {
                    r.briefing.base_alt_m = min_briefing_alt;
                }
                if r.active && !matches!(r.phase, RunPhase::InCombat | RunPhase::BossIntro) {
                    let min_showcase_alt = (prepared.safe_floor_m + 680.0).max(1450.0);
                    if let Ok(mut tf) = player_tf.single_mut() {
                        if tf.translation.y < min_showcase_alt {
                            tf.translation.y = min_showcase_alt;
                        }
                    }
                }
            }

            info!(
                "Loaded WT map '{}' in {} ms: {} terrain tiles, {} batched object/foliage chunks (from {} instances), safe_floor={:.0}m, water={:?}",
                prepared.stem,
                prepared.load_ms,
                terrain_tiles,
                obj_chunks,
                prepared.total_instances,
                prepared.safe_floor_m,
                prepared.water_level,
            );

            mgr.active_stem = prepared.stem;
            mgr.loading_stem = None;
            mgr.last_error = None;
            mgr.loaded_count += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn wt_prop_air_map_catalog_is_unique_and_complete() {
        assert_eq!(WT_PROP_AIR_MAPS.len(), 61);
        let mut seen = HashSet::new();
        for m in WT_PROP_AIR_MAPS {
            assert!(seen.insert(m.stem), "duplicate map stem {}", m.stem);
            assert!(!m.name_zh.is_empty() && !m.name_zh.contains('\u{200b}'));
            assert!(!m.name_en.is_empty() && m.name_en.is_ascii());
        }
        // Verify key historic & arcade maps are present.
        for must_have in [
            "britain",
            "ruhr",
            "berlin",
            "bulge",
            "sicily",
            "tunisia",
            "stalingrad",
            "kursk",
            "midway",
            "guadalcanal",
            "saipan",
            "khalkhin_gol",
            "zhengzhou",
            "arcade_alps",
            "arcade_ireland",
            "arcade_zhang_park",
        ] {
            assert!(find_wt_map(must_have).is_some(), "missing {must_have}");
        }
    }

    #[test]
    fn europe_regions_map_to_valid_wt_maps() {
        for region in [
            "Ireland (Shannon)",
            "Midlands UK",
            "Dover Strait",
            "Normandy",
            "Ardennes",
            "Ruhr Valley",
            "BERLIN",
            "Corsica Base",
            "North Africa (Tunis)",
            "Palermo",
            "Eastern Alps",
            "Vienna Sector",
        ] {
            let stem = wt_map_for_europe_region(region);
            assert!(
                find_wt_map(stem).is_some(),
                "region '{region}' mapped to unknown stem '{stem}'"
            );
        }
    }

    #[test]
    #[ignore]
    fn verify_all_61_wt_prop_air_maps_exist_and_parse() {
        let Some(dir) = crate::wt_assets::detect_wt_game_dir() else {
            panic!("War Thunder installation not found for 61-map verification");
        };
        for info in WT_PROP_AIR_MAPS {
            let bin_path = dir.join("levels").join(format!("{}.bin", info.stem));
            assert!(
                bin_path.is_file(),
                "Missing WT level file: {}",
                bin_path.display()
            );
            let mapped = wt_unpack::vehicle::map(&bin_path).expect("mmap level");
            let lvl = wt_unpack::level::Level::parse(&mapped)
                .unwrap_or_else(|e| panic!("Failed to parse {}: {e:#}", info.stem));
            assert!(
                lvl.landmesh().ok().flatten().is_some() || lvl.heightmap().ok().flatten().is_some(),
                "Level {} has neither landmesh nor heightmap!",
                info.stem
            );
        }
        // Also run full flight-scene unpacking + terrain elevation on 6 diverse iconic maps!
        let wt = WarThunder::new(&dir);
        let opts = air_combat_scene_options();
        for stem in ["britain", "berlin", "ruhr", "sicily", "midway", "arcade_alps"] {
            let id = format!("levels/{stem}.bin");
            let (scene, report, leaves, elev) = wt
                .load_level_for_flight(&id, &opts)
                .unwrap_or_else(|e| panic!("Failed full scene load on {stem}: {e:#}"));
            let elev = elev.expect("elevation");
            let safe_floor = compute_safe_floor(&elev);
            println!(
                "FULL MAP OK {stem:14}: {}ms | tiles={} tris={} | instances={} leaves={} | safe_floor={:.0}m water={:?}",
                report.load_ms,
                report.terrain_tiles,
                report.terrain_triangles,
                scene.instances.len(),
                leaves.instances.len(),
                safe_floor,
                report.water_level
            );
            assert!(report.terrain_tiles > 0);
        }
        println!("VERIFIED ALL 61/61 WT PROPELLER AIR COMBAT MAPS!");
    }
}
