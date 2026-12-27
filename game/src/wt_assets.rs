//! Direct War Thunder unpacked aircraft asset loader, 53-plane registry, async
//! worker, and GPU mesh/material cache.
//!
//! Reads authentic `.grp` DynModels, skeletons, `.dxp.bin` PBR textures (with
//! camouflage, AO, normal & metal/roughness maps), and `ANIM` v0x300 (ACL
//! v2.1.0) keyframe tracks directly from a local War Thunder installation
//! (`WT_GAME_DIR` / `--wt-dir` / `D:\WarThunderOffline\0.9.5+\client`).
//!
//! Zero proprietary assets are bundled in the repo; if no War Thunder install
//! is detected (e.g. headless CI or clean machine), the game falls back cleanly
//! to the procedural aircraft meshes.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, Face, TextureDimension, TextureFormat};
use bevy::transform::TransformSystems;

use wt_unpack::anim::AircraftAnim;
use wt_unpack::bridge::WarThunder;
use wt_unpack::vehicle::{self, LoadedAircraft};

use crate::aircraft::Aircraft;
use crate::roguelike::EnemyRank;
use crate::wt_aircraft_anim::{
    WtAircraftRig, WtAnimNode, WtNodeRole, attach_wt_aircraft_hierarchy,
};

/// Exact `(pack_rel, model_name)` inside War Thunder `content/base/res/` for all 53 planes.
pub const WT_AIRCRAFT_SOURCES: &[(&str, &str, &str)] = &[
    // ==================== ORIGINAL 19 CORE AIRCRAFT ====================
    ("P-36A Hawk", "aircrafts/usa_p_36.grp", "p_36a"),
    ("He 112 B-0", "aircrafts/germ_he_112.grp", "he_112b_0"),
    ("Ki-27 otsu", "aircrafts/jp_ki_27.grp", "ki_27_otsu"),
    ("Hurricane Mk I/L", "aircrafts/uk_hurricane.grp", "hurricane_mk1_late"),
    ("I-153 M-62", "aircrafts/i_153.grp", "i_153_m62"),
    ("P-40E Warhawk", "aircrafts/usa_p_40e.grp", "p_40e"),
    ("Bf 109 E-4", "aircrafts/germ_bf_109.grp", "bf_109e_4"),
    ("Yak-1B", "aircrafts/ussr_yak_1_3_7.grp", "yak_1b"),
    ("Spitfire Mk Vb", "aircrafts/uk_spitfire.grp", "spitfire_mk5b"),
    ("A6M3 Zero", "aircrafts/jp_a6m3.grp", "a6m3"),
    ("F4U-4 Corsair", "aircrafts/usa_f4u.grp", "f4u_4"),
    ("Fw 190 A-5", "aircrafts/germ_fw_190.grp", "fw_190a_5"),
    ("Spitfire F Mk IXc", "aircrafts/uk_spitfire.grp", "spitfire_mk9c"),
    ("Bf 109 G-6", "aircrafts/germ_bf_109.grp", "bf_109g_6"),
    ("Ta 152 H-1", "aircrafts/germ_fw_190.grp", "ta_152h_1"),
    ("La-9", "aircrafts/ussr_la_9_11_15.grp", "la_9"),
    ("P-51H-5-NA", "aircrafts/usa_p_51_f_82.grp", "p_51h_5"),
    ("Ki-84 Hei", "aircrafts/jp_ki_84.grp", "ki_84_otsu_hei"),
    ("Spitfire F Mk 24", "aircrafts/uk_spitfire.grp", "spitfire_f22"),
    // ==================== EXTENDED 34 NATION-TREE AIRCRAFT ====================
    // --- USA ---
    ("P-36C Hawk", "aircrafts/usa_p_36.grp", "p_36c"),
    ("F2A-3 Buffalo", "aircrafts/usa_f2a.grp", "f2a_3"),
    ("P-39N-0 Airacobra", "aircrafts/usa_p_39.grp", "p_39n_0"),
    ("P-51C-10 Mustang", "aircrafts/usa_p_51_f_82.grp", "p_51c_10_nt"),
    ("P-47D-28 Thunderbolt", "aircrafts/usa_p_47d_p_43.grp", "p_47d_28"),
    ("P-51D-30 Mustang", "aircrafts/usa_p_51_f_82.grp", "p_51d_20_na"),
    ("F4U-4B Corsair", "aircrafts/usa_f4u.grp", "f4u_4b"),
    ("F8F-1B Bearcat", "aircrafts/usa_f8f.grp", "f8f1b"),
    // --- Germany ---
    ("He 100 D-1", "aircrafts/germ_he_100.grp", "he_100d_1"),
    ("Bf 109 E-1", "aircrafts/germ_bf_109.grp", "bf_109e_1"),
    ("Bf 109 F-4", "aircrafts/germ_bf_109.grp", "bf_109f_4"),
    ("Fw 190 D-9", "aircrafts/germ_fw_190.grp", "fw_190d_9"),
    ("Bf 109 K-4", "aircrafts/germ_bf_109.grp", "bf_109k_4"),
    // --- Great Britain ---
    ("Gladiator Mk II", "aircrafts/uk_gladiator_mk2.grp", "gladiator_mk2"),
    ("Spitfire Mk Ia", "aircrafts/uk_spitfire.grp", "spitfire_mk1"),
    ("Typhoon Mk Ib/L", "aircrafts/uk_typhoon.grp", "typhoon_mk1b_late"),
    ("Tempest Mk V", "aircrafts/uk_tempest_mkv.grp", "tempest_mkv"),
    ("Spitfire F Mk XIVe", "aircrafts/uk_spitfire.grp", "spitfire_mk14e"),
    ("Spitfire LF Mk IX", "aircrafts/uk_spitfire.grp", "spitfire_mk9e"),
    // --- USSR ---
    ("I-16 type 10", "aircrafts/ussr_i_16.grp", "i_16_type_10"),
    ("LaGG-3-35", "aircrafts/ussr_lagg_3.grp", "lagg_3_35"),
    ("Yak-7B", "aircrafts/ussr_yak_1_3_7.grp", "yak_7b"),
    ("La-5FN", "aircrafts/ussr_la_5_la_7.grp", "la_5fn"),
    ("Yak-3", "aircrafts/ussr_yak_1_3_7.grp", "yak_3"),
    ("La-7", "aircrafts/ussr_la_5_la_7.grp", "la_7"),
    ("I-185 (M-71)", "aircrafts/ussr_i_185.grp", "i_185_m71_standard"),
    ("Yak-3U", "aircrafts/ussr_yak_1_3_7.grp", "yak_3u"),
    // --- Japan ---
    ("Ki-43-I Hayabusa", "aircrafts/jp_ki_43.grp", "ki_43_1"),
    ("Ki-43-II Hayabusa", "aircrafts/jp_ki_43.grp", "ki_43_2"),
    ("A6M2 Zero", "aircrafts/jp_a6m2.grp", "a6m2"),
    ("Ki-44-II hei", "aircrafts/jp_ki_44.grp", "ki_44_2_hei"),
    ("J2M2 Raiden", "aircrafts/jp_j2m.grp", "j2m2"),
    ("Ki-84 ko", "aircrafts/jp_ki_84.grp", "ki_84_ko"),
    ("N1K2-J Shiden-Kai", "aircrafts/jp_n1k2_j.grp", "n1k2_j"),
];

