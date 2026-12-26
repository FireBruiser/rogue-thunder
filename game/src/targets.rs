//! Shootable test targets for free flight, War Thunder test-flight style.
//!
//! In free flight (single-player or a `free_flight` server) a column of ground
//! targets and a few circling **target planes** are placed near the runway.
//! None of them fight back. Each has a hit box, takes damage, blows up when
//! destroyed (planes tumble down first) and respawns after a short delay. All of
//! them get an Air RB-style marker once spotted, and the HUD keeps a tally.
//!
//! In team modes the targets are cleared away.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use openthunder::plane_config::default_planes;

use crate::aircraft::{AircraftSpec, PlayerControlled, spawn_aircraft_model};
use crate::camera::ChaseCamera;
use crate::damage::{AircraftPart, DamageModel};
use crate::match_client::MatchClient;
use crate::spotting::Spotting;
use crate::spotting::contacts::{AirframeSize, Contact, PlainMarkers, spawn_marker};
use crate::world::{Ground, WorldKind};

/// Seconds before a destroyed target comes back.
const RESPAWN_SECS: f32 = 20.0;
/// How fast a dying target plane tumbles.
const FALL_SPIN: f32 = 2.0;

/// Half-extents of a target's hit box, in its local frame.
#[derive(Component)]
pub struct HitBox(pub Vec3);

/// What kind of target this is (for the marker label).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    Tank,
    Fuel,
    Plane,
}

impl TargetKind {
    fn label(self) -> &'static str {
        match self {
            TargetKind::Tank => "Tank",
            TargetKind::Fuel => "Fuel tank",
            TargetKind::Plane => "Target plane",
        }
    }
}

/// A shootable target.
#[derive(Component)]
pub struct TestTarget {
    pub kind: TargetKind,
    pub alive: bool,
    pub respawn_in: f32,
}

/// Circular flight path of a target plane.
#[derive(Component)]
struct Orbit {
    /// Centre of the circle; `y` is the altitude.
    center: Vec3,
    radius: f32,
    speed: f32,
    angle: f32,
    /// `+1` / `-1` for clockwise / anticlockwise.
    direction: f32,
}

impl Orbit {
    /// Advance by `dt` and return the new `(position, heading)`.
    fn step(&mut self, dt: f32) -> (Vec3, Vec3) {
        self.angle += self.direction * self.speed / self.radius * dt;
        let position = Vec3::new(
            self.center.x + self.angle.cos() * self.radius,
            self.center.y,
            self.center.z + self.angle.sin() * self.radius,
        );
        let heading = Vec3::new(-self.angle.sin(), 0.0, self.angle.cos()) * self.direction;
        (position, heading)
    }
}

/// A destroyed target plane on its way down.
#[derive(Component)]
struct Falling {
    velocity: Vec3,
}

/// Score for the HUD.
#[derive(Resource, Default)]
pub struct TargetScore {
    pub destroyed: u32,
    pub total: u32,
}

/// What the targets were built for, so they are only rebuilt when it changes.
#[derive(Resource, Default)]
struct TargetsBuilt {
    for_world: Option<WorldKind>,
}

/// Test-target entity -> marker entity.
#[derive(Resource, Default)]
struct TargetMarkers(HashMap<Entity, Entity>);

pub struct TargetsPlugin;

impl Plugin for TargetsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TargetScore>()
            .init_resource::<TargetsBuilt>()
            .init_resource::<TargetMarkers>()
            .add_systems(
                Update,
                (
                    sync_targets,
                    update_target_planes,
                    update_falling,
                    update_targets,
                    sync_target_markers,
                    update_target_markers,
                )
                    .chain(),
            );
    }
}

