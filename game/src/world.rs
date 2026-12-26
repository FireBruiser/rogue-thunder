//! The map: ground/water, a runway, scattered landmarks, and the sun.
//!
//! A server can ship a full **map document** (see [`crate::map_doc`]) which the
//! client builds here: terrain plus every placed object. When no map document
//! arrives (single-player, or a rules-only map) the client falls back to the
//! built-in procedural **Training** and **Pacific Islands** terrains, chosen by
//! the server's map name.

use bevy::prelude::*;

use openthunder::map_doc::{MapDoc, MapObject, ObjectKind};

use crate::net::{ConnectionStatus, NetClient};

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldKind>()
            .init_resource::<MapSource>()
            .init_resource::<BuiltWorld>()
            .init_resource::<Ground>()
            .add_systems(Startup, setup_world)
            .add_systems(Update, switch_world);
    }
}

/// The raw map text the server sent (empty until one arrives). Filled in by
/// `net.rs` when the `MAP` message arrives.
#[derive(Resource, Default)]
pub struct MapSource {
    pub text: String,
}

/// What is currently built, so the world is only rebuilt when it changes.
#[derive(Resource, Default)]
struct BuiltWorld {
    /// The map text that was built (`""` = the legacy procedural terrain).
    source: String,
    kind: WorldKind,
}

/// Which terrain is currently built.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum WorldKind {
    #[default]
    Training,
    Islands,
}

impl WorldKind {
    fn for_map(map: &str) -> Self {
        let name = map.to_lowercase();
        if name.contains("island") || name.contains("pacific") {
            WorldKind::Islands
        } else {
            WorldKind::Training
        }
    }

    /// Height of the main landmass, where ground targets sit.
    pub(crate) fn ground_level(self) -> f32 {
        match self {
            WorldKind::Training => 0.0,
            WorldKind::Islands => 150.0,
        }
    }
}

/// Approximate terrain height at a world position, for the ground/landing model.
///
/// Training is a flat field; the islands map is water with a single rounded
/// home island (where the runway sits).
pub(crate) fn terrain_height(kind: WorldKind, x: f32, z: f32) -> f32 {
    match kind {
        WorldKind::Training => 0.0,
        WorldKind::Islands => {
            let radius = 2600.0;
            let r = (x * x + z * z).sqrt();
            if r < radius {
                let t = 1.0 - (r / radius).powi(2);
                150.0 * t.max(0.0).sqrt()
            } else {
                0.0
            }
        }
    }
}

/// The terrain currently in use, for the ground/landing model. Mirrors what was
/// last built so the flight model samples the same heights as the mesh.
#[derive(Resource, Default)]
pub struct Ground {
    pub kind: WorldKind,
    pub terrain: openthunder::map_doc::Terrain,
    /// Exact terrain height grid unpacked directly from War Thunder `levels/*.bin`, when active.
    pub wt_elevation: Option<std::sync::Arc<wt_unpack::scene::TerrainElevation>>,
    /// Highest terrain peak near the center combat zone (`[-4.5km, +4.5km]`) for safe spawn clearance.
    pub wt_safe_floor_m: f32,
}

impl Ground {
    /// Terrain height at a world position.
    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        if let Some(wt) = &self.wt_elevation {
            return wt.height_at_bridge_xz(x, z);
        }
        if self.terrain.heightmap.is_some() {
            self.terrain.height_at(x, z)
        } else {
            terrain_height(self.kind, x, z)
        }
    }

    /// Height where the runway / ground targets sit.
    pub fn ground_level(&self) -> f32 {
        if let Some(wt) = &self.wt_elevation {
            return wt.center_ground_level();
        }
        match &self.terrain.heightmap {
            Some(map) => map.sample(0.0, 0.0),
            None => self.kind.ground_level(),
        }
    }

    /// Safe baseline terrain clearance near map center (prevents spawning inside peaks on Alps/Ireland/Zhangjiajie).
    pub fn safe_combat_floor(&self) -> f32 {
        if self.wt_elevation.is_some() {
            self.wt_safe_floor_m.max(self.ground_level())
        } else {
            self.ground_level()
        }
    }
}

/// Marks everything the world builder spawned, so it can be rebuilt.
#[derive(Component)]
pub(crate) struct WorldEntity;