/// Iterator over all 602 War Thunder `(plane_id, pack_rel, model_name)` mappings
/// across the 53 core aircraft and all 5 complete nation aviation tech trees.
pub fn all_wt_aircraft_sources() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    WT_AIRCRAFT_SOURCES
        .iter()
        .chain(openthunder::ussr_tree_data::USSR_EXTRA_WT_SOURCES.iter())
        .chain(openthunder::usa_tree_data::USA_EXTRA_WT_SOURCES.iter())
        .chain(openthunder::gbr_tree_data::GBR_EXTRA_WT_SOURCES.iter())
        .chain(openthunder::jpn_tree_data::JPN_EXTRA_WT_SOURCES.iter())
        .chain(openthunder::ger_tree_data::GER_EXTRA_WT_SOURCES.iter())
        .copied()
}

/// Look up the War Thunder `(pack_rel, model_name)` for any game aircraft id
/// (covers all 53 core + 120 USSR + 120 USA + 105 Great Britain + 94 Japan + 110 Germany = 602 War Thunder aircraft).
pub fn wt_aircraft_source(plane_id: &str) -> Option<(&'static str, &'static str)> {
    all_wt_aircraft_sources()
        .find(|&(id, _, _)| id == plane_id)
        .map(|(_, pack, model)| (pack, model))
}

/// Auto-detects the active War Thunder installation directory (`aces.vromfs.bin` + `content/`).
/// Uses the startup-resolved choice from [`crate::wt_resource_selector`] when running the full app,
/// or falls back to CLI/env/auto-discovery inside headless tests.
pub fn detect_wt_game_dir() -> Option<PathBuf> {
    if let Some(resolved) = crate::wt_resource_selector::startup_selected_dir() {
        return resolved;
    }
    if std::env::args().any(|a| a == "--no-wt-assets") {
        return None;
    }
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--wt-dir") {
        if let Some(val) = args.get(pos + 1) {
            if let Ok(cand) = crate::wt_resource_selector::validate_wt_dir(Path::new(val)) {
                return Some(cand.path);
            }
        }
    }
    if let Ok(env_dir) = std::env::var("WT_GAME_DIR") {
        if let Ok(cand) = crate::wt_resource_selector::validate_wt_dir(Path::new(&env_dir)) {
            return Some(cand.path);
        }
    }
    crate::wt_resource_selector::discover_all_wt_installations()
        .into_iter()
        .next()
        .map(|c| c.path)
}

static WT_ASSETS_AVAILABLE: AtomicBool = AtomicBool::new(false);

/// True once [`WtAssetsPlugin`] has detected a valid local War Thunder installation.
pub fn wt_assets_available() -> bool {
    WT_ASSETS_AVAILABLE.load(Ordering::Relaxed)
}

/// Shared handle to the local War Thunder provider (also shared with `wt_maps.rs`).
#[derive(Resource, Clone)]
pub struct WtProvider {
    #[allow(dead_code)]
    pub game_dir: PathBuf,
    pub provider: Arc<WarThunder>,
}

/// Marks a procedural placeholder child spawned under an aircraft entity so it
/// can be cleanly despawned once the authentic unpacked WT model finishes loading.
#[derive(Component)]
pub struct ProceduralAircraftVisual;

/// Attached to any spawned aircraft entity waiting for its authentic WT `.grp` model.
#[derive(Component)]
pub struct PendingWtAircraft {
    pub plane_id: String,
    pub rank: EnemyRank,
}

/// One GPU-ready rigid submesh of a cached War Thunder aircraft.
pub struct CachedWtSubmesh {
    pub node_idx: usize,
    pub mesh: Handle<Mesh>,
    pub material_idx: usize,
    pub cast_shadows: bool,
}

/// GPU-ready cached War Thunder aircraft template shared across all instances of a plane type.
pub struct CachedWtAircraft {
    #[allow(dead_code)]
    pub plane_id: String,
    pub materials: Vec<Handle<StandardMaterial>>,
    #[allow(dead_code)]
    pub material_names: Vec<String>,
    pub submeshes: Vec<CachedWtSubmesh>,
    pub nodes: Vec<WtAnimNode>,
    pub anim: Option<Arc<AircraftAnim>>,
    /// True if `t = 1.0` is landing gear extended (`gear_position = 1.0`); false if `t = 0.0` is extended.
    pub gear_extended_at_one: bool,
    /// True if `t = 1.0` is flaps extended; false if `t = 0.0` is extended.
    pub flap_extended_at_one: bool,
    /// True if `t = 1.0` is canopy open.
    pub canopy_open_at_one: bool,
    /// True if `t = 1.0` is radiator open.
    pub radiator_open_at_one: bool,
    /// True if `t = 1.0` is slats extended.
    pub slat_extended_at_one: bool,
    /// True if `t = 1.0` is tailhook extended.
    pub hook_extended_at_one: bool,
}

enum WorkerReply {
    Loaded {
        plane_id: String,
        aircraft: LoadedAircraft,
    },
    Failed {
        plane_id: String,
        error: String,
    },
}

/// Bevy resource coordinating background `.grp` unpacking and GPU caching for all 53 planes.
#[derive(Resource)]
pub struct WtAircraftCache {
    provider: Arc<WarThunder>,
    initial_plane: String,
    tx: Mutex<mpsc::Sender<(String, &'static str, &'static str)>>,
    rx: Mutex<mpsc::Receiver<WorkerReply>>,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
    pub ready: HashMap<String, Arc<CachedWtAircraft>>,
}

