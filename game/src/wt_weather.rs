//! Direct War Thunder Weather & Multi-Layer Volumetric Cloud System.
//!
//! Reads authentic War Thunder weather profiles from `aces.vromfs.bin`
//! (`gamedata/environments/weather_types_aviation.blk`, `*_winter.blk`,
//! `*_naval_open_sea.blk`) and each level's `windDir` / `max_wind_strength`,
//! generating:
//! - Multi-layer camera-facing **volumetric textured cumulus banks** using real
//!   War Thunder `smoke_soft_8x8_a_tex_a` billows (sunlit warm upper lobes +
//!   cool shadowed cloud bases, drifting continuously with map wind!)
//! - High-altitude **War Thunder cirrus/stratus cloud ceiling** (`strata_clouds_simple`)
//! - **In-cloud mist/fog density modulation** when flying directly inside cloud banks
//! - **Dynamic 3D rain / winter snow precipitation streaks** & **thunderstorm lightning**
//! - Live weather switching anytime with **`[F7]`** (auto-selected per theater/map!)

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use wt_unpack::blk::{Block, Value};

use crate::camera::ChaseCamera;
use crate::world::{Ground, WorldEntity};
use crate::wt_assets::WtProvider;
use crate::wt_lighting::WtSunLight;
use crate::wt_maps::WtMapManager;
use crate::wt_vfx::WtVfxLibrary;

/// Authentic War Thunder aviation weather presets directly matching `weather_types_aviation.blk`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum WtWeatherKind {
    Clear,
    #[default]
    Good,
    Hazy,
    ThinClouds,
    Cloudy,
    Overcast,
    Rain,
    Thunder,
    Snow,
}

impl WtWeatherKind {
    pub const ALL: [WtWeatherKind; 9] = [
        Self::Clear,
        Self::Good,
        Self::Hazy,
        Self::ThinClouds,
        Self::Cloudy,
        Self::Overcast,
        Self::Rain,
        Self::Thunder,
        Self::Snow,
    ];

    pub fn blk_key(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Good => "good",
            Self::Hazy => "hazy",
            Self::ThinClouds => "thin_clouds",
            Self::Cloudy => "cloudy",
            Self::Overcast => "overcast",
            Self::Rain => "rain",
            Self::Thunder => "thunder",
            Self::Snow => "overcast",
        }
    }

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|&k| k == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    pub fn label(self, cjk: bool) -> &'static str {
        match (self, cjk) {
            (Self::Clear, true) => "晴空万里",
            (Self::Good, true) => "晴间积云",
            (Self::Hazy, true) => "薄雾微霭",
            (Self::ThinClouds, true) => "高空薄云",
            (Self::Cloudy, true) => "多云翻涌",
            (Self::Overcast, true) => "阴云密布",
            (Self::Rain, true) => "阴雨低云",
            (Self::Thunder, true) => "雷暴积雨云",
            (Self::Snow, true) => "冬雪漫天",
            (Self::Clear, false) => "Clear",
            (Self::Good, false) => "Good Cumulus",
            (Self::Hazy, false) => "Hazy",
            (Self::ThinClouds, false) => "Thin Clouds",
            (Self::Cloudy, false) => "Cloudy",
            (Self::Overcast, false) => "Overcast",
            (Self::Rain, false) => "Rain",
            (Self::Thunder, false) => "Thunderstorm",
            (Self::Snow, false) => "Winter Snow",
        }
    }

    /// Choose an authentic default weather type for each War Thunder map theater!
    pub fn default_for_map(stem: &str) -> Self {
        let l = stem.to_ascii_lowercase();
        if l.contains("winter") || l.contains("snow") || l.ends_with("_w") {
            Self::Snow
        } else if l.contains("tunisia") || l.contains("desert") || l.contains("africa") || l.contains("spain") {
            Self::Hazy
        } else if l.contains("norway") || l.contains("falklands") || l.contains("ireland") || l.contains("dover") {
            Self::Cloudy
        } else if l.contains("britain") || l.contains("bulge") || l.contains("hurtgen") || l.contains("ruhr") {
            Self::Good
        } else if l.contains("midway") || l.contains("saipan") || l.contains("guadalcanal") || l.contains("sicily") || l.contains("malta") {
            Self::Good
        } else {
            Self::Good
        }
    }
}

/// Parsed War Thunder cloud & atmosphere profile from `weather_types_aviation.blk`.
#[derive(Clone, Debug)]
pub struct WtWeatherProfile {
    pub kind: WtWeatherKind,
    pub layer0_coverage: f32,
    pub layer0_start_m: f32,
    pub layer0_thickness_m: f32,
    pub layer0_density: f32,
    pub layer1_coverage: f32,
    pub layer1_start_m: f32,
    pub strata_amount: f32,
    pub strata_alt_m: f32,
    pub sun_scale: f32,
    pub fog_start_m: f32,
    pub fog_end_m: f32,
    pub cloud_top_tint: Color,
    pub cloud_base_tint: Color,
    pub rain_intensity: f32,
    pub snow_intensity: f32,
    pub thunder_enabled: bool,
}

