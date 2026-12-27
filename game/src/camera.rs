//! Third-person cockpit-centered chase camera, War Thunder style.
//!
//! Uses standard third-person 3D game orbit camera logic:
//! * The orbit pivot tracks the aircraft's cockpit in world space.
//! * Camera orientation is horizon-level world-space `(yaw, pitch)` (yaw around
//!   world `+Y`, pitch clamped cleanly to `±85°`, zero unintended roll).
//! * Normal mouse movement orbits `(yaw, pitch)` directly (1:1, zero lag) and
//!   sets the mouse-aim target direction in world space, keeping the aiming
//!   reticle centred in view (Patent US8770979B2).
//! * Holding **Free look** (`C`) detaches the camera orbit from the flight aim
//!   direction in **world space** (not aircraft-local space), starting from the
//!   current view angle so you can scan your six while manoeuvring with the
//!   keyboard without the camera rolling or snapping. Releasing `C` smoothly
//!   eases the camera back onto the flight aim direction.

use std::f32::consts::PI;

use bevy::anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening;
use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::camera::{Exposure, Hdr};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::light::{AtmosphereEnvironmentMapLight, ShadowFilteringMethod};
use bevy::pbr::AtmosphereSettings;
use bevy::post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter};
use bevy::prelude::*;
use bevy::render::render_resource::TextureUsages;
use bevy::window::{PrimaryWindow, Window};
use openthunder::keybinds::{FREE_LOOK, ZOOM};

use crate::aircraft::{Aircraft, AircraftSpec, PlayerControlled};
use crate::flight::{Bindings, MouseAim};
use crate::menu::GameMenu;

/// Radians of free-look orbit per pixel of mouse movement.
const LOOK_SENSITIVITY: f32 = 0.0024;
/// Exponential return rate (1/s) when gliding back from free-look after releasing `C`.
const FREE_LOOK_RETURN_RATE: f32 = 24.0;
/// Maximum duration (s) to suppress mouse-aim edits while the camera swings back
/// from free-look (cleared sooner once the camera is within `FREE_LOOK_RETURN_UNLOCK_ANGLE`).
const FREE_LOOK_RETURN_LOCK_MAX_SECS: f32 = 0.18;
/// Angular error (rad) below which mouse-aim unlocks during free-look return.
const FREE_LOOK_RETURN_UNLOCK_ANGLE: f32 = 8.0_f32.to_radians();
/// Maximum camera/aim pitch (radians, ~85 degrees) to stay cleanly off the poles.
pub const MAX_PITCH: f32 = 85.0_f32.to_radians();
/// Normal vertical field of view (radians, 45 deg).
pub(crate) const NORMAL_FOV: f32 = std::f32::consts::FRAC_PI_4;
/// Field of view while zoomed in (radians, ~18 deg).
const ZOOM_FOV: f32 = 0.32;

/// System set for the chase camera update, so crosshair/HUD projection can run
/// strictly after the camera transform has been finalised for the current frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CameraSet;

/// Marks the camera that follows the player's aircraft.
#[derive(Component)]
pub struct ChaseCamera;

/// Wrap any angle into `[-PI, PI]`.
pub fn wrap_angle(angle: f32) -> f32 {
    (angle + PI).rem_euclid(2.0 * PI) - PI
}

/// Build a horizon-level orientation from world-space `(yaw, pitch)`.
pub fn orientation_from_angles(yaw: f32, pitch: f32) -> Quat {
    Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch.clamp(-MAX_PITCH, MAX_PITCH))
}

/// Unit world forward direction for world-space `(yaw, pitch)`.
pub fn dir_from_angles(yaw: f32, pitch: f32) -> Vec3 {
    orientation_from_angles(yaw, pitch) * Vec3::NEG_Z
}

/// Extract world-space `(yaw, pitch)` from a unit direction vector.
pub fn angles_from_dir(dir: Vec3) -> (f32, f32) {
    let d = dir.normalize_or_zero();
    if d.length_squared() < 1e-6 {
        return (0.0, 0.0);
    }
    let pitch = d.y.clamp(-1.0, 1.0).asin().clamp(-MAX_PITCH, MAX_PITCH);
    let yaw = (-d.x).atan2(-d.z);
    (yaw, pitch)
}

/// Cockpit pivot position in world space (the third-person camera orbits this point).
pub fn cockpit_pivot(transform: &Transform, spec: &AircraftSpec) -> Vec3 {
    let local_cockpit = Vec3::new(0.0, 0.55, -spec.length * 0.14);
    transform.translation + transform.rotation * local_cockpit
}

pub(crate) fn chase_pose(
    aircraft: &Transform,
    spec: &AircraftSpec,
    rotation: Quat,
    zoom: f32,
    energy: f32,
) -> Transform {
    let distance = 18.0 - 5.0 * zoom + energy;
    let vertical = 2.6 * (1.0 - 0.35 * zoom);
    Transform::from_translation(cockpit_pivot(aircraft, spec) + rotation * Vec3::new(0., vertical, distance))
        .with_rotation(rotation)
}

