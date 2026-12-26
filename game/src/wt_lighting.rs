//! Direct War Thunder atmospheric lighting, physically-based sky scattering,
//! 4K cascaded shadows, per-map `levels/<stem>.blk` sun/temperature/albedo
//! environment synchronization, and runtime Anti-Aliasing + CAS quality toggle.
//!
//! # NVIDIA DLSS 5 / DLSS Status
//! - Bevy 0.19 supports native NVIDIA DLSS Super Resolution (`bevy/dlss` via
//!   `dlss_wgpu`) when compiled with the proprietary NVIDIA `DLSS_SDK`,
//!   `VULKAN_SDK`, and `clang` (`cargo build --release --features dlss`).
//! - NVIDIA **DLSS 5** (3D-Guided Neural Rendering, `sl.dlss_nr.dll` /
//!   `nvngx_dlssnr.dll` / `kFeatureDLSS_NR`) uses partner-restricted NVIDIA
//!   Streamline 2.14+ NDA SDK headers and is not supported by public Streamline
//!   or Bevy/wgpu. We never spoof or fake DLSS 5; when built without the `dlss`
//!   feature, the default pipeline uses Bevy 0.19's **TAA + Contrast Adaptive
//!   Sharpening (CAS) + ACES Filmic Tonemapping + HDR Bloom + Physically-Based
//!   Rayleigh/Mie Atmospheric Scattering + Real-Time Sky IBL + 4096px Cascaded
//!   Shadows** (cycleable with `[F8]`).

use bevy::anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening;
use bevy::anti_alias::fxaa::Fxaa;
use bevy::anti_alias::smaa::Smaa;
use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::light::atmosphere::ScatteringMedium;
use bevy::light::{Atmosphere, ShadowFilteringMethod, SunDisk};
use bevy::prelude::*;
use wt_unpack::blk::{Block, Value};

use crate::camera::ChaseCamera;
use crate::wt_assets::WtProvider;
use crate::wt_maps::WtMapManager;

/// Marker on the primary War Thunder directional sun light entity.
#[derive(Component)]
pub struct WtSunLight;

/// Parsed authentic War Thunder lighting parameters from `aces.vromfs.bin:levels/<stem>.blk`.
#[derive(Clone, Debug)]
pub struct WtMapLightingParams {
    pub sun_dir: Vec3,
    pub sun_color: Color,
    pub sun_illuminance: f32,
    pub ambient_color: Color,
    pub ambient_brightness: f32,
    pub ground_albedo: Vec3,
    pub fog_color: Color,
    pub fog_start: f32,
    pub fog_end: f32,
}

impl Default for WtMapLightingParams {
    fn default() -> Self {
        Self {
            sun_dir: Vec3::new(0.45, 0.56, 0.69).normalize(),
            sun_color: Color::srgb(1.0, 0.96, 0.90),
            sun_illuminance: bevy::light::light_consts::lux::RAW_SUNLIGHT,
            ambient_color: Color::srgb(0.68, 0.80, 0.98),
            ambient_brightness: 1200.0,
            ground_albedo: Vec3::new(0.24, 0.28, 0.22),
            fog_color: Color::srgb(0.58, 0.74, 0.92),
            fog_start: 18_000.0,
            fog_end: 62_000.0,
        }
    }
}

/// Active anti-aliasing & sharpening mode (cycle with `[F8]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AntiAliasMode {
    #[default]
    TaaCas,
    SmaaCas,
    FxaaCas,
    Msaa4,
}

impl AntiAliasMode {
    pub fn next(self) -> Self {
        match self {
            Self::TaaCas => Self::SmaaCas,
            Self::SmaaCas => Self::FxaaCas,
            Self::FxaaCas => Self::Msaa4,
            Self::Msaa4 => Self::TaaCas,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::TaaCas => "TAA + CAS",
            Self::SmaaCas => "SMAA + CAS",
            Self::FxaaCas => "FXAA + CAS",
            Self::Msaa4 => "MSAA 4x",
        }
    }
}