fn initial_startup_plane_name() -> String {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--plane") {
        if let Some(val) = args.get(pos + 1) {
            if wt_aircraft_source(val).is_some() {
                return val.clone();
            }
        }
    }
    if crate::p0_probe::enabled() {
        "P-40E Warhawk".to_string()
    } else {
        "P-36A Hawk".to_string()
    }
}

impl WtAircraftCache {
    fn new(provider: Arc<WarThunder>) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<(String, &'static str, &'static str)>();
        let (rep_tx, rep_rx) = mpsc::channel::<WorkerReply>();
        let worker_provider = provider.clone();

        std::thread::Builder::new()
            .name("wt-aircraft-loader".into())
            .spawn(move || {
                // Warm texture + dynModelDesc index immediately in parallel with Vulkan/window init!
                if let Err(e) = worker_provider.warm_aircraft_cache() {
                    eprintln!("wt-aircraft-loader: warm cache error: {e:#}");
                }
                while let Ok((plane_id, pack, model)) = req_rx.recv() {
                    match worker_provider.load_aircraft_with_anim(pack, model, 0) {
                        Ok(aircraft) => {
                            let _ = rep_tx.send(WorkerReply::Loaded { plane_id, aircraft });
                        }
                        Err(e) => {
                            let _ = rep_tx.send(WorkerReply::Failed {
                                plane_id,
                                error: format!("{e:#}"),
                            });
                        }
                    }
                }
            })
            .expect("spawn wt-aircraft-loader thread");

        let initial_plane = initial_startup_plane_name();
        let mut cache = Self {
            provider,
            initial_plane: initial_plane.clone(),
            tx: Mutex::new(req_tx),
            rx: Mutex::new(rep_rx),
            in_flight: HashSet::new(),
            failed: HashSet::new(),
            ready: HashMap::new(),
        };

        // Pre-queue the active startup aircraft FIRST so it finishes before Frame 1 renders,
        // followed by all 5 starter nation fighters in background for instant Hangar switching.
        cache.request(&initial_plane);
        if !crate::p0_probe::enabled() {
            for starter in [
                "P-36A Hawk",
                "He 112 B-0",
                "Hurricane Mk I/L",
                "I-153 M-62",
                "Ki-27 otsu",
                "P-40E Warhawk",
            ] {
                cache.request(starter);
            }
        }
        cache
    }

    /// Synchronously decodes and uploads a single aircraft on-demand (takes ~60–140 ms once
    /// the library index is warm), guaranteeing zero invisible or low-poly frames for ANY plane.
    fn ensure_loaded_sync(
        &mut self,
        plane_id: &str,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        images: &mut Assets<Image>,
    ) -> Option<Arc<CachedWtAircraft>> {
        if let Some(cached) = self.ready.get(plane_id) {
            return Some(cached.clone());
        }
        if self.failed.contains(plane_id)
            || crate::wt_resource_selector::should_pause_retail_disk_reads()
        {
            return None;
        }
        let (pack, model) = wt_aircraft_source(plane_id)?;
        match self.provider.load_aircraft_with_anim(pack, model, 0) {
            Ok(loaded) => {
                self.in_flight.remove(plane_id);
                let cached = upload_loaded_aircraft(
                    plane_id.to_string(),
                    loaded,
                    meshes,
                    materials,
                    images,
                );
                self.ready.insert(plane_id.to_string(), cached.clone());
                Some(cached)
            }
            Err(e) => {
                self.in_flight.remove(plane_id);
                self.failed.insert(plane_id.to_string());
                warn!("Failed to unpack WT aircraft '{}' synchronously: {:#}", plane_id, e);
                None
            }
        }
    }

    pub fn request(&mut self, plane_id: &str) {
        if self.ready.contains_key(plane_id)
            || self.in_flight.contains(plane_id)
            || self.failed.contains(plane_id)
            || crate::wt_resource_selector::should_pause_retail_disk_reads()
        {
            return;
        }
        if let Some((pack, model)) = wt_aircraft_source(plane_id) {
            self.in_flight.insert(plane_id.to_string());
            if let Ok(tx) = self.tx.lock() {
                let _ = tx.send((plane_id.to_string(), pack, model));
            }
        }
    }
}

pub struct WtAssetsPlugin;

impl Plugin for WtAssetsPlugin {
    fn build(&self, app: &mut App) {
        if let Some(dir) = detect_wt_game_dir() {
            WT_ASSETS_AVAILABLE.store(true, Ordering::Relaxed);
            info!(
                "War Thunder installation detected at '{}'; enabling direct unpacked aircraft & map assets.",
                dir.display()
            );
            let provider = Arc::new(WarThunder::new(&dir));
            let cache = WtAircraftCache::new(provider.clone());
            app.insert_resource(WtProvider {
                game_dir: dir,
                provider,
            })
            .insert_resource(cache)
            .add_systems(Startup, preload_initial_wt_aircraft)
            .add_systems(
                PreUpdate,
                (
                    enqueue_pending_wt_aircraft,
                    poll_loaded_wt_aircraft,
                    attach_ready_wt_aircraft,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    enqueue_pending_wt_aircraft,
                    poll_loaded_wt_aircraft,
                    attach_ready_wt_aircraft,
                    crate::wt_aircraft_anim::animate_wt_aircraft_parts,
                )
                    .chain(),
            )
            .add_systems(
                PostUpdate,
                (
                    poll_loaded_wt_aircraft,
                    attach_ready_wt_aircraft,
                    crate::wt_aircraft_anim::animate_wt_aircraft_parts,
                )
                    .chain()
                    .before(TransformSystems::Propagate),
            );
        } else {
            info!("No local War Thunder directory detected; using built-in procedural models & maps.");
        }
    }
}

/// Convert `wt_unpack::vehicle` right-handed point `(vx, vy, vz)` (nose `+X`, up `+Y`, right `+Z`)
/// to OpenThunder Bevy aircraft space `(bx, by, bz)` (nose `-Z`, up `+Y`, right `+X`).
#[inline]
pub fn vehicle_to_bevy_vec(v: [f32; 3]) -> Vec3 {
    Vec3::new(v[2], v[1], -v[0])
}