fn setup_world(
    mut commands: Commands,
    mut ground: ResMut<Ground>,
    mut built: ResMut<BuiltWorld>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // --- Physically-calibrated War Thunder Sun (4-cascade 4096px shadows + SunDisk) ---
    let sun_dir = Vec3::new(0.45, 0.56, 0.69).normalize();
    commands.spawn((
        DirectionalLight {
            color: Color::srgb(1.0, 0.96, 0.90),
            illuminance: bevy::light::light_consts::lux::RAW_SUNLIGHT,
            shadow_maps_enabled: true,
            shadow_depth_bias: 0.03,
            shadow_normal_bias: 1.4,
            ..default()
        },
        bevy::light::SunDisk::EARTH,
        bevy::light::CascadeShadowConfigBuilder {
            num_cascades: 4,
            minimum_distance: 0.5,
            first_cascade_far_bound: 42.0,
            maximum_distance: 2600.0,
            overlap_proportion: 0.25,
        }
        .build(),
        Transform::from_translation(sun_dir * 20_000.0).looking_at(Vec3::ZERO, Vec3::Y),
        crate::wt_lighting::WtSunLight,
    ));

    // When local War Thunder maps are active (and not in `--p0-probe`), skip building
    // the legacy low-poly green-sphere Islands mounds completely! Show only a clean
    // sunlit ocean horizon for the ~1s while `levels/britain.bin` unpacks asynchronously.
    if crate::wt_assets::wt_assets_available() && !crate::p0_probe::enabled() {
        ground.kind = WorldKind::Training;
        built.kind = WorldKind::Training;
        let water_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.06, 0.16, 0.26),
            perceptual_roughness: 0.22,
            metallic: 0.12,
            reflectance: 0.65,
            ..default()
        });
        commands.spawn((
            Mesh3d(meshes.add(Plane3d::default().mesh().size(180_000.0, 180_000.0))),
            MeshMaterial3d(water_mat),
            crate::lithograph::SeaSurface,
            Transform::from_xyz(0.0, -1.0, 0.0),
            WorldEntity,
        ));
        return;
    }

    // Use scenic Pacific Archipelago in Roguelike air-combat mode without WT assets,
    // or flat Training field in `--p0-probe` / `--free-flight` for deterministic benchmarks.
    let initial_kind = if crate::p0_probe::instant_combat_enabled() && !crate::p0_probe::enabled() {
        WorldKind::Islands
    } else {
        WorldKind::Training
    };
    ground.kind = initial_kind;
    built.kind = initial_kind;
    build_world(&mut commands, &mut meshes, &mut materials, initial_kind);
}

/// Rebuild the terrain when the server tells us we are on a different map, or
/// when a full map document arrives.
fn switch_world(
    mut commands: Commands,
    client: Res<NetClient>,
    source: Res<MapSource>,
    mut built: ResMut<BuiltWorld>,
    mut ground: ResMut<Ground>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    existing: Query<Entity, With<WorldEntity>>,
) {
    let name = {
        let status = client.status.lock().unwrap();
        match &*status {
            ConnectionStatus::Connected { map, .. } => map.clone(),
            _ => return,
        }
    };
    let text = source.text.clone();
    let kind = WorldKind::for_map(&name);
    if built.source == text && built.kind == kind {
        return;
    }
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    built.source = text.clone();
    built.kind = kind;
    ground.kind = kind;
    if text.trim().is_empty() {
        ground.terrain = openthunder::map_doc::Terrain::default();
        build_world(&mut commands, &mut meshes, &mut materials, kind);
    } else {
        let doc = MapDoc::parse(&name, &text);
        ground.terrain = doc.terrain.clone();
        build_map(&mut commands, &mut meshes, &mut materials, &doc);
    }
}

/// A tiny deterministic PRNG so a map looks the same every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as f32) / ((1u64 << 31) as f32)
    }

    fn range(&mut self, min: f32, max: f32) -> f32 {
        min + self.next() * (max - min)
    }
}

fn build_world(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    kind: WorldKind,
) {
    match kind {
        WorldKind::Training => build_training(commands, meshes, materials),
        WorldKind::Islands => build_islands(commands, meshes, materials),
    }
    build_cloud_deck(commands, meshes, materials);
}