#[derive(Resource, Default)]
pub struct WtLightingState {
    pub applied_stem: String,
    pub aa_mode: AntiAliasMode,
}

pub struct WtLightingPlugin;

impl Plugin for WtLightingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WtLightingState>()
            .add_systems(Startup, spawn_earth_atmosphere)
            .add_systems(PreUpdate, sync_map_lighting_from_wt_blk)
            .add_systems(Update, (sync_map_lighting_from_wt_blk, cycle_aa_mode));
    }
}

/// Spawns Bevy 0.19's physically-based Hillaire 2020 Earth Atmosphere (Rayleigh + Mie + Ozone).
fn spawn_earth_atmosphere(
    mut commands: Commands,
    mut mediums: ResMut<Assets<ScatteringMedium>>,
) {
    let medium = mediums.add(ScatteringMedium::default());
    let mut atmo = Atmosphere::earth(medium);
    atmo.ground_albedo = Vec3::new(0.24, 0.28, 0.22);
    commands.spawn(atmo);
}

fn find_real(block: &Block, name: &str) -> Option<f32> {
    block.params.iter().find_map(|(k, v)| {
        if k == name {
            match *v {
                Value::Real(r) => Some(r),
                Value::Int(i) => Some(i as f32),
                _ => None,
            }
        } else {
            None
        }
    })
}

fn find_str<'a>(block: &'a Block, name: &str) -> Option<&'a str> {
    block.params.iter().find_map(|(k, v)| {
        if k == name {
            if let Value::Str(s) = v {
                Some(s.as_str())
            } else {
                None
            }
        } else {
            None
        }
    })
}