/// Build the targets for free flight, or clear them for team / instant-combat modes.
fn sync_targets(
    mut commands: Commands,
    ground: Res<Ground>,
    match_state: Res<MatchClient>,
    instant_combat: Option<Res<crate::p0_probe::P0State>>,
    mut built: ResMut<TargetsBuilt>,
    mut score: ResMut<TargetScore>,
    existing: Query<Entity, With<TestTarget>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Targets only belong to free flight (not team modes or instant air-combat).
    let wanted = if match_state.is_team_mode() || instant_combat.is_some() {
        None
    } else {
        Some(ground.kind)
    };
    if built.for_world == wanted {
        return;
    }

    for entity in &existing {
        commands.entity(entity).despawn();
    }
    score.destroyed = 0;
    built.for_world = wanted;
    score.total = match wanted {
        Some(_) => {
            let ground_level = ground.ground_level();
            let mut total =
                spawn_ground_targets(&mut commands, &mut meshes, &mut materials, ground_level);
            total += spawn_plane_targets(&mut commands, &mut meshes, &mut materials, ground_level);
            total
        }
        None => 0,
    };
}

/// Place a sculpted armored column of WWII medium tanks and cylindrical industrial fuel silos.
fn spawn_ground_targets(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    ground: f32,
) -> u32 {
    let tank_hull = meshes.add(Cuboid::new(3.1, 1.05, 5.6));
    let tank_glacis = meshes.add(Cuboid::new(2.95, 0.72, 1.35));
    let tank_track = meshes.add(Cuboid::new(0.58, 0.88, 5.9));
    let tank_turret = meshes.add(Cylinder::new(1.18, 0.86));
    let tank_cupola = meshes.add(Cylinder::new(0.38, 0.28));
    let tank_barrel = meshes.add(Cylinder::new(0.10, 3.6));
    let tank_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.28, 0.32, 0.22),
        perceptual_roughness: 0.72,
        metallic: 0.35,
        ..default()
    });
    let track_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.14, 0.15),
        perceptual_roughness: 0.88,
        metallic: 0.45,
        ..default()
    });
    let fuel_silo = meshes.add(Cylinder::new(4.4, 6.2));
    let fuel_dome = meshes.add(Sphere::new(4.4).mesh().uv(24, 12));
    let fuel_band = meshes.add(Cylinder::new(4.52, 0.35));
    let fuel_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.54, 0.52, 0.44),
        perceptual_roughness: 0.58,
        metallic: 0.42,
        ..default()
    });
    let band_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.76, 0.24, 0.18),
        perceptual_roughness: 0.65,
        metallic: 0.25,
        ..default()
    });

    let mut count = 0;

    // A column of sculpted WWII medium tanks marching away from the runway.
    for i in 0..6 {
        let position = Vec3::new(
            -110.0 + i as f32 * 44.0,
            ground + 1.0,
            -700.0 - i as f32 * 55.0,
        );
        let entity = spawn_ground_target(
            commands,
            position,
            Vec3::new(3.0, 1.4, 3.2),
            14.0,
            TargetKind::Tank,
        );
        commands.entity(entity).with_children(|parent| {
            parent.spawn((
                Mesh3d(tank_hull.clone()),
                MeshMaterial3d(tank_material.clone()),
                Transform::from_xyz(0.0, 0.25, 0.0),
            ));
            parent.spawn((
                Mesh3d(tank_glacis.clone()),
                MeshMaterial3d(tank_material.clone()),
                Transform::from_xyz(0.0, 0.18, -2.55).with_rotation(Quat::from_rotation_x(0.55)),
            ));
            for side in [-1.52_f32, 1.52] {
                parent.spawn((
                    Mesh3d(tank_track.clone()),
                    MeshMaterial3d(track_material.clone()),
                    Transform::from_xyz(side, -0.32, 0.0),
                ));
            }
            parent.spawn((
                Mesh3d(tank_turret.clone()),
                MeshMaterial3d(tank_material.clone()),
                Transform::from_xyz(0.0, 1.15, -0.15),
            ));
            parent.spawn((
                Mesh3d(tank_cupola.clone()),
                MeshMaterial3d(tank_material.clone()),
                Transform::from_xyz(-0.35, 1.68, 0.25),
            ));
            parent.spawn((
                Mesh3d(tank_barrel.clone()),
                MeshMaterial3d(track_material.clone()),
                Transform::from_xyz(0.0, 1.18, -2.75)
                    .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            ));
        });
        count += 1;
    }

    // Cylindrical industrial airfield fuel depots with dome roofs & warning stripes.
    for i in 0..3 {
        let position = Vec3::new(
            170.0 + i as f32 * 42.0,
            ground + 3.2,
            -520.0 - i as f32 * 70.0,
        );
        let entity = spawn_ground_target(
            commands,
            position,
            Vec3::new(4.6, 4.2, 4.6),
            34.0,
            TargetKind::Fuel,
        );
        commands.entity(entity).with_children(|parent| {
            parent.spawn((
                Mesh3d(fuel_silo.clone()),
                MeshMaterial3d(fuel_material.clone()),
            ));
            parent.spawn((
                Mesh3d(fuel_dome.clone()),
                MeshMaterial3d(fuel_material.clone()),
                Transform::from_xyz(0.0, 3.05, 0.0).with_scale(Vec3::new(1.0, 0.28, 1.0)),
            ));
            parent.spawn((
                Mesh3d(fuel_band.clone()),
                MeshMaterial3d(band_material.clone()),
                Transform::from_xyz(0.0, 1.65, 0.0),
            ));
        });
        count += 1;
    }

    count
}