/// Horizon-level orbit angles (yaw around world `+Y`, pitch around local `+X`).
#[derive(Clone, Copy, Default)]
struct OrbitAngles {
    yaw: f32,
    pitch: f32,
}

/// World-space free-look state (`C` key): decoupled from aircraft roll/pitch/yaw.
#[derive(Resource, Default)]
pub struct FreeLook {
    pub active: bool,
    /// True on the frame `C` was pressed or released so boundary mouse deltas do
    /// not accidentally nudge the flight aim target.
    pub boundary_frame: bool,
    /// True while the chase camera is smoothly returning from free-look to `MouseAim`.
    pub returning: bool,
    /// Remaining safety window (seconds) during which mouse-aim ignores motion while
    /// the camera is still swinging back from a large free-look angle. Cleared early
    /// by `chase_camera` once the camera is within `FREE_LOOK_RETURN_UNLOCK_ANGLE`.
    pub return_lock_timer: f32,
    /// Latched when the player maneuvers with keyboard pitch/yaw while free-look is
    /// turned beyond 90° from the aircraft nose or aim, so `MouseAim` and the returning
    /// camera re-anchor onto the new nose instead of snapping back to the old nose.
    pub recenter_to_nose: bool,
    /// World-space yaw around `+Y` (radians).
    pub yaw: f32,
    /// World-space pitch (radians, clamped to `[-MAX_PITCH, MAX_PITCH]`).
    pub pitch: f32,
}

/// Whether the player has toggled the zoom in, and how far it has eased in.
#[derive(Resource, Default)]
pub struct ZoomState {
    pub active: bool,
    /// Smoothed zoom, `0.0` (normal) .. `1.0` (fully zoomed).
    pub amount: f32,
}

impl ZoomState {
    /// How much to scale mouse sensitivity by so the cursor still moves the same
    /// angular distance on screen while zoomed in.
    pub fn sensitivity_scale(&self) -> f32 {
        let ratio = ZOOM_FOV / NORMAL_FOV;
        1.0 - self.amount * (1.0 - ratio)
    }
}

impl FreeLook {
    /// Horizon-level world-space orbit rotation.
    #[allow(dead_code)]
    pub fn rotation(&self) -> Quat {
        orientation_from_angles(self.yaw, self.pitch)
    }

    /// True while mouse deltas should NOT edit `MouseAim` (active free-look, press/release
    /// boundary frame, or while the camera is still swinging back from a large rear look).
    pub fn suppresses_mouse_aim(&self) -> bool {
        self.active || self.boundary_frame || self.return_lock_timer > 0.0
    }
}

pub struct ChaseCameraPlugin;

impl Plugin for ChaseCameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FreeLook>()
            .init_resource::<ZoomState>()
            .add_systems(Startup, spawn_camera)
            .add_systems(
                Update,
                (
                    // Run before FlightSet so `read_player_input` sees this frame's
                    // FreeLook state and boundary-frame guard immediately.
                    free_look_input.before(crate::flight::FlightSet),
                    chase_camera
                        .in_set(CameraSet)
                        .after(crate::flight::FlightSet),
                ),
            );
    }
}

fn spawn_camera(
    mut commands: Commands,
    #[cfg(feature = "dlss")] dlss_supported: Option<
        Res<bevy::anti_alias::dlss::DlssSuperResolutionSupported>,
    >,
) {
    let mut cam = commands.spawn((
        Camera3d {
            depth_texture_usages: (TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING)
                .into(),
            ..default()
        },
        bevy::camera::CameraMainTextureUsages::default().with(TextureUsages::COPY_DST),
        crate::lithograph::PrintSettings::default(),
        Hdr,
        Exposure { ev100: 13.3 },
        Tonemapping::AcesFitted,
        Bloom {
            intensity: 0.12,
            low_frequency_boost: 0.65,
            low_frequency_boost_curvature: 0.92,
            high_pass_frequency: 1.0,
            prefilter: BloomPrefilter {
                threshold: 1.15,
                threshold_softness: 0.45,
            },
            composite_mode: BloomCompositeMode::EnergyConserving,
            ..Bloom::NATURAL
        },
        AtmosphereSettings {
            aerial_view_lut_max_distance: 4.8e4,
            ..default()
        },
        AtmosphereEnvironmentMapLight {
            intensity: 1.35,
            ..default()
        },
        ShadowFilteringMethod::Temporal,
        Msaa::Off,
        ContrastAdaptiveSharpening {
            enabled: true,
            sharpening_strength: 0.52,
            denoise: false,
        },
        Transform::from_xyz(0.0, 1003.0, 18.0).looking_at(Vec3::new(0.0, 1000.0, -30.0), Vec3::Y),
        ChaseCamera,
        // Gentle far aerial horizon haze complementing Bevy 0.19's physically-based Atmosphere.
        DistanceFog {
            color: Color::srgb(0.58, 0.74, 0.92),
            falloff: FogFalloff::Linear {
                start: 18_000.0,
                end: 62_000.0,
            },
            ..default()
        },
    ));

    #[cfg(feature = "dlss")]
    if dlss_supported.is_some() {
        cam.insert(bevy::anti_alias::dlss::Dlss::<
            bevy::anti_alias::dlss::DlssSuperResolutionFeature,
        >::default());
    } else {
        cam.insert(TemporalAntiAliasing::default());
    }

    #[cfg(not(feature = "dlss"))]
    cam.insert(TemporalAntiAliasing::default());
}