/// Derives authentic War Thunder sun angle, color temperature, ground albedo & aerial haze
/// directly from `levels/<stem>.blk` (`stars{}`, `addWhiteTemp`, `dirt_type`, `average_ground_albedo`).
pub fn lighting_from_level_blk(stem: &str, blk: Option<&Block>) -> WtMapLightingParams {
    let mut params = WtMapLightingParams::default();
    let lower = stem.to_ascii_lowercase();

    let mut lat_deg: f32 = if lower.contains("norway") || lower.contains("ladoga") {
        61.0
    } else if lower.contains("midway") || lower.contains("saipan") || lower.contains("guadalcanal") || lower.contains("wake") || lower.contains("phiphi") {
        16.0
    } else if lower.contains("tunisia") || lower.contains("africa") || lower.contains("sicily") || lower.contains("malta") {
        34.0
    } else {
        49.0
    };
    let mut add_white_temp: f32 = 0.0;
    let mut is_snow = lower.contains("winter") || lower.contains("snow") || lower.ends_with("_w");
    let mut is_desert = lower.contains("tunisia") || lower.contains("desert") || lower.contains("africa");
    let is_ocean = lower.contains("midway")
        || lower.contains("guadalcanal")
        || lower.contains("saipan")
        || lower.contains("wake")
        || lower.contains("iwo")
        || lower.contains("peleliu")
        || lower.contains("honolulu")
        || lower.contains("guam")
        || lower.contains("caribbean")
        || lower.contains("phiphi");
    let mut avg_albedo: Option<f32> = None;

    if let Some(b) = blk {
        if let Some(t) = find_real(b, "addWhiteTemp") {
            add_white_temp = t;
        }
        if let Some(a) = find_real(b, "average_ground_albedo") {
            avg_albedo = Some(a.clamp(0.15, 0.85));
        }
        if let Some(dt) = find_str(b, "dirt_type") {
            if dt.eq_ignore_ascii_case("snow") {
                is_snow = true;
            } else if dt.eq_ignore_ascii_case("sand") {
                is_desert = true;
            }
        }
        if let Some(stars) = b.blocks.iter().find(|sb| sb.name == "stars") {
            if let Some(lat) = find_real(stars, "latitude") {
                lat_deg = lat.clamp(-65.0, 72.0);
            }
        }
    }

    // Authentic solar elevation from geographical latitude & afternoon combat hour (~15:30 local).
    // Low latitudes (Pacific/Med) -> high crisp sun; high latitudes (Norway/Winter) -> dramatic low golden/Arctic sun!
    let abs_lat = lat_deg.abs();
    let elev_deg = (58.0 - abs_lat * 0.56).clamp(21.0, 56.0);
    let elev = elev_deg.to_radians();
    // Deterministic map-specific azimuth so every theater has distinctive dramatic lighting!
    let mut hash: u32 = 2166136261;
    for b in stem.bytes() {
        hash = (hash ^ u32::from(b)).wrapping_mul(16777619);
    }
    let az_deg = 32.0 + ((hash % 110) as f32);
    let az = az_deg.to_radians();
    params.sun_dir = Vec3::new(
        elev.cos() * az.sin(),
        elev.sin(),
        elev.cos() * az.cos(),
    )
    .normalize();

    // Color temperature tint from War Thunder `addWhiteTemp` (+1000 = crisp cold blue-white; -800 = warm golden).
    let temp_norm = (add_white_temp / 1200.0).clamp(-1.0, 1.0);
    let sr = (1.0 - temp_norm * 0.08).clamp(0.86, 1.0);
    let sg = (0.96 - temp_norm.abs() * 0.02).clamp(0.90, 0.99);
    let sb = (0.90 + temp_norm * 0.10).clamp(0.76, 1.0);
    params.sun_color = Color::srgb(sr, sg, sb);

    if is_snow {
        let a = avg_albedo.unwrap_or(0.68);
        params.ground_albedo = Vec3::new(a * 0.92, a * 0.96, a);
        params.ambient_color = Color::srgb(0.72, 0.84, 1.0);
        params.ambient_brightness = 1650.0;
        params.fog_color = Color::srgb(0.74, 0.83, 0.94);
        params.fog_start = 15_000.0;
        params.fog_end = 52_000.0;
    } else if is_desert {
        let a = avg_albedo.unwrap_or(0.42);
        params.ground_albedo = Vec3::new(a * 1.12, a * 0.92, a * 0.65);
        params.ambient_color = Color::srgb(0.94, 0.86, 0.74);
        params.ambient_brightness = 1450.0;
        params.fog_color = Color::srgb(0.82, 0.77, 0.68);
        params.fog_start = 16_000.0;
        params.fog_end = 56_000.0;
    } else if is_ocean {
        params.ground_albedo = Vec3::new(0.12, 0.26, 0.40);
        params.ambient_color = Color::srgb(0.64, 0.82, 1.0);
        params.ambient_brightness = 1320.0;
        params.fog_color = Color::srgb(0.56, 0.77, 0.95);
        params.fog_start = 20_000.0;
        params.fog_end = 68_000.0;
    } else {
        let a = avg_albedo.unwrap_or(0.26);
        params.ground_albedo = Vec3::new(a * 0.92, a * 1.08, a * 0.82);
        params.ambient_color = Color::srgb(0.68, 0.80, 0.96);
        params.ambient_brightness = 1250.0;
        params.fog_color = Color::srgb(0.58, 0.74, 0.90);
        params.fog_start = 18_000.0;
        params.fog_end = 62_000.0;
    }

    params
}