/// Spawn one ground target root.
fn spawn_ground_target(
    commands: &mut Commands,
    position: Vec3,
    half: Vec3,
    health: f32,
    kind: TargetKind,
) -> Entity {
    commands
        .spawn((
            Transform::from_translation(position),
            Visibility::default(),
            DamageModel::new(health),
            TestTarget {
                kind,
                alive: true,
                respawn_in: 0.0,
            },
            HitBox(half),
        ))
        .id()
}

/// A few target planes circling on fixed orbits. They do not fight back.
fn spawn_plane_targets(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    ground: f32,
) -> u32 {
    let mut spec = AircraftSpec::from_config(&default_planes()[1]);
    // A distinct "drone" colour so they read as targets.
    spec.body_color = Color::srgb(0.52, 0.46, 0.20);

    let orbits = [
        (Vec3::new(0.0, ground + 450.0, -900.0), 700.0, 110.0, 1.0),
        (
            Vec3::new(700.0, ground + 650.0, -1500.0),
            500.0,
            100.0,
            -1.0,
        ),
        (Vec3::new(-700.0, ground + 350.0, -300.0), 600.0, 120.0, 1.0),
    ];

    let mut count = 0;
    for (index, (center, radius, speed, direction)) in orbits.into_iter().enumerate() {
        let angle = index as f32 * 1.7;
        let position = Vec3::new(
            center.x + angle.cos() * radius,
            center.y,
            center.z + angle.sin() * radius,
        );
        let entity = commands
            .spawn((
                Transform::from_translation(position),
                Visibility::default(),
                DamageModel::new(10.0),
                TestTarget {
                    kind: TargetKind::Plane,
                    alive: true,
                    respawn_in: 0.0,
                },
                Orbit {
                    center,
                    radius,
                    speed,
                    angle,
                    direction,
                },
            ))
            .id();
        spawn_aircraft_model(commands, meshes, materials, &spec, entity);
        count += 1;
    }
    count
}

/// Fly the target planes around their orbits.
fn update_target_planes(
    time: Res<Time>,
    mut planes: Query<(&mut Transform, &mut Orbit, &TestTarget)>,
) {
    let dt = time.delta_secs();
    for (mut transform, mut orbit, target) in &mut planes {
        if !target.alive {
            continue;
        }
        let (position, heading) = orbit.step(dt);
        transform.translation = position;
        transform.look_to(heading, Vec3::Y);
    }
}