/// Hold the free-look key (`C`) and move the mouse to orbit the camera in world
/// space around the cockpit while the aircraft keeps flying on its aim target.
#[allow(clippy::too_many_arguments)]
pub(crate) fn free_look_input(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    bindings: Res<Bindings>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    menu: Option<Res<GameMenu>>,
    spawn_state: Option<Res<crate::spawn_menu::SpawnState>>,
    run: Option<Res<crate::roguelike::RoguelikeRun>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mouse_aim: Option<Res<MouseAim>>,
    zoom: Option<Res<ZoomState>>,
    mut look: ResMut<FreeLook>,
) {
    let ui_blocked = menu.as_deref().is_some_and(|m| m.open)
        || spawn_state.as_deref().is_some_and(|s| s.choosing)
        || run.as_deref().is_some_and(|r| r.is_ui_open());
    if ui_blocked {
        look.boundary_frame = false;
        look.active = false;
        look.returning = false;
        look.return_lock_timer = 0.0;
        look.recenter_to_nose = false;
        return;
    }
    if let Ok(window) = windows.single() {
        if !window.focused {
            look.boundary_frame = false;
            look.active = false;
            look.returning = false;
            look.return_lock_timer = 0.0;
            look.recenter_to_nose = false;
            return;
        }
    }

    look.return_lock_timer = (look.return_lock_timer - time.delta_secs()).max(0.0);

    let down = bindings.pressed(&keys, &mouse, FREE_LOOK);
    let was_active = look.active;
    look.boundary_frame = down != was_active;
    look.active = down;

    if down {
        look.return_lock_timer = 0.0;
        if !was_active {
            look.recenter_to_nose = false;
            // Seed free-look from the current world aim orientation unless we are
            // already mid-return from a prior free-look (in which case `look` already
            // tracks the live camera angles, avoiding any snap on re-press).
            if !look.returning {
                if let Some(aim) = mouse_aim.as_deref() {
                    if aim.engaged && aim.target != Vec3::ZERO {
                        let (yaw, pitch) = aim.world_angles();
                        look.yaw = yaw;
                        look.pitch = pitch;
                    }
                }
            }
            look.returning = false;
        }
        let delta = mouse_motion.delta;
        if delta != Vec2::ZERO {
            let scale = zoom.as_deref().map_or(1.0, ZoomState::sensitivity_scale);
            let sens = LOOK_SENSITIVITY * scale;
            // Mouse right -> look right (negative yaw around +Y); mouse up -> look up.
            look.yaw = wrap_angle(look.yaw - delta.x * sens);
            look.pitch = (look.pitch - delta.y * sens).clamp(-MAX_PITCH, MAX_PITCH);
        }
    } else if was_active {
        // C just released: begin returning the camera and briefly lock mouse-aim
        // edits until the camera swings back near forward so trailing mouse motion
        // or desk recentering never yanks the aircraft off course.
        look.returning = true;
        look.return_lock_timer = FREE_LOOK_RETURN_LOCK_MAX_SECS;
    }
}

/// Per-camera smoothing & showcase state bundled into one `Local` so
/// `chase_camera` stays well within Bevy's 16-parameter system limit.
#[derive(Default)]
pub(crate) struct ChaseCamLocals {
    orbit: Option<OrbitAngles>,
    return_offset: OrbitAngles,
    was_free_look: bool,
    prev_speed: f32,
    energy: f32,
    hangar_angle: f32,
}