/// High-altitude sunlit volumetric-style cloud clusters giving unmistakable
/// spatial depth, speed sensation, and War Thunder sky drama!
fn build_cloud_deck(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    build_cloud_deck_above(commands, meshes, materials, 0.0);
}

pub(crate) fn build_cloud_deck_above(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    terrain_floor_m: f32,
) {
    // When War Thunder volumetric textured weather & clouds are active (`wt_weather.rs`),
    // NEVER spawn the legacy low-poly icosphere clouds!
    if crate::wt_assets::wt_assets_available() {
        return;
    }
    let cloud_base = (terrain_floor_m + 1450.0).max(1650.0);
    let cloud_top = cloud_base + 1600.0;
    let cloud_mesh = meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap());
    let cloud_sunlit = materials.add(StandardMaterial {
        base_color: Color::srgba(0.97, 0.96, 0.94, 0.88),
        perceptual_roughness: 1.0,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let cloud_shade = materials.add(StandardMaterial {
        base_color: Color::srgba(0.78, 0.84, 0.92, 0.80),
        perceptual_roughness: 1.0,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });

    let mut rng = Rng(0xC10D_5EAD_2026_1224);
    for idx in 0..48 {
        let angle = rng.range(0.0, std::f32::consts::TAU);
        let dist = rng.range(900.0, 14_500.0);
        let cx = angle.cos() * dist;
        let cz = angle.sin() * dist;
        let cy = rng.range(cloud_base, cloud_top);
        let base_r = rng.range(140.0, 340.0);

        // Multi-lobe cumulus cluster (3-4 overlapping flattened puffs)
        let lobes = 3 + (idx % 2);
        for l in 0..lobes {
            let ox = rng.range(-base_r * 0.75, base_r * 0.75);
            let oz = rng.range(-base_r * 0.75, base_r * 0.75);
            let oy = rng.range(-base_r * 0.14, base_r * 0.22);
            let sx = base_r * rng.range(0.65, 1.15);
            let sy = base_r * rng.range(0.24, 0.42);
            let sz = base_r * rng.range(0.65, 1.15);
            let mat = if l == 0 && oy < 0.0 {
                cloud_shade.clone()
            } else {
                cloud_sunlit.clone()
            };
            commands.spawn((
                Mesh3d(cloud_mesh.clone()),
                MeshMaterial3d(mat),
                Transform::from_xyz(cx + ox, cy + oy, cz + oz).with_scale(Vec3::new(sx, sy, sz)),
                bevy::light::NotShadowCaster,
                WorldEntity,
            ));
        }
    }
}

/// The flat training field: green ground, a runway, and scattered blocks.
fn build_training(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let ground = materials.add(StandardMaterial {
        base_color: Color::srgb(0.17, 0.27, 0.12),
        perceptual_roughness: 1.0,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(60_000.0, 60_000.0))),
        MeshMaterial3d(ground),
        WorldEntity,
    ));

    // --- Runway, so the start position has a reference point ---
    let runway = materials.add(StandardMaterial {
        base_color: Color::srgb(0.09, 0.09, 0.10),
        perceptual_roughness: 0.9,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(60.0, 0.4, 1400.0))),
        MeshMaterial3d(runway),
        Transform::from_xyz(0.0, 0.2, 0.0),
        WorldEntity,
    ));

    let block = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let building = materials.add(StandardMaterial {
        base_color: Color::srgb(0.36, 0.34, 0.31),
        perceptual_roughness: 0.85,
        ..default()
    });
    let tree = materials.add(StandardMaterial {
        base_color: Color::srgb(0.10, 0.22, 0.08),
        perceptual_roughness: 0.95,
        ..default()
    });

    let mut rng = Rng(0x1234_5678_9abc_def0);
    for _ in 0..500 {
        let x = rng.range(-9000.0, 9000.0);
        let z = rng.range(-9000.0, 9000.0);
        // Keep the runway clear.
        if x.abs() < 120.0 && z.abs() < 900.0 {
            continue;
        }
        let width = rng.range(20.0, 65.0);
        let depth = rng.range(20.0, 65.0);
        let height = rng.range(15.0, 105.0);
        let material = if rng.next() > 0.5 {
            tree.clone()
        } else {
            building.clone()
        };
        commands.spawn((
            Mesh3d(block.clone()),
            MeshMaterial3d(material),
            Transform::from_xyz(x, height * 0.5, z).with_scale(Vec3::new(width, height, depth)),
            WorldEntity,
        ));
    }
}