impl WtWeatherProfile {
    pub fn preset(kind: WtWeatherKind) -> Self {
        match kind {
            WtWeatherKind::Clear => Self {
                kind,
                layer0_coverage: 0.14,
                layer0_start_m: 2800.0,
                layer0_thickness_m: 1200.0,
                layer0_density: 0.42,
                layer1_coverage: 0.10,
                layer1_start_m: 5800.0,
                strata_amount: 0.12,
                strata_alt_m: 7600.0,
                sun_scale: 1.05,
                fog_start_m: 22_000.0,
                fog_end_m: 70_000.0,
                cloud_top_tint: Color::srgba(1.0, 0.99, 0.96, 0.62),
                cloud_base_tint: Color::srgba(0.76, 0.82, 0.90, 0.56),
                rain_intensity: 0.0,
                snow_intensity: 0.0,
                thunder_enabled: false,
            },
            WtWeatherKind::Good => Self {
                kind,
                layer0_coverage: 0.42,
                layer0_start_m: 2100.0,
                layer0_thickness_m: 1900.0,
                layer0_density: 0.74,
                layer1_coverage: 0.28,
                layer1_start_m: 5200.0,
                strata_amount: 0.22,
                strata_alt_m: 7400.0,
                sun_scale: 1.0,
                fog_start_m: 18_000.0,
                fog_end_m: 62_000.0,
                cloud_top_tint: Color::srgba(0.99, 0.97, 0.93, 0.72),
                cloud_base_tint: Color::srgba(0.68, 0.75, 0.84, 0.66),
                rain_intensity: 0.0,
                snow_intensity: 0.0,
                thunder_enabled: false,
            },
            WtWeatherKind::Hazy => Self {
                kind,
                layer0_coverage: 0.22,
                layer0_start_m: 1700.0,
                layer0_thickness_m: 1400.0,
                layer0_density: 0.52,
                layer1_coverage: 0.18,
                layer1_start_m: 4400.0,
                strata_amount: 0.20,
                strata_alt_m: 7200.0,
                sun_scale: 0.92,
                fog_start_m: 9_000.0,
                fog_end_m: 38_000.0,
                cloud_top_tint: Color::srgba(0.98, 0.93, 0.85, 0.62),
                cloud_base_tint: Color::srgba(0.74, 0.72, 0.70, 0.58),
                rain_intensity: 0.0,
                snow_intensity: 0.0,
                thunder_enabled: false,
            },
            WtWeatherKind::ThinClouds => Self {
                kind,
                layer0_coverage: 0.12,
                layer0_start_m: 2200.0,
                layer0_thickness_m: 1100.0,
                layer0_density: 0.45,
                layer1_coverage: 0.68,
                layer1_start_m: 3900.0,
                strata_amount: 0.42,
                strata_alt_m: 6800.0,
                sun_scale: 0.94,
                fog_start_m: 16_000.0,
                fog_end_m: 56_000.0,
                cloud_top_tint: Color::srgba(0.96, 0.97, 0.99, 0.56),
                cloud_base_tint: Color::srgba(0.74, 0.79, 0.86, 0.50),
                rain_intensity: 0.0,
                snow_intensity: 0.0,
                thunder_enabled: false,
            },
            WtWeatherKind::Cloudy => Self {
                kind,
                layer0_coverage: 0.58,
                layer0_start_m: 1650.0,
                layer0_thickness_m: 2200.0,
                layer0_density: 0.78,
                layer1_coverage: 0.52,
                layer1_start_m: 4200.0,
                strata_amount: 0.36,
                strata_alt_m: 6800.0,
                sun_scale: 0.80,
                fog_start_m: 12_000.0,
                fog_end_m: 44_000.0,
                cloud_top_tint: Color::srgba(0.92, 0.94, 0.97, 0.78),
                cloud_base_tint: Color::srgba(0.55, 0.61, 0.70, 0.74),
                rain_intensity: 0.0,
                snow_intensity: 0.0,
                thunder_enabled: false,
            },
            WtWeatherKind::Overcast => Self {
                kind,
                layer0_coverage: 0.76,
                layer0_start_m: 1450.0,
                layer0_thickness_m: 2400.0,
                layer0_density: 0.86,
                layer1_coverage: 0.78,
                layer1_start_m: 3600.0,
                strata_amount: 0.58,
                strata_alt_m: 6000.0,
                sun_scale: 0.58,
                fog_start_m: 8_500.0,
                fog_end_m: 32_000.0,
                cloud_top_tint: Color::srgba(0.84, 0.87, 0.92, 0.82),
                cloud_base_tint: Color::srgba(0.46, 0.51, 0.58, 0.80),
                rain_intensity: 0.0,
                snow_intensity: 0.0,
                thunder_enabled: false,
            },
            WtWeatherKind::Rain => Self {
                kind,
                layer0_coverage: 0.80,
                layer0_start_m: 1300.0,
                layer0_thickness_m: 2400.0,
                layer0_density: 0.88,
                layer1_coverage: 0.75,
                layer1_start_m: 3200.0,
                strata_amount: 0.64,
                strata_alt_m: 5600.0,
                sun_scale: 0.48,
                fog_start_m: 5_500.0,
                fog_end_m: 24_000.0,
                cloud_top_tint: Color::srgba(0.76, 0.80, 0.86, 0.84),
                cloud_base_tint: Color::srgba(0.36, 0.41, 0.48, 0.84),
                rain_intensity: 0.85,
                snow_intensity: 0.0,
                thunder_enabled: false,
            },
            WtWeatherKind::Thunder => Self {
                kind,
                layer0_coverage: 0.88,
                layer0_start_m: 1250.0,
                layer0_thickness_m: 2800.0,
                layer0_density: 0.92,
                layer1_coverage: 0.82,
                layer1_start_m: 3100.0,
                strata_amount: 0.68,
                strata_alt_m: 5400.0,
                sun_scale: 0.42,
                fog_start_m: 4_800.0,
                fog_end_m: 21_000.0,
                cloud_top_tint: Color::srgba(0.68, 0.72, 0.80, 0.88),
                cloud_base_tint: Color::srgba(0.28, 0.32, 0.40, 0.88),
                rain_intensity: 1.0,
                snow_intensity: 0.0,
                thunder_enabled: true,
            },
            WtWeatherKind::Snow => Self {
                kind,
                layer0_coverage: 0.70,
                layer0_start_m: 1450.0,
                layer0_thickness_m: 2100.0,
                layer0_density: 0.80,
                layer1_coverage: 0.65,
                layer1_start_m: 3600.0,
                strata_amount: 0.55,
                strata_alt_m: 6200.0,
                sun_scale: 0.68,
                fog_start_m: 6_500.0,
                fog_end_m: 28_000.0,
                cloud_top_tint: Color::srgba(0.90, 0.93, 0.98, 0.80),
                cloud_base_tint: Color::srgba(0.62, 0.68, 0.78, 0.76),
                rain_intensity: 0.0,
                snow_intensity: 0.90,
                thunder_enabled: false,
            },
        }
    }
}