/// Tumble a destroyed target plane down to the ground.
fn update_falling(
    time: Res<Time>,
    ground: Res<Ground>,
    mut commands: Commands,
    mut vfx: Option<ResMut<crate::vfx::VfxQueue>>,
    mut falling: Query<(Entity, &mut Transform, &mut Falling, &mut Visibility)>,
) {
    let dt = time.delta_secs();
    let ground = ground.ground_level() + 1.0;
    for (entity, mut transform, mut fall, mut visibility) in &mut falling {
        fall.velocity += Vec3::NEG_Y * 9.81 * dt;
        transform.translation += fall.velocity * dt;
        transform.rotate_local_x(-FALL_SPIN * dt);
        if transform.translation.y <= ground {
            transform.translation.y = ground;
            if let Some(ref mut q) = vfx {
                q.push_explosion(transform.translation, 1.4);
            }
            *visibility = Visibility::Hidden;
            commands.entity(entity).remove::<Falling>();
        }
    }
}

/// Blow up destroyed targets and bring them back after a delay.
fn update_targets(
    time: Res<Time>,
    mut commands: Commands,
    mut score: ResMut<TargetScore>,
    mut vfx: Option<ResMut<crate::vfx::VfxQueue>>,
    mut targets: Query<(
        Entity,
        &mut TestTarget,
        &mut DamageModel,
        &Transform,
        &mut Visibility,
    )>,
) {
    let dt = time.delta_secs();
    for (entity, mut target, mut damage, transform, mut visibility) in &mut targets {
        if target.alive {
            if damage.is_destroyed(AircraftPart::Fuselage) {
                target.alive = false;
                target.respawn_in = RESPAWN_SECS;
                score.destroyed += 1;
                if let Some(ref mut q) = vfx {
                    let scale = if target.kind == TargetKind::Fuel { 1.85 } else { 1.25 };
                    q.push_explosion(transform.translation, scale);
                }
                if target.kind == TargetKind::Plane {
                    // Let it tumble down instead of vanishing.
                    let nose = transform.rotation * Vec3::NEG_Z;
                    commands.entity(entity).insert(Falling {
                        velocity: nose * 90.0,
                    });
                } else {
                    *visibility = Visibility::Hidden;
                }
            }
        } else {
            target.respawn_in -= dt;
            if target.respawn_in <= 0.0 {
                damage.repair_all();
                *visibility = Visibility::Inherited;
                target.alive = true;
            }
        }
    }
}

/// One marker per test target.
fn sync_target_markers(
    mut commands: Commands,
    mut markers: ResMut<TargetMarkers>,
    targets: Query<Entity, With<TestTarget>>,
) {
    let ids: HashSet<Entity> = targets.iter().collect();

    for entity in &ids {
        if !markers.0.contains_key(entity) {
            let marker = spawn_marker(&mut commands, 14.);
            markers.0.insert(*entity, marker);
        }
    }

    markers.0.retain(|target, marker| {
        if ids.contains(target) {
            true
        } else {
            commands.entity(*marker).despawn();
            false
        }
    });
}