/// Bundled Roguelike camera-mode resources keeping `chase_camera` comfortably
/// under Bevy's 16-parameter system limit.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct SpecialCamModes<'w> {
    run: Option<Res<'w, crate::roguelike::RoguelikeRun>>,
    death_replay: Option<Res<'w, crate::death_replay::DeathReplayState>>,
    cut: Option<Res<'w, crate::roguelike_ui::BattleCut>>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn chase_camera(
    time: Res<Time>,
    real_time: Option<Res<Time<Real>>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    bindings: Res<Bindings>,
    menu: Option<Res<GameMenu>>,
    spawn_state: Option<Res<crate::spawn_menu::SpawnState>>,
    modes: SpecialCamModes,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut look: ResMut<FreeLook>,
    mouse_aim: Res<MouseAim>,
    mut zoom_state: ResMut<ZoomState>,
    target: Query<(&Transform, &Aircraft), (With<PlayerControlled>, Without<ChaseCamera>)>,
    mut camera: Query<(&mut Transform, &mut Projection), With<ChaseCamera>>,
    mut locals: Local<ChaseCamLocals>,
) {
    let locals = &mut *locals;
    let Ok((mut camera_transform, mut projection)) = camera.single_mut() else {
        return;
    };

    // Dolly the actual camera back along the last sight line. Keep its lens
    // and orientation until the debrief is fully covered.
    if let Some(step) = modes.cut.as_deref().and_then(|cut| cut.pullback) {
        let back = camera_transform.back();
        camera_transform.translation += back * step;
        return;
    }

    // 1. Cinematic Death Replay Camera (Stage 1: 2s Killer Cam -> Stage 2: Looping God's-Eye Slow-Mo!)
    if modes.run.as_deref().is_some_and(|r| r.is_death_replay()) {
        if let Some(replay) = modes.death_replay.as_deref() {
            if let Projection::Perspective(perspective) = &mut *projection {
                perspective.fov = replay.active_cam_fov;
            }
            camera_transform.translation = replay.active_cam_pos;
            camera_transform.look_at(replay.active_cam_look, Vec3::Y);
            locals.orbit = None;
            look.returning = false;
            look.return_lock_timer = 0.0;
            look.recenter_to_nose = false;
            return;
        }
    }

    // The briefing chart handles Q/E independently of the flight camera.
    if modes.run.as_deref().is_some_and(|r| r.is_briefing_camera()) {
        locals.orbit = None;
        look.returning = false;
        look.return_lock_timer = 0.0;
        look.recenter_to_nose = false;
        return;
    }

    let Ok((aircraft, aircraft_state)) = target.single() else {
        return;
    };

    if modes.run.as_deref().is_some_and(|r| r.phase == crate::roguelike::RunPhase::BossIntro) {
        // The intro owns the view. Don't inherit zoom, orbit or acceleration from the last fight.
        *locals = ChaseCamLocals { prev_speed: aircraft_state.velocity.length(), ..default() };
        *zoom_state = ZoomState::default();
        return;
    }

    // 3. Cinematic War Thunder Hangar showcase orbit while browsing Hangar / Europe Map / Shop!
    if modes.run.as_deref().is_some_and(|r| r.is_hangar_camera()) {
        let rdt = real_time.as_deref().map_or(0.016, |t| t.delta_secs());
        locals.hangar_angle =
            (locals.hangar_angle + 0.18 * rdt).rem_euclid(std::f32::consts::TAU);
        if let Projection::Perspective(perspective) = &mut *projection {
            perspective.fov = 38.0_f32.to_radians();
        }
        let pivot = cockpit_pivot(aircraft, &aircraft_state.spec);
        let radius = (aircraft_state.spec.wing_span * 1.95).clamp(19., 27.);
        let ang = locals.hangar_angle;
        let offset = Vec3::new(
            ang.sin() * radius,
            3.2 + (ang * 0.7).sin() * 0.8,
            ang.cos() * radius,
        );
        camera_transform.translation = pivot + offset;
        camera_transform.look_at(pivot + Vec3::new(0.0, 0.2, 0.0), Vec3::Y);
        locals.orbit = None;
        look.returning = false;
        look.return_lock_timer = 0.0;
        look.recenter_to_nose = false;
        return;
    }

    let dt = time.delta_secs();
    let ui_blocked = menu.as_deref().is_some_and(|m| m.open)
        || spawn_state.as_deref().is_some_and(|s| s.choosing)
        || modes.run.as_deref().is_some_and(|r| r.is_ui_open());
    let input_allowed = !ui_blocked && windows.single().map_or(true, |w| w.focused);

    // --- Zoom: tap RMB to toggle narrow FOV, WT style ---
    if input_allowed && bindings.just_pressed(&keys, &mouse, ZOOM) {
        zoom_state.active = !zoom_state.active;
    }
    let target_zoom = if zoom_state.active { 1.0 } else { 0.0 };
    zoom_state.amount +=
        (target_zoom - zoom_state.amount) * (1.0 - (-12.0 * dt).exp()).clamp(0.0, 1.0);
    if let Projection::Perspective(perspective) = &mut *projection {
        perspective.fov = NORMAL_FOV + (ZOOM_FOV - NORMAL_FOV) * zoom_state.amount;
    }

    // --- Standard 3rd-person world-space orbit angles ---
    // Normal mode: 1:1 direct lock to MouseAim's world-space (yaw, pitch), just
    // like any standard third-person 3D game — zero swimming, zero lag, zero
    // edge-clamping fights, and always horizon-level.
    // Free-look (C): 1:1 direct lock to world-space FreeLook (yaw, pitch).
    // On releasing C: smoothly glide back to the aim orientation, then re-lock 1:1.
    let nose = aircraft.rotation * Vec3::NEG_Z;
    let (aim_yaw, aim_pitch) = if mouse_aim.engaged && mouse_aim.target != Vec3::ZERO {
        mouse_aim.world_angles()
    } else if let Some(current) = locals.orbit {
        (current.yaw, current.pitch)
    } else {
        angles_from_dir(nose)
    };

    let view = locals.orbit.get_or_insert(OrbitAngles {
        yaw: aim_yaw,
        pitch: aim_pitch,
    });

    if look.active {
        look.returning = false;
        look.return_lock_timer = 0.0;
        locals.return_offset = OrbitAngles::default();
        view.yaw = look.yaw;
        view.pitch = look.pitch;
    } else {
        if locals.was_free_look {
            locals.return_offset = OrbitAngles {
                yaw: wrap_angle(view.yaw - aim_yaw),
                pitch: view.pitch - aim_pitch,
            };
            look.returning = true;
            if look.return_lock_timer <= 0.0 {
                look.return_lock_timer = FREE_LOOK_RETURN_LOCK_MAX_SECS;
            }
        }
        if look.returning {
            let decay = (-FREE_LOOK_RETURN_RATE * dt).exp().clamp(0.0, 1.0);
            locals.return_offset.yaw *= decay;
            locals.return_offset.pitch *= decay;
            if locals.return_offset.yaw.abs() < 0.005 && locals.return_offset.pitch.abs() < 0.005 {
                locals.return_offset = OrbitAngles::default();
                view.yaw = aim_yaw;
                view.pitch = aim_pitch;
                look.returning = false;
                look.return_lock_timer = 0.0;
                look.recenter_to_nose = false;
            } else {
                view.yaw = wrap_angle(aim_yaw + locals.return_offset.yaw);
                view.pitch = (aim_pitch + locals.return_offset.pitch).clamp(-MAX_PITCH, MAX_PITCH);
                if locals.return_offset.yaw.abs() < FREE_LOOK_RETURN_UNLOCK_ANGLE
                    && locals.return_offset.pitch.abs() < FREE_LOOK_RETURN_UNLOCK_ANGLE
                {
                    look.return_lock_timer = 0.0;
                }
            }
            // Keep FreeLook synced with the returning camera so re-pressing C
            // mid-return picks up smoothly without snapping.
            look.yaw = view.yaw;
            look.pitch = view.pitch;
        } else {
            view.yaw = aim_yaw;
            view.pitch = aim_pitch;
        }
    }
    locals.was_free_look = look.active;

    let look_rotation = orientation_from_angles(view.yaw, view.pitch);

    // --- Subtle acceleration pull-back for energy feedback (WT style) ---
    let speed = aircraft_state.velocity.length();
    let accel = if dt > 1e-4 {
        (speed - locals.prev_speed) / dt
    } else {
        0.0
    };
    locals.prev_speed = speed;
    let target_energy = (accel.abs() * 0.5).clamp(0.0, 5.0);
    locals.energy += (target_energy - locals.energy) * (1.0 - (-4.0 * dt).exp()).clamp(0.0, 1.0);

    // --- Orbit position around the cockpit pivot ---
    // Offsetting along camera-local `cam_up` (rather than world `+Y`) keeps the
    // aircraft consistently framed slightly below the reticle at every pitch
    // angle, including looking steeply up or down.
    *camera_transform = chase_pose(aircraft, &aircraft_state.spec, look_rotation, zoom_state.amount, locals.energy);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_aircraft() -> Aircraft {
        Aircraft::new(crate::aircraft::AircraftSpec::from_config(
            &openthunder::plane_config::default_planes()[0],
        ))
    }

    #[test]
    fn look_rotation_is_identity_at_rest() {
        let look = FreeLook::default();
        let rotated = look.rotation() * Vec3::NEG_Z;
        assert!((rotated - Vec3::NEG_Z).length() < 1e-6);
    }

    #[test]
    fn positive_yaw_looks_right() {
        let look = FreeLook {
            yaw: -0.5,
            ..default()
        };
        let forward = look.rotation() * Vec3::NEG_Z;
        assert!(forward.x > 0.0, "expected to look right, got {forward:?}");
    }

    #[test]
    fn positive_pitch_looks_up() {
        let look = FreeLook {
            pitch: 0.5,
            ..default()
        };
        let forward = look.rotation() * Vec3::NEG_Z;
        assert!(forward.y > 0.0, "expected to look up, got {forward:?}");
    }

    #[test]
    fn free_look_orbits_in_world_space_independent_of_aircraft_roll_and_returns() {
        use openthunder::keybinds::Keybinds;

        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseMotion>()
            .init_resource::<FreeLook>()
            .init_resource::<ZoomState>()
            .init_resource::<MouseAim>()
            .insert_resource(Bindings::from_config(&Keybinds::default()))
            .add_systems(Update, (free_look_input, chase_camera).chain());

        // Start with the aircraft rolled 90 deg right and aiming north (-Z).
        let plane = app
            .world_mut()
            .spawn((
                Transform::from_translation(Vec3::new(0.0, 1000.0, 0.0))
                    .with_rotation(Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2)),
                test_aircraft(),
                PlayerControlled,
            ))
            .id();
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                Projection::Perspective(PerspectiveProjection::default()),
                ChaseCamera,
            ))
            .id();
        {
            let mut aim = app.world_mut().resource_mut::<MouseAim>();
            aim.engage_along(Vec3::NEG_Z);
        }

        // Hold C and move the mouse right: camera orbits right in WORLD space
        // and stays level with the horizon even though the plane is banked 90 deg.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyC);
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::new(200.0, 0.0);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.02));
        app.update();

        let rot_during = app.world().get::<Transform>(camera).unwrap().rotation;
        let fwd_during = rot_during * Vec3::NEG_Z;
        let up_during = rot_during * Vec3::Y;
        assert!(fwd_during.x > 0.2, "free-look should look right, got {fwd_during:?}");
        assert!(
            up_during.dot(Vec3::Y) > 0.95,
            "free-look camera must stay horizon-level, got up {up_during:?}"
        );

        // Rolling the aircraft upside-down while holding C must NOT move the camera.
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::ZERO;
        app.world_mut()
            .get_mut::<Transform>(plane)
            .unwrap()
            .rotation = Quat::from_rotation_z(PI);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.02));
        app.update();
        let rot_after_roll = app.world().get::<Transform>(camera).unwrap().rotation;
        assert!(
            rot_during.angle_between(rot_after_roll) < 1e-4,
            "aircraft roll during C free-look must not rotate the camera"
        );

        // Release C: camera eases back onto the aim direction (-Z).
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyC);
        for _ in 0..40 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(0.02));
            app.update();
        }
        let fwd_returned = app.world().get::<Transform>(camera).unwrap().rotation * Vec3::NEG_Z;
        assert!(
            fwd_returned.angle_between(Vec3::NEG_Z) < 0.02,
            "releasing C should return camera to aim, got {fwd_returned:?}"
        );
    }

    fn clear_just_pressed(
        mut keys: ResMut<ButtonInput<KeyCode>>,
        mut mouse: ResMut<ButtonInput<MouseButton>>,
    ) {
        keys.clear();
        mouse.clear();
    }

    #[test]
    fn tapping_zoom_toggles_the_field_of_view() {
        use openthunder::keybinds::Keybinds;

        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<FreeLook>()
            .init_resource::<ZoomState>()
            .init_resource::<MouseAim>()
            .insert_resource(Bindings::from_config(&Keybinds::default()))
            .add_systems(Update, (chase_camera, clear_just_pressed).chain());

        app.world_mut().spawn((
            Transform::from_translation(Vec3::new(0.0, 1000.0, 0.0)),
            test_aircraft(),
            PlayerControlled,
        ));
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                Projection::Perspective(PerspectiveProjection {
                    fov: NORMAL_FOV,
                    ..default()
                }),
                ChaseCamera,
            ))
            .id();

        let fov_of = |app: &App| match app.world().get::<Projection>(camera).unwrap() {
            Projection::Perspective(perspective) => perspective.fov,
            _ => unreachable!("the chase camera is a perspective camera"),
        };
        let run = |app: &mut App, frames: usize| {
            for _ in 0..frames {
                app.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(std::time::Duration::from_secs_f32(0.05));
                app.update();
            }
        };

        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);
        run(&mut app, 80);
        assert!(
            fov_of(&app) < NORMAL_FOV * 0.7,
            "a tap should zoom in, got {}",
            fov_of(&app)
        );
        assert!(app.world().resource::<ZoomState>().active);

        {
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.release(MouseButton::Right);
            mouse.clear();
            mouse.press(MouseButton::Right);
        }
        run(&mut app, 120);
        assert!(
            (fov_of(&app) - NORMAL_FOV).abs() < 0.05,
            "a second tap should zoom out, got {}",
            fov_of(&app)
        );
        assert!(!app.world().resource::<ZoomState>().active);
    }

    #[test]
    fn the_camera_follows_the_aim_direction() {
        use openthunder::keybinds::Keybinds;

        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<FreeLook>()
            .init_resource::<ZoomState>()
            .init_resource::<MouseAim>()
            .insert_resource(Bindings::from_config(&Keybinds::default()))
            .add_systems(Update, chase_camera);

        app.world_mut().spawn((
            Transform::from_translation(Vec3::new(0.0, 1000.0, 0.0)),
            test_aircraft(),
            PlayerControlled,
        ));
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                Projection::Perspective(PerspectiveProjection::default()),
                ChaseCamera,
            ))
            .id();

        {
            let mut aim = app.world_mut().resource_mut::<MouseAim>();
            aim.engaged = true;
            aim.target = Quat::from_rotation_y(-0.85) * Vec3::NEG_Z;
        }

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.02));
        app.update();

        let rotation = app.world().get::<Transform>(camera).unwrap().rotation;
        let forward = rotation * Vec3::NEG_Z;
        assert!(
            forward.x > 0.7,
            "the camera should align immediately with the aim, got {forward:?}"
        );
    }

    #[test]
    fn the_camera_stays_level_with_the_horizon() {
        use openthunder::keybinds::Keybinds;

        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<FreeLook>()
            .init_resource::<ZoomState>()
            .init_resource::<MouseAim>()
            .insert_resource(Bindings::from_config(&Keybinds::default()))
            .add_systems(Update, chase_camera);

        app.world_mut().spawn((
            Transform::from_translation(Vec3::new(0.0, 1000.0, 0.0))
                .with_rotation(Quat::from_rotation_z(1.2)),
            test_aircraft(),
            PlayerControlled,
        ));
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                Projection::Perspective(PerspectiveProjection::default()),
                ChaseCamera,
            ))
            .id();
        {
            let mut aim = app.world_mut().resource_mut::<MouseAim>();
            aim.engaged = true;
            aim.target = Vec3::NEG_Z;
        }

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.02));
        app.update();

        let rotation = app.world().get::<Transform>(camera).unwrap().rotation;
        let up = rotation * Vec3::Y;
        assert!(
            up.dot(Vec3::Y) > 0.99,
            "the camera should stay level with the horizon, got up {up:?}"
        );
    }

    #[test]
    fn camera_orientation_is_continuous_across_the_old_steep_pitch_switch() {
        use openthunder::keybinds::Keybinds;

        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<FreeLook>()
            .init_resource::<ZoomState>()
            .init_resource::<MouseAim>()
            .insert_resource(Bindings::from_config(&Keybinds::default()))
            .add_systems(Update, chase_camera);
        app.world_mut().spawn((
            Transform::from_translation(Vec3::new(0.0, 1000.0, 0.0)),
            test_aircraft(),
            PlayerControlled,
        ));
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                Projection::Perspective(PerspectiveProjection::default()),
                ChaseCamera,
            ))
            .id();

        let above = Vec3::new(0.0, -0.94, -0.341).normalize();
        let below = Vec3::new(0.0, -0.96, -0.28).normalize();
        {
            let mut aim = app.world_mut().resource_mut::<MouseAim>();
            aim.engaged = true;
            aim.target = above;
        }
        app.update();
        let q_above = app.world().get::<Transform>(camera).unwrap().rotation;

        app.world_mut().resource_mut::<MouseAim>().target = below;
        app.update();
        let q_below = app.world().get::<Transform>(camera).unwrap().rotation;

        let rotation_jump = q_above.angle_between(q_below).to_degrees();
        let direction_change = above.angle_between(below).to_degrees();
        assert!(
            rotation_jump < direction_change + 1.0,
            "camera rolled abruptly across the steep pitch region: {rotation_jump:.1} deg jump for a {direction_change:.1} deg change"
        );
    }

    #[test]
    fn camera_sweeping_across_top_or_bottom_near_vertical_is_monotonic() {
        use openthunder::keybinds::Keybinds;

        for pitch_deg in [-79.0_f32, 79.0] {
            let mut app = App::new();
            app.insert_resource(Time::<()>::default())
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<ButtonInput<MouseButton>>()
                .init_resource::<FreeLook>()
                .init_resource::<ZoomState>()
                .init_resource::<MouseAim>()
                .insert_resource(Bindings::from_config(&Keybinds::default()))
                .add_systems(Update, chase_camera);
            app.world_mut().spawn((
                Transform::from_translation(Vec3::new(0.0, 1000.0, 0.0)),
                test_aircraft(),
                PlayerControlled,
            ));
            let camera = app
                .world_mut()
                .spawn((
                    Transform::default(),
                    Projection::Perspective(PerspectiveProjection::default()),
                    ChaseCamera,
                ))
                .id();
            let dir_at = |az: f32| {
                Quat::from_rotation_y(az) * Quat::from_rotation_x(pitch_deg.to_radians()) * Vec3::NEG_Z
            };
            let yaw_of = |app: &App| {
                let f = app.world().get::<Transform>(camera).unwrap().rotation * Vec3::NEG_Z;
                (-f.x).atan2(-f.z)
            };

            {
                let mut aim = app.world_mut().resource_mut::<MouseAim>();
                aim.engaged = true;
                aim.target = dir_at(0.0);
            }
            app.update();

            let mut prev_yaw = yaw_of(&app);
            let mut total = 0.0_f32;
            let mut biggest_backward = 0.0_f32;
            for step in 1..=20 {
                let az = 0.7 * (step as f32 / 20.0);
                app.world_mut().resource_mut::<MouseAim>().target = dir_at(az);
                app.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(std::time::Duration::from_secs_f32(0.02));
                app.update();
                let yaw = yaw_of(&app);
                let delta = wrap_angle(yaw - prev_yaw);
                total += delta;
                biggest_backward = biggest_backward.max(-delta);
                prev_yaw = yaw;
            }
            assert!(
                total > 0.65 && total < 0.75,
                "pitch {pitch_deg}: camera yaw should match sweep, got {total:.3} rad"
            );
            assert!(
                biggest_backward < 0.001,
                "pitch {pitch_deg}: camera reversed direction (backward {biggest_backward:.4} rad)"
            );
        }
    }

    #[test]
    fn the_camera_centres_the_desired_direction() {
        use openthunder::keybinds::Keybinds;

        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<FreeLook>()
            .init_resource::<ZoomState>()
            .init_resource::<MouseAim>()
            .insert_resource(Bindings::from_config(&Keybinds::default()))
            .add_systems(Update, chase_camera);

        app.world_mut().spawn((
            Transform::from_translation(Vec3::new(0.0, 1000.0, 0.0)),
            test_aircraft(),
            PlayerControlled,
        ));
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                Projection::Perspective(PerspectiveProjection::default()),
                ChaseCamera,
            ))
            .id();

        let target = Quat::from_rotation_y(-0.3) * Vec3::NEG_Z;
        {
            let mut aim = app.world_mut().resource_mut::<MouseAim>();
            aim.engaged = true;
            aim.target = target;
        }
        app.update();

        let rotation = app.world().get::<Transform>(camera).unwrap().rotation;
        let forward = rotation * Vec3::NEG_Z;
        assert!(
            forward.angle_between(target) < 1e-4,
            "the camera should look along the desired direction, got {forward:?}"
        );
    }

    #[test]
    fn cockpit_orbit_keeps_consistent_framing_when_looking_steeply_up_or_down() {
        use openthunder::keybinds::Keybinds;

        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<FreeLook>()
            .init_resource::<ZoomState>()
            .init_resource::<MouseAim>()
            .insert_resource(Bindings::from_config(&Keybinds::default()))
            .add_systems(Update, chase_camera);

        let aircraft = test_aircraft();
        let plane_tf = Transform::from_translation(Vec3::new(0.0, 1000.0, 0.0));
        let pivot = cockpit_pivot(&plane_tf, &aircraft.spec);
        app.world_mut()
            .spawn((plane_tf, aircraft, PlayerControlled));
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                Projection::Perspective(PerspectiveProjection::default()),
                ChaseCamera,
            ))
            .id();

        for pitch_deg in [-80.0_f32, 0.0, 80.0] {
            {
                let mut aim = app.world_mut().resource_mut::<MouseAim>();
                aim.engaged = true;
                aim.target = dir_from_angles(0.0, pitch_deg.to_radians());
            }
            app.update();
            let cam_tf = *app.world().get::<Transform>(camera).unwrap();
            let to_pivot = pivot - cam_tf.translation;
            let cam_fwd = cam_tf.rotation * Vec3::NEG_Z;
            let cam_up = cam_tf.rotation * Vec3::Y;
            let depth = to_pivot.dot(cam_fwd);
            let vertical = to_pivot.dot(cam_up);
            assert!(
                (depth - 18.0).abs() < 0.2,
                "pitch {pitch_deg}: orbit depth should stay constant ~18m, got {depth:.2}"
            );
            assert!(
                (vertical + 2.6).abs() < 0.2,
                "pitch {pitch_deg}: cockpit should stay framed ~2.6m below screen centre, got {vertical:.2}"
            );
        }
    }

    #[test]
    fn the_camera_pulls_back_under_acceleration() {
        use openthunder::keybinds::Keybinds;

        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<FreeLook>()
            .init_resource::<ZoomState>()
            .init_resource::<MouseAim>()
            .insert_resource(Bindings::from_config(&Keybinds::default()))
            .add_systems(Update, chase_camera);

        let mut aircraft = test_aircraft();
        aircraft.velocity = Vec3::NEG_Z * 100.0;
        let plane = app
            .world_mut()
            .spawn((
                Transform::from_translation(Vec3::new(0.0, 1000.0, 0.0)),
                aircraft,
                PlayerControlled,
            ))
            .id();
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                Projection::Perspective(PerspectiveProjection::default()),
                ChaseCamera,
            ))
            .id();

        for _ in 0..60 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(0.05));
            app.world_mut().get_mut::<Aircraft>(plane).unwrap().velocity += Vec3::NEG_Z;
            app.update();
        }

        let plane_pos = app.world().get::<Transform>(plane).unwrap().translation;
        let camera_pos = app.world().get::<Transform>(camera).unwrap().translation;
        let distance = (camera_pos - plane_pos).length();
        assert!(
            distance > 19.0,
            "the camera should pull back under acceleration, got {distance:.1} m"
        );
    }

    #[test]
    fn repressing_free_look_mid_return_continues_smoothly_without_snapping() {
        use openthunder::keybinds::Keybinds;

        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseMotion>()
            .init_resource::<FreeLook>()
            .init_resource::<ZoomState>()
            .init_resource::<MouseAim>()
            .insert_resource(Bindings::from_config(&Keybinds::default()))
            .add_systems(Update, (free_look_input, chase_camera).chain());

        app.world_mut().spawn((
            Transform::from_translation(Vec3::new(0.0, 1000.0, 0.0)),
            test_aircraft(),
            PlayerControlled,
        ));
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                Projection::Perspective(PerspectiveProjection::default()),
                ChaseCamera,
            ))
            .id();
        app.world_mut()
            .resource_mut::<MouseAim>()
            .engage_along(Vec3::NEG_Z);

        // Hold C and pan ~180 deg backwards.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyC);
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::new(PI / LOOK_SENSITIVITY, 0.0);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.02));
        app.update();

        // Release C for 2 frames so the camera is mid-return.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyC);
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::ZERO;
        for _ in 0..2 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(0.02));
            app.update();
        }
        assert!(app.world().resource::<FreeLook>().returning);
        let rot_mid = app.world().get::<Transform>(camera).unwrap().rotation;

        // Re-press C mid-return: camera must stay right where it was instead of snapping to aim.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyC);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.02));
        app.update();
        let rot_repressed = app.world().get::<Transform>(camera).unwrap().rotation;
        assert!(
            rot_mid.angle_between(rot_repressed).to_degrees() < 0.5,
            "re-pressing C mid-return snapped camera by {:.1} deg",
            rot_mid.angle_between(rot_repressed).to_degrees()
        );
    }
}