fn blk_scalar_or_mid(block: &Block, key: &str) -> Option<f32> {
    block.params.iter().find_map(|(k, v)| {
        if k == key {
            match *v {
                Value::Real(r) => Some(r),
                Value::Int(i) => Some(i as f32),
                Value::Point2([a, b]) => Some(0.5 * (a + b)),
                _ => None,
            }
        } else {
            None
        }
    })
}

/// Refines a weather preset using real War Thunder `weather_types_aviation.blk` values!
pub fn parse_weather_from_wt_blk(kind: WtWeatherKind, root: Option<&Block>) -> WtWeatherProfile {
    let mut prof = WtWeatherProfile::preset(kind);
    let Some(root) = root else {
        return prof;
    };
    let Some(wb) = root.blocks.iter().find(|b| b.name == kind.blk_key()) else {
        return prof;
    };
    if let Some(cgen) = wb.blocks.iter().find(|b| b.name == "clouds_weather_gen") {
        if let Some(c0) = blk_scalar_or_mid(cgen, "layers[0].coverage") {
            prof.layer0_coverage = c0.clamp(0.08, 0.95);
        }
        if let Some(c1) = blk_scalar_or_mid(cgen, "layers[1].coverage") {
            prof.layer1_coverage = c1.clamp(0.05, 0.95);
        }
    }
    if let Some(form) = wb.blocks.iter().find(|b| b.name == "clouds_form") {
        if let Some(s0) = blk_scalar_or_mid(form, "layers[0].startAt") {
            prof.layer0_start_m = (s0 * 1000.0).clamp(1100.0, 4200.0);
        }
        if let Some(th0) = blk_scalar_or_mid(form, "layers[0].thickness") {
            prof.layer0_thickness_m = (th0 * 600.0).clamp(900.0, 3200.0);
        }
        if let Some(d0) = blk_scalar_or_mid(form, "layers[0].density") {
            prof.layer0_density = d0.clamp(0.25, 0.95);
        }
        if let Some(s1) = blk_scalar_or_mid(form, "layers[1].startAt") {
            prof.layer1_start_m = (s1 * 1000.0).clamp(2800.0, 7200.0);
        }
    }
    if let Some(st) = wb.blocks.iter().find(|b| b.name == "strata_clouds") {
        if let Some(alt) = blk_scalar_or_mid(st, "altitude") {
            prof.strata_alt_m = (alt * 1000.0).clamp(5000.0, 9500.0);
        }
        if let Some(amt) = blk_scalar_or_mid(st, "amount") {
            prof.strata_amount = amt.clamp(0.0, 0.85);
        }
    }
    prof
}