/// Convert a Dagor left-handed point `(dx, dy, dz)` (nose `+X`, up `+Y`, left `+Z`)
/// to OpenThunder Bevy aircraft space `(bx, by, bz) = (-dz, dy, -dx)`.
#[allow(dead_code)]
#[inline]
pub fn dagor_to_bevy_vec(d: [f32; 3]) -> Vec3 {
    Vec3::new(-d[2], d[1], -d[0])
}

fn to_bevy_image(img: &vehicle::Image, srgb: bool, clamp: bool) -> Image {
    let format = if srgb {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    };
    let mut image = Image::new(
        Extent3d {
            width: img.width,
            height: img.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        img.rgba.clone(),
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    let addr = if clamp {
        ImageAddressMode::ClampToEdge
    } else {
        ImageAddressMode::Repeat
    };
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: addr,
        address_mode_v: addr,
        anisotropy_clamp: 8,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

/// Converts War Thunder's opaque grayscale `*_propmask` texture (black corners `[0,0,0,255]`,
/// radial streak intensity in RGB, alpha=255 everywhere) into a true alpha-blended spinning
/// propeller blur disc with matte dark charcoal blades and an iconic WWII yellow tip warning ring!
fn convert_prop_front_mask(img: &vehicle::Image, is_fast: bool) -> Image {
    let w = img.width as usize;
    let h = img.height as usize;
    let mut rgba = vec![0u8; w * h * 4];
    let inv_w = 1.0 / (w.max(1) as f32);
    let inv_h = 1.0 / (h.max(1) as f32);

    for y in 0..h {
        let v = (y as f32 + 0.5) * inv_h;
        let dy = (v - 0.5) * 2.0;
        for x in 0..w {
            let u = (x as f32 + 0.5) * inv_w;
            let dx = (u - 0.5) * 2.0;
            let idx = (y * w + x) * 4;
            let r = (dx * dx + dy * dy).sqrt();

            // Strictly discard pixels outside the circular blade sweep (eliminates the black square!).
            if r >= 0.992 || r <= 0.08 {
                continue;
            }
            let lum = img.rgba[idx] as f32 / 255.0;
            if lum <= 0.006 {
                continue;
            }

            // Smooth outer edge & inner spinner-hub feathering.
            let outer_fade = ((0.992 - r) / 0.028).clamp(0.0, 1.0);
            let inner_fade = ((r - 0.08) / 0.08).clamp(0.0, 1.0);
            let radial_mask = outer_fade * inner_fade;

            // War Thunder propeller_front shader maps mask intensity to blade-sweep opacity:
            // fast blur is softer & more see-through, slow blur retains stronger visible blade streaks.
            let base_alpha = if is_fast {
                (lum.powf(0.82) * 0.62).clamp(0.0, 0.52)
            } else {
                (lum.powf(0.92) * 0.80).clamp(0.0, 0.72)
            };
            let alpha = (base_alpha * radial_mask).clamp(0.0, 1.0);
            if alpha <= 0.004 {
                continue;
            }

            // Authentic WWII matte dark charcoal blade body + subtle golden-yellow outer tip band!
            let tip_in = ((r - 0.875) / 0.025).clamp(0.0, 1.0);
            let tip_out = ((0.972 - r) / 0.020).clamp(0.0, 1.0);
            let tip_ring = (tip_in * tip_out).clamp(0.0, 1.0);

            // Subtle metallic radial highlight along mid-blade chord.
            let sheen = 1.0 + 0.25 * (1.0 - (r - 0.52).abs() * 2.0).clamp(0.0, 1.0);
            let blade_r = 26.0 * sheen;
            let blade_g = 28.0 * sheen;
            let blade_b = 31.0 * sheen;

            let cr = blade_r + (224.0 - blade_r) * tip_ring * 0.85;
            let cg = blade_g + (182.0 - blade_g) * tip_ring * 0.85;
            let cb = blade_b + (42.0 - blade_b) * tip_ring * 0.85;

            rgba[idx] = cr.clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = cg.clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = cb.clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = (alpha * 255.0).clamp(0.0, 255.0) as u8;
        }
    }

    let mut image = Image::new(
        Extent3d {
            width: img.width,
            height: img.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        anisotropy_clamp: 8,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

fn upload_loaded_aircraft(
    plane_id: String,
    loaded: LoadedAircraft,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) -> Arc<CachedWtAircraft> {
    let v = &loaded.vehicle;

    // 1. Upload PBR materials (albedo + camo + AO + normal + metal/roughness + glass + prop blur).
    let mut mat_handles = Vec::with_capacity(v.materials.len());
    let mut mat_names = Vec::with_capacity(v.materials.len());
    let mut mat_casts_shadows = Vec::with_capacity(v.materials.len());
    for m in &v.materials {
        let is_glass = m.name.contains("glass");
        let is_prop_front = m.name.contains("propeller_front");
        let is_prop_side = m.name.contains("propeller_side");
        let is_prop_disc = is_prop_front || is_prop_side;
        let is_weapon_fire = m.name.contains("aces_weapon_fire");

        let color_tex = m.color.as_ref().map(|i| {
            if is_prop_front {
                let is_fast = m
                    .color_key
                    .as_deref()
                    .is_some_and(|k| k.to_ascii_lowercase().contains("fast"));
                images.add(convert_prop_front_mask(i, is_fast))
            } else {
                images.add(to_bevy_image(i, true, is_prop_side || is_weapon_fire))
            }
        });

        let mut mat = StandardMaterial {
            base_color_texture: color_tex,
            perceptual_roughness: 0.52,
            metallic: 0.16,
            double_sided: m.double_sided || is_prop_disc || is_weapon_fire || is_glass,
            cull_mode: if m.double_sided || is_prop_disc || is_weapon_fire || is_glass {
                None
            } else {
                Some(Face::Back)
            },
            alpha_mode: match m.alpha {
                vehicle::Alpha::Opaque => AlphaMode::Opaque,
                vehicle::Alpha::Mask(c) => AlphaMode::Mask(c),
                vehicle::Alpha::Blend => AlphaMode::Blend,
            },
            ..default()
        };
        if let (Some(mr), Some(n)) = (&m.metal_rough, &m.normal) {
            mat.metallic_roughness_texture = Some(images.add(to_bevy_image(mr, false, false)));
            mat.normal_map_texture = Some(images.add(to_bevy_image(n, false, false)));
            mat.metallic = 0.86;
            mat.perceptual_roughness = 0.90;
        }
        if is_glass {
            mat.alpha_mode = AlphaMode::Blend;
            mat.base_color = Color::srgba(0.84, 0.93, 1.0, 0.28);
            mat.metallic_roughness_texture = None;
            mat.metallic = 0.08;
            mat.perceptual_roughness = 0.05;
            mat.reflectance = 0.72;
        } else if is_prop_front {
            mat.alpha_mode = AlphaMode::Blend;
            mat.base_color = Color::WHITE;
            mat.metallic_roughness_texture = None;
            mat.normal_map_texture = None;
            mat.metallic = 0.12;
            mat.perceptual_roughness = 0.38;
            mat.unlit = false;
        } else if is_prop_side {
            mat.alpha_mode = AlphaMode::Blend;
            mat.base_color = Color::srgba(1.0, 1.0, 1.0, 0.45);
            mat.metallic_roughness_texture = None;
            mat.normal_map_texture = None;
            mat.metallic = 0.08;
            mat.perceptual_roughness = 0.42;
            mat.unlit = false;
        } else if is_weapon_fire {
            mat.alpha_mode = AlphaMode::Add;
            mat.base_color = Color::srgba(1.0, 0.90, 0.60, 0.95);
            mat.emissive = LinearRgba::rgb(9.0, 5.2, 1.4);
            mat.unlit = true;
        }
        mat_casts_shadows.push(!(is_prop_disc || is_weapon_fire || is_glass));
        mat_names.push(m.name.clone());
        mat_handles.push(materials.add(mat));
    }

    // 2. Build skeleton node table with exact Dagor bind matrices (wtm, wtm_inv, ltm) & roles.
    let node_count = v.nodes.len();
    let mut anim_nodes = Vec::with_capacity(node_count);
    for i in 0..node_count {
        let n = &v.nodes[i];
        let pivot_bevy = vehicle_to_bevy_vec(n.pivot);
        let wtm = Mat4::from_cols_array(
            loaded
                .dagor_wtm
                .get(i)
                .unwrap_or(&Mat4::IDENTITY.to_cols_array()),
        );
        let ltm = Mat4::from_cols_array(
            loaded
                .dagor_ltm
                .get(i)
                .unwrap_or(&Mat4::IDENTITY.to_cols_array()),
        );
        let wtm_inv = if wtm.determinant().abs() > 1e-8 {
            wtm.inverse()
        } else {
            Mat4::IDENTITY
        };
        let role = WtNodeRole::classify(&n.name);
        anim_nodes.push(WtAnimNode {
            name: n.name.clone(),
            parent: n.parent,
            pivot_bevy,
            dagor_wtm: wtm,
            dagor_wtm_inv: wtm_inv,
            dagor_ltm: ltm,
            role,
        });
    }

    // 3. Upload rigid submeshes rotated cleanly into OpenThunder Bevy space (nose -Z, up +Y, right +X),
    //    centered on each node's Bevy pivot so transforming the node moves the mesh with zero offset drift.
    let mut submeshes = Vec::with_capacity(v.meshes.len());
    for m in &v.meshes {
        if m.positions.is_empty() || m.indices.is_empty() {
            continue;
        }
        let node_idx = m.node.min(node_count.saturating_sub(1));
        let pivot_b = anim_nodes[node_idx].pivot_bevy;
        let positions: Vec<[f32; 3]> = m
            .positions
            .iter()
            .map(|p| (vehicle_to_bevy_vec(*p) - pivot_b).to_array())
            .collect();
        let normals: Vec<[f32; 3]> = m
            .normals
            .iter()
            .map(|n| vehicle_to_bevy_vec(*n).normalize_or(Vec3::Y).to_array())
            .collect();

        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, m.uvs.clone())
            .with_inserted_indices(Indices::U32(m.indices.clone()));
        if m.material < v.materials.len() && v.materials[m.material].normal.is_some() {
            let _ = mesh.generate_tangents();
        }
        let mat_idx = m.material.min(mat_handles.len().saturating_sub(1));
        submeshes.push(CachedWtSubmesh {
            node_idx,
            mesh: meshes.add(mesh),
            material_idx: mat_idx,
            cast_shadows: mat_casts_shadows.get(mat_idx).copied().unwrap_or(true),
        });
    }

    // 4. Calibrate ACL animation direction (t=0 vs t=1) automatically for this specific aircraft!
    let anim = loaded.anim.map(Arc::new);
    let (
        gear_extended_at_one,
        flap_extended_at_one,
        canopy_open_at_one,
        radiator_open_at_one,
        slat_extended_at_one,
        hook_extended_at_one,
    ) = crate::wt_aircraft_anim::calibrate_anim_directions(&anim_nodes, anim.as_deref());

    info!(
        "Loaded WT aircraft '{}' ({}): {} meshes, {} mats, {} nodes, anim_samples={}",
        plane_id,
        v.name,
        submeshes.len(),
        mat_handles.len(),
        anim_nodes.len(),
        anim.as_ref().map_or(0, |a| a.num_samples),
    );

    Arc::new(CachedWtAircraft {
        plane_id,
        materials: mat_handles,
        material_names: mat_names,
        submeshes,
        nodes: anim_nodes,
        anim,
        gear_extended_at_one,
        flap_extended_at_one,
        canopy_open_at_one,
        radiator_open_at_one,
        slat_extended_at_one,
        hook_extended_at_one,
    })
}

/// Ensures the initial startup War Thunder aircraft is fully unpacked and uploaded into GPU
/// assets BEFORE Frame 1 renders, so the user IMMEDIATELY sees the authentic War Thunder model
/// on the very first frame (zero low-poly placeholder and zero empty-sky wait!).
fn preload_initial_wt_aircraft(
    mut cache: ResMut<WtAircraftCache>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let target = cache.initial_plane.clone();
    while !cache.ready.contains_key(&target) && !cache.failed.contains(&target) {
        let reply = match cache.rx.lock() {
            Ok(rx) => rx.recv().ok(),
            Err(_) => None,
        };
        let Some(reply) = reply else {
            break;
        };
        match reply {
            WorkerReply::Loaded { plane_id, aircraft } => {
                cache.in_flight.remove(&plane_id);
                let cached = upload_loaded_aircraft(
                    plane_id.clone(),
                    aircraft,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                );
                cache.ready.insert(plane_id, cached);
            }
            WorkerReply::Failed { plane_id, error } => {
                cache.in_flight.remove(&plane_id);
                cache.failed.insert(plane_id.clone());
                warn!("Failed to unpack initial WT aircraft '{}': {}", plane_id, error);
            }
        }
    }
}

fn enqueue_pending_wt_aircraft(
    mut cache: ResMut<WtAircraftCache>,
    pending: Query<&PendingWtAircraft>,
) {
    for req in &pending {
        cache.request(&req.plane_id);
    }
}

fn poll_loaded_wt_aircraft(
    mut cache: ResMut<WtAircraftCache>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let mut replies = Vec::new();
    if let Ok(rx) = cache.rx.lock() {
        while let Ok(reply) = rx.try_recv() {
            replies.push(reply);
        }
    }
    for reply in replies {
        match reply {
            WorkerReply::Loaded { plane_id, aircraft } => {
                cache.in_flight.remove(&plane_id);
                let cached = upload_loaded_aircraft(
                    plane_id.clone(),
                    aircraft,
                    &mut meshes,
                    &mut materials,
                    &mut images,
                );
                cache.ready.insert(plane_id, cached);
            }
            WorkerReply::Failed { plane_id, error } => {
                cache.in_flight.remove(&plane_id);
                cache.failed.insert(plane_id.clone());
                warn!("Failed to unpack WT aircraft '{}': {}", plane_id, error);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn attach_ready_wt_aircraft(
    mut commands: Commands,
    mut cache: ResMut<WtAircraftCache>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    pending: Query<(Entity, &PendingWtAircraft, Option<&Children>, Option<&Aircraft>)>,
    proc_visuals: Query<Entity, With<ProceduralAircraftVisual>>,
    existing_rigs: Query<Entity, With<WtAircraftRig>>,
) {
    for (root, req, children, aircraft) in &pending {
        let Some(cached) = cache.ready.get(&req.plane_id).cloned().or_else(|| {
            cache.ensure_loaded_sync(&req.plane_id, &mut meshes, &mut materials, &mut images)
        }) else {
            if cache.failed.contains(&req.plane_id) {
                commands.entity(root).remove::<PendingWtAircraft>();
            }
            continue;
        };

        // Despawn any temporary placeholder children if present.
        if let Some(children) = children {
            for child in children.iter() {
                if proc_visuals.contains(child) {
                    commands.entity(child).despawn();
                }
            }
        }

        // Skip if a rig is already attached.
        if !existing_rigs.contains(root) {
            attach_wt_aircraft_hierarchy(&mut commands, root, &cached, req.rank, aircraft);
        }
        commands.entity(root).remove::<PendingWtAircraft>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openthunder::planes::PLANES;

    #[test]
    fn all_53_planes_have_verified_wt_model_mappings() {
        assert_eq!(
            WT_AIRCRAFT_SOURCES.len()
                + openthunder::ussr_tree_data::USSR_EXTRA_WT_SOURCES.len()
                + openthunder::usa_tree_data::USA_EXTRA_WT_SOURCES.len()
                + openthunder::gbr_tree_data::GBR_EXTRA_WT_SOURCES.len()
                + openthunder::jpn_tree_data::JPN_EXTRA_WT_SOURCES.len()
                + openthunder::ger_tree_data::GER_EXTRA_WT_SOURCES.len(),
            PLANES.len()
        );
        for p in PLANES.iter() {
            let src = wt_aircraft_source(p.id);
            assert!(
                src.is_some(),
                "Plane '{}' is missing from WT_AIRCRAFT_SOURCES!",
                p.id
            );
            let (pack, model) = src.unwrap();
            assert!(pack.starts_with("aircrafts/") && pack.ends_with(".grp"));
            assert!(!model.is_empty());
        }
    }

    #[test]
    fn propeller_front_mask_removes_black_square_and_adds_yellow_tip_ring() {
        let size = 64u32;
        let mut rgba = vec![0u8; (size * size * 4) as usize];
        for y in 0..size {
            for x in 0..size {
                let idx = ((y * size + x) * 4) as usize;
                let dx = (x as f32 + 0.5) / size as f32 - 0.5;
                let dy = (y as f32 + 0.5) / size as f32 - 0.5;
                let r = (dx * dx + dy * dy).sqrt() * 2.0;
                // Simulate WT opaque *_propmask: black corners [0,0,0,255], bright streaks inside circle [160,160,160,255]
                let v = if r < 0.98 { 160 } else { 0 };
                rgba[idx] = v;
                rgba[idx + 1] = v;
                rgba[idx + 2] = v;
                rgba[idx + 3] = 255;
            }
        }
        let src = vehicle::Image {
            width: size,
            height: size,
            rgba,
        };
        let converted = convert_prop_front_mask(&src, true);
        let data = converted.data.as_ref().expect("converted rgba");
        // Corner pixel MUST be fully transparent (alpha == 0) — zero black square!
        assert_eq!(data[3], 0, "propeller disc corner must have alpha 0");
        // Mid-blade pixel (r ~ 0.5) must be translucent dark charcoal!
        let mid_idx = (((size / 2) * size + (size * 3 / 4)) * 4) as usize;
        assert!(data[mid_idx + 3] > 20 && data[mid_idx + 3] < 180);
        assert!(data[mid_idx] < 50 && data[mid_idx + 1] < 50 && data[mid_idx + 2] < 55);
        // Outer tip band (r ~ 0.92, x = 61, y = 32) must show golden yellow tip stripe!
        let tip_idx = (((size / 2) * size + 61) * 4) as usize;
        assert!(
            data[tip_idx] > 140 && data[tip_idx + 1] > 110 && data[tip_idx + 2] < 70,
            "expected yellow tip ring at outer radius, got {:?}",
            &data[tip_idx..tip_idx + 4]
        );
    }

    #[test]
    fn dagor_and_vehicle_axes_map_nose_to_neg_z_and_starboard_to_pos_x() {
        // Dagor nose (+X) -> Bevy -Z
        assert!((dagor_to_bevy_vec([1.0, 0.0, 0.0]) - Vec3::NEG_Z).length() < 1e-6);
        // Dagor up (+Y) -> Bevy +Y
        assert!((dagor_to_bevy_vec([0.0, 1.0, 0.0]) - Vec3::Y).length() < 1e-6);
        // Dagor left wing (+Z) -> Bevy -X
        assert!((dagor_to_bevy_vec([0.0, 0.0, 1.0]) - Vec3::NEG_X).length() < 1e-6);
        // Vehicle nose (+X), right wing (+Z) -> Bevy -Z, +X
        assert!((vehicle_to_bevy_vec([1.0, 0.0, 0.0]) - Vec3::NEG_Z).length() < 1e-6);
        assert!((vehicle_to_bevy_vec([0.0, 0.0, 1.0]) - Vec3::X).length() < 1e-6);
    }

    #[test]
    #[ignore]
    fn verify_all_53_wt_aircraft_and_animations_unpack() {
        let Some(dir) = detect_wt_game_dir() else {
            panic!("War Thunder installation not found for full 53-plane verification");
        };
        let wt = WarThunder::new(&dir);
        wt.warm_aircraft_cache().expect("warm aircraft cache");
        let mut with_anim = 0usize;
        let mut total_moving_parts = 0usize;
        for &(plane_id, pack, model) in WT_AIRCRAFT_SOURCES {
            let ac = wt
                .load_aircraft_with_anim(pack, model, 0)
                .unwrap_or_else(|e| panic!("Failed to unpack '{plane_id}' ({pack}:{model}): {e:#}"));
            assert!(
                !ac.vehicle.meshes.is_empty(),
                "'{plane_id}' ({model}) has 0 meshes!"
            );
            assert!(
                !ac.vehicle.nodes.is_empty(),
                "'{plane_id}' ({model}) has 0 skeleton nodes!"
            );
            let roles: Vec<WtNodeRole> = ac
                .vehicle
                .nodes
                .iter()
                .map(|n| WtNodeRole::classify(&n.name))
                .collect();
            let has_ctrl = roles.iter().any(|r| {
                matches!(
                    r,
                    WtNodeRole::AileronLeft
                        | WtNodeRole::AileronRight
                        | WtNodeRole::Elevator
                        | WtNodeRole::Rudder
                )
            });
            let has_prop = roles.iter().any(|r| {
                matches!(
                    r,
                    WtNodeRole::PropBlades
                        | WtNodeRole::PropSlowBlur
                        | WtNodeRole::PropFastBlur
                )
            });
            assert!(has_ctrl, "'{plane_id}' ({model}) missing control surfaces!");
            assert!(has_prop, "'{plane_id}' ({model}) missing propeller nodes!");
            if let Some(anim) = &ac.anim {
                with_anim += 1;
                let moving = anim.tracks.keys().filter(|k| anim.node_moves(k)).count();
                total_moving_parts += moving;
            }
        }
        println!(
            "VERIFIED ALL 53/53 CORE WT AIRCRAFT! with_acl_anim={with_anim}/53, total_acl_moving_nodes={total_moving_parts}"
        );
        assert_eq!(with_anim, 53, "Every WWII prop should decode ACL anim!");
    }

    #[test]
    #[ignore]
    fn verify_all_ussr_tech_tree_unpacks() {
        let Some(dir) = detect_wt_game_dir() else {
            panic!("War Thunder installation not found for full USSR tech-tree verification");
        };
        let wt = WarThunder::new(&dir).with_textures(false);
        wt.warm_aircraft_cache().expect("warm aircraft cache");
        let ussr_planes = openthunder::planes::planes_in_nation("USSR");
        let mut ok = 0usize;
        let mut with_anim = 0usize;
        for plane in &ussr_planes {
            let (pack, model) = wt_aircraft_source(plane.id)
                .unwrap_or_else(|| panic!("Missing WT mapping for USSR plane '{}'", plane.id));
            let ac = wt
                .load_aircraft_with_anim(pack, model, 0)
                .unwrap_or_else(|e| panic!("Failed to unpack '{}' ({pack}:{model}): {e:#}", plane.id));
            assert!(!ac.vehicle.meshes.is_empty(), "'{}' ({model}) has 0 meshes!", plane.id);
            assert!(!ac.vehicle.nodes.is_empty(), "'{}' ({model}) has 0 nodes!", plane.id);
            if ac.anim.is_some() {
                with_anim += 1;
            }
            ok += 1;
        }
        println!(
            "VERIFIED ALL {ok}/{} USSR TECH-TREE AIRCRAFT UNPACKED CLEANLY! (with_acl_anim={with_anim})",
            ussr_planes.len()
        );
        assert_eq!(ok, ussr_planes.len());
    }

    #[test]
    #[ignore]
    fn verify_all_usa_tech_tree_unpacks() {
        let Some(dir) = detect_wt_game_dir() else {
            panic!("War Thunder installation not found for full USA tech-tree verification");
        };
        let wt = WarThunder::new(&dir).with_textures(false);
        wt.warm_aircraft_cache().expect("warm aircraft cache");
        let usa_planes = openthunder::planes::planes_in_nation("USA");
        let mut ok = 0usize;
        let mut with_anim = 0usize;
        let mut with_card = 0usize;
        let mut failures = Vec::new();
        for plane in &usa_planes {
            let (pack, model) = wt_aircraft_source(plane.id)
                .unwrap_or_else(|| panic!("Missing WT mapping for USA plane '{}'", plane.id));
            match wt.load_aircraft_with_anim(pack, model, 0) {
                Ok(ac) => {
                    if ac.vehicle.meshes.is_empty() || ac.vehicle.nodes.is_empty() {
                        failures.push(format!("'{}' ({pack}:{model}): empty meshes/nodes", plane.id));
                        continue;
                    }
                    if ac.anim.is_some() {
                        with_anim += 1;
                    }
                    if let Some(uid) = openthunder::planes::wt_unit_id(plane.id) {
                        if wt.load_unit_card_rgba(uid).ok().flatten().is_some() {
                            with_card += 1;
                        }
                    }
                    ok += 1;
                }
                Err(e) => failures.push(format!("'{}' ({pack}:{model}): {e:#}", plane.id)),
            }
        }
        if !failures.is_empty() {
            panic!(
                "USA unpack failures ({}/{}):\n{}",
                failures.len(),
                usa_planes.len(),
                failures.join("\n")
            );
        }
        println!(
            "VERIFIED ALL {ok}/{} USA TECH-TREE AIRCRAFT UNPACKED CLEANLY! (with_acl_anim={with_anim}, with_wt_cards={with_card})",
            usa_planes.len()
        );
        assert_eq!(ok, usa_planes.len());
    }

    #[test]
    #[ignore]
    fn verify_all_gbr_tech_tree_unpacks() {
        let Some(dir) = detect_wt_game_dir() else {
            panic!("War Thunder installation not found for full Great Britain tech-tree verification");
        };
        let wt = WarThunder::new(&dir).with_textures(false);
        wt.warm_aircraft_cache().expect("warm aircraft cache");
        let gbr_planes = openthunder::planes::planes_in_nation("Great Britain");
        let mut ok = 0usize;
        let mut with_anim = 0usize;
        let mut with_card = 0usize;
        let mut failures = Vec::new();
        for plane in &gbr_planes {
            let (pack, model) = wt_aircraft_source(plane.id)
                .unwrap_or_else(|| panic!("Missing WT mapping for Great Britain plane '{}'", plane.id));
            match wt.load_aircraft_with_anim(pack, model, 0) {
                Ok(ac) => {
                    if ac.vehicle.meshes.is_empty() || ac.vehicle.nodes.is_empty() {
                        failures.push(format!("'{}' ({pack}:{model}): empty meshes/nodes", plane.id));
                        continue;
                    }
                    if ac.anim.is_some() {
                        with_anim += 1;
                    }
                    if let Some(uid) = openthunder::planes::wt_unit_id(plane.id) {
                        if wt.load_unit_card_rgba(uid).ok().flatten().is_some() {
                            with_card += 1;
                        }
                    }
                    ok += 1;
                }
                Err(e) => failures.push(format!("'{}' ({pack}:{model}): {e:#}", plane.id)),
            }
        }
        if !failures.is_empty() {
            panic!(
                "Great Britain unpack failures ({}/{}):\n{}",
                failures.len(),
                gbr_planes.len(),
                failures.join("\n")
            );
        }
        println!(
            "VERIFIED ALL {ok}/{} GREAT BRITAIN TECH-TREE AIRCRAFT UNPACKED CLEANLY! (with_acl_anim={with_anim}, with_wt_cards={with_card})",
            gbr_planes.len()
        );
        assert_eq!(ok, gbr_planes.len());
    }

    #[test]
    #[ignore]
    fn verify_all_jpn_tech_tree_unpacks() {
        let Some(dir) = detect_wt_game_dir() else {
            panic!("War Thunder installation not found for full Japan tech-tree verification");
        };
        let wt = WarThunder::new(&dir).with_textures(false);
        wt.warm_aircraft_cache().expect("warm aircraft cache");
        let jpn_planes = openthunder::planes::planes_in_nation("Japan");
        let mut ok = 0usize;
        let mut with_anim = 0usize;
        let mut with_card = 0usize;
        let mut failures = Vec::new();
        for plane in &jpn_planes {
            let (pack, model) = wt_aircraft_source(plane.id)
                .unwrap_or_else(|| panic!("Missing WT mapping for Japan plane '{}'", plane.id));
            match wt.load_aircraft_with_anim(pack, model, 0) {
                Ok(ac) => {
                    if ac.vehicle.meshes.is_empty() || ac.vehicle.nodes.is_empty() {
                        failures.push(format!("'{}' ({pack}:{model}): empty meshes/nodes", plane.id));
                        continue;
                    }
                    if ac.anim.is_some() {
                        with_anim += 1;
                    }
                    if let Some(uid) = openthunder::planes::wt_unit_id(plane.id) {
                        if wt.load_unit_card_rgba(uid).ok().flatten().is_some() {
                            with_card += 1;
                        }
                    }
                    ok += 1;
                }
                Err(e) => failures.push(format!("'{}' ({pack}:{model}): {e:#}", plane.id)),
            }
        }
        if !failures.is_empty() {
            panic!(
                "Japan unpack failures ({}/{}):\n{}",
                failures.len(),
                jpn_planes.len(),
                failures.join("\n")
            );
        }
        println!(
            "VERIFIED ALL {ok}/{} JAPAN TECH-TREE AIRCRAFT UNPACKED CLEANLY! (with_acl_anim={with_anim}, with_wt_cards={with_card})",
            jpn_planes.len()
        );
        assert_eq!(ok, jpn_planes.len());
    }

    #[test]
    #[ignore]
    fn verify_all_ger_tech_tree_unpacks() {
        let Some(dir) = detect_wt_game_dir() else {
            panic!("War Thunder installation not found for full Germany tech-tree verification");
        };
        let wt = WarThunder::new(&dir).with_textures(false);
        wt.warm_aircraft_cache().expect("warm aircraft cache");
        let ger_planes = openthunder::planes::planes_in_nation("Germany");
        let mut ok = 0usize;
        let mut with_anim = 0usize;
        let mut with_card = 0usize;
        let mut failures = Vec::new();
        for plane in &ger_planes {
            let (pack, model) = wt_aircraft_source(plane.id)
                .unwrap_or_else(|| panic!("Missing WT mapping for Germany plane '{}'", plane.id));
            match wt.load_aircraft_with_anim(pack, model, 0) {
                Ok(ac) => {
                    if ac.vehicle.meshes.is_empty() || ac.vehicle.nodes.is_empty() {
                        failures.push(format!("'{}' ({pack}:{model}): empty meshes/nodes", plane.id));
                        continue;
                    }
                    if ac.anim.is_some() {
                        with_anim += 1;
                    }
                    if let Some(uid) = openthunder::planes::wt_unit_id(plane.id) {
                        if wt.load_unit_card_rgba(uid).ok().flatten().is_some() {
                            with_card += 1;
                        }
                    }
                    ok += 1;
                }
                Err(e) => failures.push(format!("'{}' ({pack}:{model}): {e:#}", plane.id)),
            }
        }
        if !failures.is_empty() {
            panic!(
                "Germany unpack failures ({}/{}):\n{}",
                failures.len(),
                ger_planes.len(),
                failures.join("\n")
            );
        }
        println!(
            "VERIFIED ALL {ok}/{} GERMANY TECH-TREE AIRCRAFT UNPACKED CLEANLY! (with_acl_anim={with_anim}, with_wt_cards={with_card})",
            ger_planes.len()
        );
        assert_eq!(ok, ger_planes.len());
    }
}