/// A Pacific island chain: water, green islands with sandy beaches, a runway on
/// the home island, and palm-ish trees.
fn build_islands(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    // --- Water ---
    let water = materials.add(StandardMaterial {
        base_color: Color::srgb(0.09, 0.28, 0.42),
        perceptual_roughness: 0.4,
        metallic: 0.1,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(120_000.0, 120_000.0))),
        MeshMaterial3d(water),
        crate::lithograph::SeaSurface,
        WorldEntity,
    ));

    let land = materials.add(StandardMaterial {
        base_color: Color::srgb(0.20, 0.32, 0.13),
        perceptual_roughness: 0.95,
        ..default()
    });
    let sand = materials.add(StandardMaterial {
        base_color: Color::srgb(0.72, 0.66, 0.44),
        perceptual_roughness: 1.0,
        ..default()
    });
    let runway = materials.add(StandardMaterial {
        base_color: Color::srgb(0.10, 0.10, 0.11),
        perceptual_roughness: 0.9,
        ..default()
    });
    let tree = materials.add(StandardMaterial {
        base_color: Color::srgb(0.10, 0.24, 0.09),
        perceptual_roughness: 0.95,
        ..default()
    });

    // A flattened sphere makes a passable island mound.
    let mound = meshes.add(Sphere::new(1.0).mesh().ico(3).unwrap());

    let island =
        |commands: &mut Commands, x: f32, z: f32, radius: f32, height: f32, beach: bool| {
            if beach {
                commands.spawn((
                    Mesh3d(mound.clone()),
                    MeshMaterial3d(sand.clone()),
                    Transform::from_xyz(x, 0.0, z).with_scale(Vec3::new(
                        radius * 1.15,
                        height * 0.45,
                        radius * 1.15,
                    )),
                    WorldEntity,
                ));
            }
            commands.spawn((
                Mesh3d(mound.clone()),
                MeshMaterial3d(land.clone()),
                Transform::from_xyz(x, 0.0, z).with_scale(Vec3::new(radius, height, radius)),
                WorldEntity,
            ));
        };

    // --- Home island with the runway (near the spawn) ---
    island(commands, 0.0, 0.0, 2600.0, 150.0, true);
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(70.0, 4.0, 1600.0))),
        MeshMaterial3d(runway.clone()),
        Transform::from_xyz(0.0, 152.0, 0.0),
        WorldEntity,
    ));

    // --- The rest of the chain ---
    let mut rng = Rng(0x00c0_ffee_1234_5678);
    for _ in 0..14 {
        let angle = rng.range(0.0, std::f32::consts::TAU);
        let distance = rng.range(4500.0, 16000.0);
        let x = angle.cos() * distance;
        let z = angle.sin() * distance;
        let radius = rng.range(500.0, 2200.0);
        let height = rng.range(60.0, 260.0);
        island(commands, x, z, radius, height, true);

        // Trees on top.
        let block = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
        for _ in 0..18 {
            let tx = x + rng.range(-radius * 0.7, radius * 0.7);
            let tz = z + rng.range(-radius * 0.7, radius * 0.7);
            let height = rng.range(15.0, 40.0);
            commands.spawn((
                Mesh3d(block.clone()),
                MeshMaterial3d(tree.clone()),
                Transform::from_xyz(tx, height * 0.5, tz).with_scale(Vec3::new(12.0, height, 12.0)),
                WorldEntity,
            ));
        }
    }
}