/// Live War Thunder weather state shared with audio & HUD.
#[derive(Resource)]
pub struct WtWeatherState {
    pub kind: WtWeatherKind,
    pub profile: WtWeatherProfile,
    pub wind_vel: Vec3,
    pub in_cloud_density: f32,
    pub lightning_flash: f32,
    pub thunder_timer: f32,
    pub toast_timer: f32,
    pub applied_map_stem: String,
    pub clouds_spawned_with_vfx: bool,
    pub needs_rebuild: bool,
    pub manual_override: bool,
    cloud_centers: Vec<(Vec3, f32)>,
    rng: u64,
}

impl Default for WtWeatherState {
    fn default() -> Self {
        let kind = WtWeatherKind::Good;
        Self {
            kind,
            profile: WtWeatherProfile::preset(kind),
            wind_vel: Vec3::new(9.0, 0.0, -7.0),
            in_cloud_density: 0.0,
            lightning_flash: 0.0,
            thunder_timer: 9.0,
            toast_timer: 0.0,
            applied_map_stem: String::new(),
            clouds_spawned_with_vfx: false,
            needs_rebuild: true,
            manual_override: false,
            cloud_centers: Vec::new(),
            rng: 0xC10D_5EAD_2026_1226,
        }
    }
}

impl WtWeatherState {
    fn next_f32(&mut self) -> f32 {
        self.rng = self
            .rng
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.rng >> 40) as f32) / ((1u64 << 24) as f32)
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + self.next_f32() * (hi - lo)
    }
}

#[derive(Component)]
struct WtCloudBillboard {
    roll: f32,
    drift_scale: f32,
}

#[derive(Component)]
struct WtStrataCeiling;

#[derive(Component)]
struct WtPrecipDrop {
    offset: Vec3,
    fall_speed: f32,
}

#[derive(Component)]
struct WtWeatherToastRoot;

#[derive(Component)]
struct WtWeatherToastText;

#[derive(Resource)]
struct WeatherMeshes {
    cloud_quad: Handle<Mesh>,
    strata_plane: Handle<Mesh>,
    rain_mesh: Handle<Mesh>,
    snow_mesh: Handle<Mesh>,
    rain_mat: Handle<StandardMaterial>,
    snow_mat: Handle<StandardMaterial>,
}

pub struct WtWeatherPlugin;

impl Plugin for WtWeatherPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WtWeatherState>()
            .add_systems(Startup, setup_weather_assets)
            .add_systems(PostStartup, spawn_weather_toast_ui)
            .add_systems(
                Update,
                (
                    cycle_weather_key,
                    sync_weather_with_map,
                    rebuild_volumetric_clouds,
                    animate_volumetric_clouds_and_weather,
                    apply_weather_fog_to_camera,
                    update_weather_toast_ui,
                )
                    .chain(),
            );
    }
}

fn spawn_weather_toast_ui(mut commands: Commands, art: Res<crate::hud::instruments::Instruments>) {
    use crate::hud::instruments::{Dock, PointSize, panel};

    // Leave the objective clear while cycling the weather in flight.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            Dock(13., 258., 260., 34.),
            panel(&art.tape),
            GlobalZIndex(22),
            WtWeatherToastRoot,
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new(""),
                TextFont::default(),
                PointSize(14.),
                TextColor(crate::ui_theme::PAPER),
                WtWeatherToastText,
            ));
        });
}

fn update_weather_toast_ui(
    weather: Res<WtWeatherState>,
    font: Option<Res<crate::ai::NameplateFont>>,
    mut root_q: Query<&mut Node, With<WtWeatherToastRoot>>,
    mut text_q: Query<(&mut Text, &mut TextFont), With<WtWeatherToastText>>,
) {
    let show = weather.toast_timer > 0.0;
    if let Ok(mut node) = root_q.single_mut() {
        node.display = if show { Display::Flex } else { Display::None };
    }
    if !show {
        return;
    }
    let cjk = font.as_ref().is_some_and(|f| f.supports_cjk);
    if let Ok((mut text, mut tf)) = text_q.single_mut() {
        if let Some(ref f) = font {
            if tf.font != f.source {
                tf.font = f.source.clone();
            }
        }
        **text = if cjk {
            format!("F7   /   天气   {}", weather.kind.label(true))
        } else {
            format!("F7   /   Weather   {}", weather.kind.label(false))
        };
    }
}