fn sync_map_lighting_from_wt_blk(
    wt: Option<Res<WtProvider>>,
    mgr: Option<Res<WtMapManager>>,
    mut state: ResMut<WtLightingState>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut sun_q: Query<(&mut DirectionalLight, &mut Transform, Option<&mut SunDisk>), With<WtSunLight>>,
    mut atmo_q: Query<&mut Atmosphere>,
    mut fog_q: Query<&mut DistanceFog, With<ChaseCamera>>,
) {
    let Some(mgr) = mgr else {
        return;
    };
    if mgr.active_stem.is_empty() || state.applied_stem == mgr.active_stem {
        return;
    }
    state.applied_stem = mgr.active_stem.clone();

    let blk = wt
        .as_ref()
        .and_then(|p| p.provider.load_level_lighting_blk(&mgr.active_stem).ok().flatten());
    let params = lighting_from_level_blk(&mgr.active_stem, blk.as_ref());

    for (mut light, mut tf, _disk) in &mut sun_q {
        light.color = params.sun_color;
        light.illuminance = params.sun_illuminance;
        *tf = Transform::from_translation(params.sun_dir * 20_000.0).looking_at(Vec3::ZERO, Vec3::Y);
    }
    for mut atmo in &mut atmo_q {
        atmo.ground_albedo = params.ground_albedo;
    }
    ambient.color = params.ambient_color;
    ambient.brightness = params.ambient_brightness;
    for mut fog in &mut fog_q {
        fog.color = params.fog_color;
        fog.falloff = FogFalloff::Linear {
            start: params.fog_start,
            end: params.fog_end,
        };
    }

    info!(
        "Applied WT level lighting for '{}': sun_elev={:.1} deg, ground_albedo={:?}",
        mgr.active_stem,
        params.sun_dir.y.asin().to_degrees(),
        params.ground_albedo
    );
}

/// Cycle Anti-Aliasing & Sharpening mode at runtime with `[F8]`:
/// `TAA + CAS` -> `SMAA + CAS` -> `FXAA + CAS` -> `MSAA 4x`.
fn cycle_aa_mode(
    keys: Res<ButtonInput<KeyCode>>,
    mut commands: Commands,
    mut state: ResMut<WtLightingState>,
    cams: Query<Entity, With<ChaseCamera>>,
) {
    if !keys.just_pressed(KeyCode::F8) {
        return;
    }
    state.aa_mode = state.aa_mode.next();
    for cam in &cams {
        let mut ec = commands.entity(cam);
        ec.remove::<(TemporalAntiAliasing, Smaa, Fxaa, ContrastAdaptiveSharpening)>();
        match state.aa_mode {
            AntiAliasMode::TaaCas => {
                ec.insert((
                    Msaa::Off,
                    ShadowFilteringMethod::Temporal,
                    TemporalAntiAliasing::default(),
                    ContrastAdaptiveSharpening {
                        enabled: true,
                        sharpening_strength: 0.52,
                        denoise: false,
                    },
                ));
            }
            AntiAliasMode::SmaaCas => {
                ec.insert((
                    Msaa::Off,
                    ShadowFilteringMethod::Gaussian,
                    Smaa::default(),
                    ContrastAdaptiveSharpening {
                        enabled: true,
                        sharpening_strength: 0.45,
                        denoise: false,
                    },
                ));
            }
            AntiAliasMode::FxaaCas => {
                ec.insert((
                    Msaa::Off,
                    ShadowFilteringMethod::Gaussian,
                    Fxaa::default(),
                    ContrastAdaptiveSharpening {
                        enabled: true,
                        sharpening_strength: 0.45,
                        denoise: false,
                    },
                ));
            }
            AntiAliasMode::Msaa4 => {
                ec.insert((Msaa::Sample4, ShadowFilteringMethod::Gaussian));
            }
        }
    }
    info!("Switched Anti-Aliasing mode to: {}", state.aa_mode.label());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winter_desert_and_ocean_lighting_profiles_are_distinct() {
        let winter = lighting_from_level_blk("stalingrad_w", None);
        let desert = lighting_from_level_blk("tunisia", None);
        let ocean = lighting_from_level_blk("midway", None);

        assert!(winter.ground_albedo.z > 0.6, "winter snow albedo should be bright");
        assert!(desert.ground_albedo.x > desert.ground_albedo.z, "desert albedo should be warm sandy");
        assert!(ocean.ground_albedo.z > ocean.ground_albedo.x, "pacific ocean albedo should be blue");
        assert!(ocean.sun_dir.y > winter.sun_dir.y, "tropical Midway sun should sit higher than Stalingrad");
    }
}