/// Put an Air RB-style marker on every test target we have spotted.
fn update_target_markers(
    spotting: Res<Spotting>,
    local: Query<&Transform, With<PlayerControlled>>,
    camera: Query<(&Camera, &GlobalTransform), With<ChaseCamera>>,
    targets: Query<(Entity, &TestTarget, &Transform, Option<&AirframeSize>)>,
    markers: Res<TargetMarkers>,
    mut nodes: PlainMarkers,
) {
    let Ok(local) = local.single() else {
        return;
    };
    let Ok((camera, camera_transform)) = camera.single() else {
        return;
    };
    let camera_forward = camera_transform.forward();
    let view_cone = spotting.view_cone_cos();

    let Some(view) = camera.logical_viewport_size() else {
        return;
    };
    for (entity, target, transform, dimensions) in &targets {
        let Some(marker) = markers.0.get(&entity) else {
            continue;
        };
        let to_target = transform.translation - local.translation;
        let distance = to_target.length();
        let direction = to_target / distance.max(0.001);
        let in_cone = camera_forward.dot(direction) > view_cone;
        let spotted = target.alive
            && (distance < spotting.awareness_range
                || (distance < spotting.detection_range && in_cone));

        if spotted
            && camera_forward.dot(direction) > 0.
            && let Some(contact) =
                Contact::project(camera, camera_transform, transform, dimensions.copied())
        {
            nodes.show(
                *marker,
                contact,
                view,
                target.kind == TargetKind::Plane,
                format!("{}  {:.1} km", target.kind.label(), distance / 1000.0),
                Color::srgb(1.0, 0.55, 0.35),
            );
        } else {
            nodes.hide(*marker);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::AssetPlugin;

    fn targets_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AssetPlugin::default());
        app.init_asset::<Mesh>();
        app.init_asset::<StandardMaterial>();
        app.init_resource::<TargetScore>()
            .init_resource::<TargetsBuilt>()
            .init_resource::<MatchClient>()
            .init_resource::<Ground>()
            .add_systems(Update, (sync_targets, update_target_planes));
        app
    }

    #[test]
    fn free_flight_builds_targets_and_team_modes_clear_them() {
        let mut app = targets_app();

        app.update();
        let total = app.world().resource::<TargetScore>().total;
        assert!(total > 0, "free flight should place test targets");

        let mut query = app.world_mut().query::<&TestTarget>();
        let spawned = query.iter(app.world()).count() as u32;
        assert_eq!(spawned, total, "every target should be a TestTarget entity");

        // Both ground targets and planes are present.
        let mut query = app.world_mut().query::<&TestTarget>();
        assert!(
            query.iter(app.world()).any(|t| t.kind == TargetKind::Plane),
            "there should be at least one target plane"
        );

        // Entering a team mode clears them.
        app.world_mut().resource_mut::<MatchClient>().team = 0;
        app.update();
        assert_eq!(app.world().resource::<TargetScore>().total, 0);
        let mut query = app.world_mut().query::<&TestTarget>();
        assert_eq!(query.iter(app.world()).count(), 0);
    }

    #[test]
    fn targets_have_a_hit_box_and_health() {
        let mut app = targets_app();
        app.update();

        let mut query = app.world_mut().query::<(&TestTarget, &DamageModel)>();
        let mut seen = 0;
        for (target, damage) in query.iter(app.world()) {
            assert!(target.alive);
            assert!(damage.integrity(AircraftPart::Fuselage) > 0.0);
            seen += 1;
        }
        assert!(seen > 0);

        // Ground targets carry their own hit box; planes use the default.
        let mut query = app.world_mut().query::<(&TestTarget, Option<&HitBox>)>();
        for (target, hit_box) in query.iter(app.world()) {
            if target.kind != TargetKind::Plane {
                assert!(
                    hit_box.is_some_and(|b| b.0.min_element() > 0.0),
                    "ground targets need a non-empty hit box"
                );
            }
        }
    }

    #[test]
    fn target_plane_orbits_move_around_the_circle() {
        let mut orbit = Orbit {
            center: Vec3::new(0.0, 1000.0, 0.0),
            radius: 500.0,
            speed: 100.0,
            angle: 0.0,
            direction: 1.0,
        };
        let (start, _) = orbit.step(0.0);
        let (after, heading) = orbit.step(1.0);

        assert!(
            (after - start).length() > 50.0,
            "the plane should have moved along its orbit"
        );
        // It stays on the circle, at the orbit altitude.
        let radius = (after.x - orbit.center.x).hypot(after.z - orbit.center.z);
        assert!((radius - orbit.radius).abs() < 1.0);
        assert_eq!(after.y, orbit.center.y);
        // The heading is horizontal and non-zero.
        assert!(heading.length() > 0.5);
        assert_eq!(heading.y, 0.0);
    }
}