fn setup_weather_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let cloud_quad = meshes.add(Rectangle::new(2.0, 1.35));
    let strata_plane = meshes.add(Plane3d::default().mesh().size(140_000.0, 140_000.0));
    let rain_mesh = meshes.add(Cuboid::new(0.035, 2.8, 0.035));
    let snow_mesh = meshes.add(Rectangle::new(0.14, 0.14));
    let rain_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.76, 0.84, 0.94, 0.38),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let snow_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.96, 0.98, 1.0, 0.62),
        unlit: true,
        double_sided: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    commands.insert_resource(WeatherMeshes {
        cloud_quad,
        strata_plane,
        rain_mesh,
        snow_mesh,
        rain_mat,
        snow_mat,
    });
}

/// Press `[F7]` anytime to cycle War Thunder weather presets live!
fn cycle_weather_key(
    keys: Res<ButtonInput<KeyCode>>,
    wt: Option<Res<WtProvider>>,
    mut weather: ResMut<WtWeatherState>,
    mut audio: Option<ResMut<crate::audio::AudioEventQueue>>,
) {
    if !keys.just_pressed(KeyCode::F7) {
        return;
    }
    weather.kind = weather.kind.next();
    weather.manual_override = true;
    weather.toast_timer = 3.5;
    let blk_path = if weather.kind == WtWeatherKind::Snow {
        "gamedata/environments/weather_types_aviation_winter.blk"
    } else {
        "gamedata/environments/weather_types_aviation.blk"
    };
    let blk = wt
        .as_ref()
        .and_then(|p| p.provider.load_vrom_blk(blk_path).ok().flatten());
    weather.profile = parse_weather_from_wt_blk(weather.kind, blk.as_ref());
    weather.needs_rebuild = true;
    if let Some(ref mut a) = audio {
        a.push_ui_click();
    }
    info!(
        "Switched War Thunder weather to: {} ({:?})",
        weather.kind.label(false),
        weather.kind
    );
}

fn sync_weather_with_map(
    wt: Option<Res<WtProvider>>,
    mgr: Option<Res<WtMapManager>>,
    vfx: Option<Res<WtVfxLibrary>>,
    mut weather: ResMut<WtWeatherState>,
) {
    let vfx_ready = vfx.as_deref().is_some_and(|v| v.ready);
    if vfx_ready && !weather.clouds_spawned_with_vfx {
        weather.needs_rebuild = true;
    }
    let Some(mgr) = mgr else {
        return;
    };
    if mgr.active_stem.is_empty() || weather.applied_map_stem == mgr.active_stem {
        return;
    }
    weather.applied_map_stem = mgr.active_stem.clone();
    if !weather.manual_override {
        weather.kind = WtWeatherKind::default_for_map(&mgr.active_stem);
    }

    // Read map's real `windDir`, `max_wind_strength`, and `weatherTypes` BLK from `aces.vromfs.bin`!
    let mut weather_blk_path = "gamedata/environments/weather_types_aviation.blk".to_string();
    if let Some(wt_p) = wt.as_ref() {
        if let Ok(Some(lvl)) = wt_p.provider.load_level_lighting_blk(&mgr.active_stem) {
            let wind_speed = blk_scalar_or_mid(&lvl, "max_wind_strength").unwrap_or(6.0);
            if let Some(Value::Point2([wx, wz])) = lvl
                .params
                .iter()
                .find(|(k, _)| k == "windDir")
                .map(|(_, v)| v)
            {
                let d = Vec3::new(*wx, 0.0, *wz).normalize_or(Vec3::X);
                weather.wind_vel = d * (wind_speed * 2.4).clamp(4.0, 26.0);
            }
            if let Some(Value::Str(wt_path)) = lvl
                .params
                .iter()
                .find(|(k, _)| k == "weatherTypes")
                .map(|(_, v)| v)
            {
                weather_blk_path = wt_path.clone();
            }
        }
        let wblk = wt_p
            .provider
            .load_vrom_blk(&weather_blk_path)
            .ok()
            .flatten();
        weather.profile = parse_weather_from_wt_blk(weather.kind, wblk.as_ref());
    } else {
        weather.profile = WtWeatherProfile::preset(weather.kind);
    }
    weather.needs_rebuild = true;
}