/// Build a world from a mission-editor map document: terrain, then every object.
fn build_map(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    doc: &MapDoc,
) {
    let terrain = &doc.terrain;
    let size = terrain.size.max(1_000.0);

    // Ground: a sculpted, vertex-coloured heightmap mesh, or a flat plane.
    match &terrain.heightmap {
        Some(map) => {
            let material = materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 1.0,
                ..default()
            });
            commands.spawn((
                Mesh3d(meshes.add(heightmap_mesh(
                    map,
                    terrain.ground_color,
                    terrain.rock_color,
                ))),
                MeshMaterial3d(material),
                WorldEntity,
            ));
        }
        None => {
            let material = materials.add(StandardMaterial {
                base_color: srgb(terrain.ground_color),
                perceptual_roughness: 1.0,
                ..default()
            });
            commands.spawn((
                Mesh3d(meshes.add(Plane3d::default().mesh().size(size, size))),
                MeshMaterial3d(material),
                WorldEntity,
            ));
        }
    }

    if terrain.water {
        let water = materials.add(StandardMaterial {
            base_color: srgb(terrain.water_color),
            perceptual_roughness: 0.35,
            metallic: 0.1,
            ..default()
        });
        commands.spawn((
            Mesh3d(meshes.add(Plane3d::default().mesh().size(size * 3.0, size * 3.0))),
            MeshMaterial3d(water),
            crate::lithograph::SeaSurface,
            Transform::from_xyz(0.0, terrain.water_level, 0.0),
            WorldEntity,
        ));
    }

    for object in &doc.objects {
        spawn_object(commands, meshes, materials, object);
    }
}

/// Build a vertex-coloured triangle mesh from a heightmap. Steep faces are
/// tinted toward the rock colour; flat ground keeps the ground colour.
fn heightmap_mesh(
    map: &openthunder::terrain::Heightmap,
    ground_color: [f32; 3],
    rock_color: [f32; 3],
) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::color::LinearRgba;
    use bevy::mesh::{Indices, PrimitiveTopology};

    let n = map.resolution;
    let cell = map.cell();
    let half = map.size * 0.5;
    let ground = Color::srgb(ground_color[0], ground_color[1], ground_color[2]);
    let rock = Color::srgb(rock_color[0], rock_color[1], rock_color[2]);

    let mut positions = Vec::with_capacity(n * n);
    let mut normals = Vec::with_capacity(n * n);
    let mut colors = Vec::with_capacity(n * n);

    for iz in 0..n {
        for ix in 0..n {
            let x = -half + ix as f32 * cell;
            let z = -half + iz as f32 * cell;
            positions.push([x, map.height(ix, iz), z]);

            // Central-difference normal.
            let left = map.height(ix.saturating_sub(1), iz);
            let right = map.height((ix + 1).min(n - 1), iz);
            let down = map.height(ix, iz.saturating_sub(1));
            let up = map.height(ix, (iz + 1).min(n - 1));
            let normal = Vec3::new(left - right, 2.0 * cell, down - up).normalize_or_zero();
            normals.push(normal.to_array());

            let slope = (1.0 - normal.y.clamp(0.0, 1.0)) * 3.0;
            let tinted = ground.mix(&rock, slope.clamp(0.0, 1.0));
            let linear = LinearRgba::from(tinted);
            colors.push([linear.red, linear.green, linear.blue, 1.0]);
        }
    }

    let mut indices = Vec::with_capacity((n - 1) * (n - 1) * 6);
    for iz in 0..n - 1 {
        for ix in 0..n - 1 {
            let a = (iz * n + ix) as u32;
            let b = a + 1;
            let c = a + n as u32;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

/// Spawn one placed object. Primitives are unit meshes scaled by the object;
/// [`ObjectKind::Model`] loads the object's glTF/GLB file.
fn spawn_object(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    object: &MapObject,
) {
    let transform = Transform::from_xyz(object.position[0], object.position[1], object.position[2])
        .with_rotation(Quat::from_rotation_y(object.yaw.to_radians()))
        .with_scale(Vec3::from(object.scale));

    if object.kind == ObjectKind::Model {
        let entity = commands
            .spawn((transform, Visibility::default(), WorldEntity))
            .id();
        if let Some(path) = object.model.as_deref() {
            crate::models::queue_model(commands, entity, path);
        }
        return;
    }

    let material = materials.add(StandardMaterial {
        base_color: srgb(object.color),
        perceptual_roughness: 0.9,
        ..default()
    });
    let mesh = match object.kind {
        // A flattened sphere makes a passable hill.
        ObjectKind::Hill => meshes.add(Sphere::new(0.5).mesh().ico(3).unwrap()),
        _ => meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
    };
    commands.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material),
        transform,
        WorldEntity,
    ));
}

/// An sRGB colour from linear-ish editor components.
fn srgb(color: [f32; 3]) -> Color {
    Color::srgb(color[0], color[1], color[2])
}