#[allow(clippy::too_many_arguments)]
fn rebuild_volumetric_clouds(
    mut commands: Commands,
    assets: Res<WeatherMeshes>,
    vfx: Option<Res<WtVfxLibrary>>,
    ground: Res<Ground>,
    mut weather: ResMut<WtWeatherState>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    existing_clouds: Query<Entity, With<WtCloudBillboard>>,
    existing_strata: Query<Entity, With<WtStrataCeiling>>,
    existing_precip: Query<Entity, With<WtPrecipDrop>>,
) {
    if !weather.needs_rebuild {
        return;
    }
    let Some(vfx) = vfx else {
        return;
    };
    if !vfx.ready || vfx.cloud_sunlit_mats.is_empty() {
        // Wait until WT cloud puff textures finish unpacking (~0.3s) — never spawn low-poly sphere clouds!
        return;
    }
    weather.needs_rebuild = false;
    weather.clouds_spawned_with_vfx = true;

    for e in &existing_clouds {
        commands.entity(e).despawn();
    }
    for e in &existing_strata {
        commands.entity(e).despawn();
    }
    for e in &existing_precip {
        commands.entity(e).despawn();
    }
    weather.cloud_centers.clear();

    let prof = weather.profile.clone();
    let floor_m = ground.safe_combat_floor();
    let l0_base = (floor_m + 1150.0).max(prof.layer0_start_m);
    let l1_base = (l0_base + prof.layer0_thickness_m * 0.95).max(prof.layer1_start_m);

    // Clone & tint WT cloud puff materials for this exact weather lighting!
    let mut sunlit_mats = Vec::with_capacity(vfx.cloud_sunlit_mats.len());
    for h in &vfx.cloud_sunlit_mats {
        if let Some(m) = materials.get(h).cloned() {
            let mut m = m;
            m.base_color = prof.cloud_top_tint;
            sunlit_mats.push(materials.add(m));
        }
    }
    let mut shade_mats = Vec::with_capacity(vfx.cloud_shade_mats.len());
    for h in &vfx.cloud_shade_mats {
        if let Some(m) = materials.get(h).cloned() {
            let mut m = m;
            m.base_color = prof.cloud_base_tint;
            shade_mats.push(materials.add(m));
        }
    }
    if sunlit_mats.is_empty() || shade_mats.is_empty() {
        return;
    }

    // Seed deterministically per weather & map!
    weather.rng = 0xC10D_5EAD_2026_1226 ^ (weather.kind as u64 * 0x9E37_79B9_7F4A_7C15);

    // 1. Layer 0: Multi-lobe Volumetric Cumulus Towers (real War Thunder textured billows!)
    let cluster_count = ((26.0 + prof.layer0_coverage * 68.0) as usize).clamp(16, 86);
    for c_idx in 0..cluster_count {
        let angle = weather.range(0.0, std::f32::consts::TAU);
        let dist = weather.range(1200.0, 26_000.0);
        let cx = angle.cos() * dist;
        let cz = angle.sin() * dist;
        let cy = l0_base + weather.range(0.0, prof.layer0_thickness_m * 0.65);
        let radius = weather.range(240.0, 620.0) * (0.8 + prof.layer0_density * 0.5);
        weather.cloud_centers.push((Vec3::new(cx, cy, cz), radius * 1.15));

        let lobes = 5 + (c_idx % 4);
        for l in 0..lobes {
            let frac = l as f32 / (lobes.max(1) as f32);
            let ox = weather.range(-radius * 0.85, radius * 0.85);
            let oz = weather.range(-radius * 0.85, radius * 0.85);
            let oy = (frac - 0.35) * radius * 0.52 + weather.range(-40.0, 60.0);
            let sx = radius * weather.range(0.55, 1.05);
            let sy = radius * weather.range(0.42, 0.78);
            let mat = if oy < 0.0 {
                shade_mats[(c_idx + l) % shade_mats.len()].clone()
            } else {
                sunlit_mats[(c_idx + l) % sunlit_mats.len()].clone()
            };
            let roll = weather.range(-0.35, 0.35);
            commands.spawn((
                Mesh3d(assets.cloud_quad.clone()),
                MeshMaterial3d(mat),
                Transform::from_xyz(cx + ox, cy + oy, cz + oz).with_scale(Vec3::new(sx, sy, 1.0)),
                NotShadowCaster,
                WtCloudBillboard {
                    roll,
                    drift_scale: 1.0,
                },
                WorldEntity,
            ));
        }
    }

    // 2. Layer 1: High-Altitude Altocumulus Banks!
    let hi_clusters = ((12.0 + prof.layer1_coverage * 32.0) as usize).clamp(8, 42);
    for c_idx in 0..hi_clusters {
        let angle = weather.range(0.0, std::f32::consts::TAU);
        let dist = weather.range(2500.0, 34_000.0);
        let cx = angle.cos() * dist;
        let cz = angle.sin() * dist;
        let cy = l1_base + weather.range(-180.0, 520.0);
        let radius = weather.range(420.0, 920.0);
        for l in 0..3 {
            let ox = weather.range(-radius * 0.8, radius * 0.8);
            let oz = weather.range(-radius * 0.8, radius * 0.8);
            let oy = weather.range(-45.0, 55.0);
            let sx = radius * weather.range(0.65, 1.15);
            let sy = radius * weather.range(0.32, 0.55);
            let mat = sunlit_mats[(c_idx + l) % sunlit_mats.len()].clone();
            let roll = weather.range(-0.22, 0.22);
            commands.spawn((
                Mesh3d(assets.cloud_quad.clone()),
                MeshMaterial3d(mat),
                Transform::from_xyz(cx + ox, cy + oy, cz + oz).with_scale(Vec3::new(sx, sy, 1.0)),
                NotShadowCaster,
                WtCloudBillboard {
                    roll,
                    drift_scale: 1.35,
                },
                WorldEntity,
            ));
        }
    }

    // 3. High-Altitude War Thunder Cirrus / Stratus Sky Ceiling (`strata_clouds_simple`)!
    if prof.strata_amount > 0.04 {
        if let Some(ref base_h) = vfx.strata_cloud_mat {
            if let Some(mut smat) = materials.get(base_h).cloned() {
                let c = prof.cloud_top_tint.to_srgba();
                smat.base_color = Color::srgba(
                    c.red,
                    c.green,
                    c.blue,
                    (prof.strata_amount * 0.65).clamp(0.10, 0.52),
                );
                let strata_mat = materials.add(smat);
                commands.spawn((
                    Mesh3d(assets.strata_plane.clone()),
                    MeshMaterial3d(strata_mat),
                    Transform::from_xyz(0.0, prof.strata_alt_m.max(floor_m + 5200.0), 0.0),
                    NotShadowCaster,
                    WtStrataCeiling,
                    WorldEntity,
                ));
            }
        }
    }

    // 4. 3D Rain / Winter Snow Precipitation Streaks around the active camera!
    let is_snow = prof.snow_intensity > 0.1;
    let is_rain = prof.rain_intensity > 0.1;
    if is_snow || is_rain {
        let count = if is_snow { 150 } else { 180 };
        let mesh = if is_snow {
            assets.snow_mesh.clone()
        } else {
            assets.rain_mesh.clone()
        };
        let mat = if is_snow {
            assets.snow_mat.clone()
        } else {
            assets.rain_mat.clone()
        };
        for _ in 0..count {
            let ox = weather.range(-48.0, 48.0);
            let oy = weather.range(-26.0, 32.0);
            let oz = weather.range(-56.0, 22.0);
            let fall = if is_snow {
                weather.range(5.5, 10.0)
            } else {
                weather.range(38.0, 56.0)
            };
            commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_xyz(ox, oy, oz),
                NotShadowCaster,
                WtPrecipDrop {
                    offset: Vec3::new(ox, oy, oz),
                    fall_speed: fall,
                },
            ));
        }
    }

    info!(
        "Generated War Thunder volumetric weather '{}': {} cumulus clusters + {} high banks (base={:.0}m, strata={:.0}m, rain={:.1}, snow={:.1})",
        prof.kind.label(false),
        cluster_count,
        hi_clusters,
        l0_base,
        prof.strata_alt_m,
        prof.rain_intensity,
        prof.snow_intensity,
    );
}

#[allow(clippy::too_many_arguments)]
fn animate_volumetric_clouds_and_weather(
    time: Res<Time>,
    mut weather: ResMut<WtWeatherState>,
    mut audio: Option<ResMut<crate::audio::AudioEventQueue>>,
    cam_q: Query<&Transform, (With<ChaseCamera>, Without<WtCloudBillboard>, Without<WtPrecipDrop>)>,
    mut sun_q: Query<&mut DirectionalLight, With<WtSunLight>>,
    mut clouds_q: Query<(&mut Transform, &WtCloudBillboard), Without<WtPrecipDrop>>,
    mut precip_q: Query<(&mut Transform, &mut WtPrecipDrop), Without<WtCloudBillboard>>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.1);
    if dt <= 0.0 {
        return;
    }
    weather.toast_timer = (weather.toast_timer - dt).max(0.0);

    let (cam_pos, cam_rot) = match cam_q.single() {
        Ok(tf) => (tf.translation, tf.rotation),
        Err(_) => (Vec3::ZERO, Quat::IDENTITY),
    };

    // 1. Drift clouds smoothly with map wind & orient every volumetric billow to face the camera!
    let wind = weather.wind_vel;
    for (mut tf, cb) in &mut clouds_q {
        tf.translation += wind * (cb.drift_scale * dt);
        // Wrap far drifted clouds gently back onto the opposite horizon
        if tf.translation.x > 36_000.0 {
            tf.translation.x -= 72_000.0;
        } else if tf.translation.x < -36_000.0 {
            tf.translation.x += 72_000.0;
        }
        if tf.translation.z > 36_000.0 {
            tf.translation.z -= 72_000.0;
        } else if tf.translation.z < -36_000.0 {
            tf.translation.z += 72_000.0;
        }
        tf.rotation = cam_rot * Quat::from_rotation_z(cb.roll);
    }

    // 2. Compute in-cloud mist density when the player flies straight inside a cumulus bank!
    let mut target_cloud_density = 0.0_f32;
    for &(center, radius) in &weather.cloud_centers {
        let d = cam_pos.distance(center);
        if d < radius {
            let inside = (1.0 - d / radius).clamp(0.0, 1.0);
            target_cloud_density = target_cloud_density.max(inside * weather.profile.layer0_density);
        }
    }
    weather.in_cloud_density += (target_cloud_density - weather.in_cloud_density) * (3.5 * dt).min(1.0);

    // 3. Thunderstorm dynamic lightning flash & distant thunder audio!
    weather.lightning_flash = (weather.lightning_flash - dt * 3.8).max(0.0);
    if weather.profile.thunder_enabled {
        weather.thunder_timer -= dt;
        if weather.thunder_timer <= 0.0 {
            weather.lightning_flash = 1.0;
            weather.thunder_timer = weather.range(8.5, 22.0);
            if let Some(ref mut a) = audio {
                let pan = weather.range(-0.85, 0.85);
                a.push_thunder(pan, weather.range(0.45, 0.85));
            }
        }
    }

    // 4. Modulate sun brightness with weather + in-cloud visibility + lightning!
    let sun_mult = (weather.profile.sun_scale * (1.0 - weather.in_cloud_density * 0.55)
        + weather.lightning_flash * 1.35)
        .clamp(0.22, 2.2);
    let base_lux = bevy::light::light_consts::lux::RAW_SUNLIGHT;
    for mut sun in &mut sun_q {
        sun.illuminance = base_lux * sun_mult;
    }

    // 5. Animate 3D rain / winter snow streaks locked in a looping volume around the camera!
    let is_snow = weather.profile.snow_intensity > 0.1;
    for (mut tf, mut drop) in &mut precip_q {
        drop.offset.y -= drop.fall_speed * dt;
        drop.offset.x += wind.x * 0.25 * dt;
        drop.offset.z += wind.z * 0.25 * dt;
        if drop.offset.y < -26.0 {
            drop.offset.y += 58.0;
        }
        if drop.offset.x > 48.0 {
            drop.offset.x -= 96.0;
        } else if drop.offset.x < -48.0 {
            drop.offset.x += 96.0;
        }
        if drop.offset.z > 24.0 {
            drop.offset.z -= 80.0;
        } else if drop.offset.z < -56.0 {
            drop.offset.z += 80.0;
        }
        tf.translation = cam_pos + cam_rot * drop.offset;
        tf.rotation = if is_snow {
            cam_rot
        } else {
            // Slant rain streaks slightly along wind/velocity
            Quat::from_rotation_z(0.14)
        };
    }
}

/// Applies weather fog & in-cloud whiteout mist cleanly to `ChaseCamera`.
pub fn apply_weather_fog_to_camera(
    weather: Res<WtWeatherState>,
    mut fog_q: Query<&mut DistanceFog, With<ChaseCamera>>,
) {
    let prof = &weather.profile;
    let cloud_m = weather.in_cloud_density.clamp(0.0, 1.0);
    let start = prof.fog_start_m * (1.0 - cloud_m * 0.96) + 25.0 * cloud_m;
    let end = prof.fog_end_m * (1.0 - cloud_m * 0.96) + 460.0 * cloud_m;
    for mut fog in &mut fog_q {
        fog.falloff = FogFalloff::Linear {
            start: start.max(18.0),
            end: end.max(start + 120.0),
        };
        if cloud_m > 0.05 {
            let mist_col = Color::srgb(0.86, 0.89, 0.94);
            fog.color = fog.color.mix(&mist_col, (cloud_m * 0.85).clamp(0.0, 0.9));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_weather_presets_cycle_and_have_valid_altitude_ranges() {
        let mut cur = WtWeatherKind::Clear;
        for _ in 0..WtWeatherKind::ALL.len() {
            let p = WtWeatherProfile::preset(cur);
            assert!(p.layer0_start_m >= 1000.0);
            assert!(p.layer1_start_m > p.layer0_start_m);
            assert!(!cur.label(true).is_empty() && !cur.label(false).is_empty());
            cur = cur.next();
        }
        assert_eq!(cur, WtWeatherKind::Clear);
        assert_eq!(WtWeatherKind::default_for_map("stalingrad_w"), WtWeatherKind::Snow);
        assert_eq!(WtWeatherKind::default_for_map("tunisia"), WtWeatherKind::Hazy);
        assert_eq!(WtWeatherKind::default_for_map("norway"), WtWeatherKind::Cloudy);
    }
}
