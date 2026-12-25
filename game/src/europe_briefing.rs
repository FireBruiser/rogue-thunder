//! WWII Europe Strategic Theater Cartography & 3D God's-Eye Briefing Visualizer:
//!
//! 1. **EuropeMapTexture** rasterizes local Natural Earth land, lake and river
//!    vectors once. The campaign chart uses the same projection for its pins.
//! 2. **3D Tactical Briefing Airspace (`BriefingVisualPlugin`)**: When
//!    `run.phase == RunPhase::Briefing`, renders the dynamic translucent **Energy
//!    Hemisphere Dome** scaled to the selected aircraft's real climb/acceleration
//!    envelope, altitude contour rings, golden player approach marker & vector
//!    arrow, and color-coded 3D enemy formation markers with altitude drop-lines!

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::aircraft::AircraftRegistry;
use crate::roguelike::{BriefingEnvelope, EnemyRank, RoguelikeRun};

/// Procedural high-craft WWII Europe Theater tactical map image handle.
#[derive(Resource)]
pub struct EuropeMapTexture {
    pub handle: Handle<Image>,
}

/// Live camera orbit offset for the 3D God's-Eye Briefing camera.
#[derive(Resource)]
pub struct BriefingCameraState {
    pub orbit_yaw_offset: f32,
    pub elevation_deg: f32,
    pub last_envelope: Option<BriefingEnvelope>,
}

impl Default for BriefingCameraState {
    fn default() -> Self {
        Self {
            // Angled ~34° off the opposing airfield axis so both horizontal climb reach
            // and vertical altitude advantage read clearly in 3D perspective!
            orbit_yaw_offset: 0.60,
            elevation_deg: 42.0,
            last_envelope: None,
        }
    }
}

#[derive(Component)]
struct BriefingVisual;

#[derive(Component)]
struct BriefingEllipsoidSector;

#[derive(Component)]
struct BriefingFriendlyAirfield;

#[derive(Component)]
struct BriefingEnemyAirfield;

#[derive(Component)]
struct BriefingClimbBeam;

#[derive(Component)]
struct BriefingPlayerMarker;

#[derive(Component)]
struct BriefingPlayerStem;

#[derive(Component)]
struct BriefingToEnemyArrow;

#[derive(Resource, Default)]
struct BriefingSpawnStamp {
    active: bool,
    encounter_id: u32,
    enemy_count: usize,
    plane_name: String,
    mod_tier: u8,
}

pub struct EuropeBriefingPlugin;

impl Plugin for EuropeBriefingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BriefingCameraState>()
            .init_resource::<BriefingSpawnStamp>()
            .add_systems(Startup, generate_europe_map_texture)
            .add_systems(Update, sync_briefing_3d_visuals);
    }
}

// ============================================================================
// 1. Europe chart. Source and extraction instructions in tools/prepare_europe.py.
// ============================================================================

const MAP_W: usize = 3640;
const MAP_H: usize = 1960;
const WEST: f32 = -22.;
const NORTH: f32 = 59.6;
pub(crate) const CHART_DEGREES: Vec2 = Vec2::new(52., 28.);

pub(crate) fn chart_uv(lon: f32, lat: f32) -> Vec2 {
    Vec2::new(lon - WEST, NORTH - lat) / CHART_DEGREES
}

fn chart_mask() -> Vec<u8> {
    let mut mask = vec![0; MAP_W * MAP_H];
    let mut crossings = vec![Vec::<f32>::new(); MAP_H];
    let size = Vec2::new(MAP_W as f32, MAP_H as f32);
    for line in include_str!("europe.geo").lines() {
        let mut fields = line.split_ascii_whitespace();
        let layer = fields.next().unwrap();
        let points: Vec<_> = fields.map(|p| {
            let (x, y) = p.split_once(',').unwrap();
            chart_uv(x.parse().unwrap(), y.parse().unwrap()) * size
        }).collect();
        let mut prev = if layer == "R" { points[0] } else { *points.last().unwrap() };
        let mut first = MAP_H;
        let mut last = 0;
        for &p in &points {
            let a = prev;
            prev = p;
            if layer == "R" {
                let steps = (p - a).abs().max_element().ceil() as usize;
                for i in 0..steps {
                    let v = a.lerp(p, i as f32 / steps as f32);
                    if v.cmpge(Vec2::ZERO).all() && v.cmplt(size).all() {
                        mask[v.y as usize * MAP_W + v.x as usize] = 2;
                    }
                }
                continue;
            }
            // Half-open edges at pixel centers. Boundaries may extend off-chart.
            let lo = ((a.y.min(p.y) - 0.5).ceil() as usize).min(MAP_H);
            let hi = ((a.y.max(p.y) - 0.5).ceil() as usize).min(MAP_H);
            first = first.min(lo);
            last = last.max(hi);
            for y in lo..hi {
                crossings[y].push(a.x + (y as f32 + 0.5 - a.y) * (p.x - a.x) / (p.y - a.y));
            }
        }
        for y in first..last {
            let xs = &mut crossings[y];
            xs.sort_unstable_by(f32::total_cmp);
            for pair in xs.chunks_exact(2) {
                let x = |v: f32| ((v - 0.5).ceil() as usize).min(MAP_W);
                let row = y * MAP_W;
                mask[row + x(pair[0])..row + x(pair[1])].fill(u8::from(layer == "L"));
            }
            xs.clear();
        }
    }
    mask
}

fn generate_europe_map_texture(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let mask = chart_mask();
    // A two-pass distance field gives the coast a pale keyline and shallow water.
    let mut coast = vec![64u8; mask.len()];
    for i in MAP_W..mask.len() {
        if i % MAP_W == 0 { continue; }
        let sea = mask[i] == 0;
        coast[i] = if (mask[i-1] == 0) != sea || (mask[i-MAP_W] == 0) != sea {
            0
        } else {
            64.min(coast[i-1].min(coast[i-MAP_W]) + 1)
        };
    }
    for i in (0..mask.len() - MAP_W).rev() {
        if (i+1) % MAP_W != 0 {
            coast[i] = coast[i].min(coast[i+1].min(coast[i+MAP_W]) + 1);
        }
    }
    let mut rgba = Vec::with_capacity(mask.len() * 4);
    for (i, &value) in mask.iter().enumerate() {
        let (x, y) = (i % MAP_W, i / MAP_W);
        let d = coast[i] as i16;
        let grain = (((x * 37 ^ y * 17) & 15) as i16 - 8) / 3;
        // Five-degree graticule at 70 pixels per degree.
        let grid = if (x + 210) % 350 < 2 || (y + 28) % 350 < 2 { 13 } else { 0 };
        let light = grain + grid;
        let (r, g, b) = match value {
            2 => (35, 68, 83),
            _ if d <= 2 => (111, 154, 157),
            0 => {
                let shoal = (64 - d) / 3 + if d == 16 || d == 32 { 12 } else { 0 };
                (12 + shoal / 2, 32 + shoal, 51 + shoal)
            }
            _ => (45 + d / 9, 74 + d / 10, 74 - d / 10),
        };
        rgba.extend_from_slice(&[(r + light) as u8, (g + light) as u8, (b + light) as u8, 255]);
    }
    let image = Image::new(
        Extent3d {
            width: MAP_W as u32,
            height: MAP_H as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    let handle = images.add(image);
    commands.insert_resource(EuropeMapTexture { handle });
}

// ============================================================================
// 2. Live 3D God's-Eye Briefing Energy Hemisphere & Enemy Markers
// ============================================================================

/// Build ONLY the forward-facing sector of a unit ellipsoid (`azimuth ∈ [-max_az, +max_az]`
/// around `-Z` forward, `elevation ∈ [0, max_elev]`), plus optional wireframe edge ribs!
/// Centered at Friendly Virtual Airfield `(0, 0, 0)` so zero useless rear hemisphere is drawn.
fn build_forward_ellipsoid_sector_mesh(
    rings: usize,
    sectors: usize,
    max_az_rad: f32,
    max_elev_rad: f32,
) -> Mesh {
    use bevy::mesh::{Indices, PrimitiveTopology};

    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();

    for r in 0..=rings {
        let elev = (r as f32 / rings as f32) * max_elev_rad;
        let y = elev.sin();
        let rad = elev.cos();
        for s in 0..=sectors {
            let frac = s as f32 / sectors as f32;
            let az = -max_az_rad + frac * (2.0 * max_az_rad);
            // Local forward = -Z, starboard = +X, up = +Y
            let x = rad * az.sin();
            let z = -rad * az.cos();
            positions.push([x, y, z]);
            normals.push([x, y, z]);
            uvs.push([frac, r as f32 / rings as f32]);
        }
    }

    let stride = (sectors + 1) as u32;
    for r in 0..rings as u32 {
        for s in 0..sectors as u32 {
            let i0 = r * stride + s;
            let i1 = i0 + 1;
            let i2 = i0 + stride;
            let i3 = i2 + 1;
            indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
        }
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_briefing_3d_visuals(
    mut commands: Commands,
    run: Res<RoguelikeRun>,
    registry: Res<AircraftRegistry>,
    mut cam_state: ResMut<BriefingCameraState>,
    mut stamp: ResMut<BriefingSpawnStamp>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    existing: Query<Entity, With<BriefingVisual>>,
    mut sector_q: Query<
        &mut Transform,
        (
            With<BriefingEllipsoidSector>,
            Without<BriefingClimbBeam>,
            Without<BriefingPlayerMarker>,
            Without<BriefingPlayerStem>,
            Without<BriefingToEnemyArrow>,
            Without<BriefingFriendlyAirfield>,
            Without<BriefingEnemyAirfield>,
        ),
    >,
    mut beam_q: Query<
        &mut Transform,
        (
            With<BriefingClimbBeam>,
            Without<BriefingEllipsoidSector>,
            Without<BriefingPlayerMarker>,
            Without<BriefingPlayerStem>,
            Without<BriefingToEnemyArrow>,
            Without<BriefingFriendlyAirfield>,
            Without<BriefingEnemyAirfield>,
        ),
    >,
    mut p_mark_q: Query<
        &mut Transform,
        (
            With<BriefingPlayerMarker>,
            Without<BriefingEllipsoidSector>,
            Without<BriefingClimbBeam>,
            Without<BriefingPlayerStem>,
            Without<BriefingToEnemyArrow>,
            Without<BriefingFriendlyAirfield>,
            Without<BriefingEnemyAirfield>,
        ),
    >,
    mut p_stem_q: Query<
        &mut Transform,
        (
            With<BriefingPlayerStem>,
            Without<BriefingEllipsoidSector>,
            Without<BriefingClimbBeam>,
            Without<BriefingPlayerMarker>,
            Without<BriefingToEnemyArrow>,
            Without<BriefingFriendlyAirfield>,
            Without<BriefingEnemyAirfield>,
        ),
    >,
    mut arrow_q: Query<
        &mut Transform,
        (
            With<BriefingToEnemyArrow>,
            Without<BriefingEllipsoidSector>,
            Without<BriefingClimbBeam>,
            Without<BriefingPlayerMarker>,
            Without<BriefingPlayerStem>,
            Without<BriefingFriendlyAirfield>,
            Without<BriefingEnemyAirfield>,
        ),
    >,
) {
    if !run.is_briefing_camera() {
        if stamp.active {
            for e in &existing {
                commands.entity(e).despawn();
            }
            stamp.active = false;
            cam_state.last_envelope = None;
        }
        return;
    }

    let Some(enc) = run.active_encounter.as_ref() else {
        return;
    };
    let Some(mut spec) = registry
        .get(&run.player_plane)
        .or_else(|| registry.specs.first())
        .cloned()
    else {
        return;
    };
    run.apply_upgrades_to_spec(&mut spec);
    let env = run.briefing.evaluate_encounter(
        &spec,
        run.buffs.next_room_alt_bonus_m,
        &enc.enemies,
        |name| registry.get(name).cloned(),
    );
    cam_state.last_envelope = Some(env.clone());

    let cur_tier = run.active_aircraft().mod_tier;
    // Respawn runway markers, forward ellipsoid sector & enemy climb paths when encounter or aircraft changes!
    let need_spawn = !stamp.active
        || stamp.encounter_id != enc.variant_id
        || stamp.enemy_count != enc.enemies.len()
        || stamp.plane_name != run.player_plane
        || stamp.mod_tier != cur_tier;
    if need_spawn {
        for e in &existing {
            commands.entity(e).despawn();
        }
        stamp.active = true;
        stamp.encounter_id = enc.variant_id;
        stamp.enemy_count = enc.enemies.len();
        stamp.plane_name = run.player_plane.clone();
        stamp.mod_tier = cur_tier;

        let forward_rot = Quat::from_rotation_y(-run.briefing.arena_yaw_rad);
        let max_az = crate::roguelike::BRIEFING_MAX_AZIMUTH_DEG.to_radians();
        let max_elev = 68.0_f32.to_radians();

        // 1. Friendly Virtual Airfield Runway Strip + Beacon (CENTER of player's forward climb ellipsoid!)
        let friendly_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(0.24, 0.94, 0.68),
            emissive: LinearRgba::rgb(0.45, 2.2, 1.4),
            unlit: true,
            ..default()
        });
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(110.0, 18.0, 520.0))),
            MeshMaterial3d(friendly_mat.clone()),
            Transform::from_translation(env.friendly_airfield).with_rotation(forward_rot),
            BriefingVisual,
            BriefingFriendlyAirfield,
        ));
        commands.spawn((
            Mesh3d(meshes.add(Cylinder::new(8.0, env.friendly_airfield.y.max(10.0)))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::srgba(0.24, 0.94, 0.68, 0.45),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            })),
            Transform::from_translation(Vec3::new(
                env.friendly_airfield.x,
                env.friendly_airfield.y * 0.5,
                env.friendly_airfield.z,
            )),
            BriefingVisual,
        ));

        // 2. Opposing Enemy Virtual Airfield Runway Strip!
        let enemy_field_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.28, 0.24),
            emissive: LinearRgba::rgb(2.2, 0.45, 0.35),
            unlit: true,
            ..default()
        });
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(110.0, 18.0, 520.0))),
            MeshMaterial3d(enemy_field_mat.clone()),
            Transform::from_translation(env.enemy_airfield).with_rotation(forward_rot),
            BriefingVisual,
            BriefingEnemyAirfield,
        ));

        // 3. Forward-Facing Translucent Climb Ellipsoid Sector centered at Friendly Virtual Airfield!
        let sector_mesh = meshes.add(build_forward_ellipsoid_sector_mesh(14, 22, max_az, max_elev));
        let sector_mat = materials.add(StandardMaterial {
            base_color: Color::srgba(0.18, 0.78, 0.98, 0.16),
            emissive: LinearRgba::rgb(0.08, 0.42, 0.68),
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            unlit: true,
            ..default()
        });
        commands.spawn((
            Mesh3d(sector_mesh),
            MeshMaterial3d(sector_mat),
            Transform::from_translation(env.friendly_airfield)
                .with_rotation(forward_rot)
                .with_scale(Vec3::new(env.player_r_horiz, env.player_r_vert, env.player_r_horiz)),
            BriefingVisual,
            BriefingEllipsoidSector,
        ));

        // 4. Crisp Forward-Sector Latitude Contour Arcs (0% Low Fast, 50% Balanced, 100% Peak Climb)
        let dot_mesh = meshes.add(Sphere::new(18.0));
        for &(alt_f, col) in &[
            (0.0_f32, Color::srgb(0.28, 0.96, 0.62)),
            (0.50_f32, Color::srgb(0.34, 0.86, 1.0)),
            (1.0_f32, Color::srgb(1.0, 0.80, 0.24)),
        ] {
            let arc_mat = materials.add(StandardMaterial {
                base_color: col,
                emissive: LinearRgba::from(col) * 1.4,
                unlit: true,
                ..default()
            });
            let elev = alt_f * max_elev;
            for step in 0..=16 {
                let frac = step as f32 / 16.0;
                let az = -max_az + frac * (2.0 * max_az);
                let dir_h = (env.base_fwd * az.cos() + env.base_right * az.sin()).normalize_or_zero();
                let pt = env.friendly_airfield
                    + dir_h * (env.player_r_horiz * elev.cos())
                    + Vec3::Y * (env.player_r_vert * elev.sin());
                commands.spawn((
                    Mesh3d(dot_mesh.clone()),
                    MeshMaterial3d(arc_mat.clone()),
                    Transform::from_translation(pt),
                    BriefingVisual,
                ));
            }
        }

        // 5. Player Climb Trajectory Beam (Friendly Airfield -> Player Point) + Beacon + Vector to Enemy!
        let player_mat = materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.86, 0.24),
            emissive: LinearRgba::rgb(2.4, 1.8, 0.3),
            unlit: true,
            ..default()
        });
        let beam_mat = materials.add(StandardMaterial {
            base_color: Color::srgba(0.32, 0.96, 0.78, 0.78),
            emissive: LinearRgba::rgb(0.4, 1.8, 1.4),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        });
        let stem_mat = materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.86, 0.24, 0.55),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        });
        commands.spawn((
            Mesh3d(meshes.add(Cylinder::new(14.0, 1.0))),
            MeshMaterial3d(beam_mat),
            Transform::default(),
            BriefingVisual,
            BriefingClimbBeam,
        ));
        commands.spawn((
            Mesh3d(meshes.add(Cone::new(54.0, 150.0))),
            MeshMaterial3d(player_mat.clone()),
            Transform::default(),
            BriefingVisual,
            BriefingPlayerMarker,
        ));
        commands.spawn((
            Mesh3d(meshes.add(Cylinder::new(6.0, 1.0))),
            MeshMaterial3d(stem_mat),
            Transform::default(),
            BriefingVisual,
            BriefingPlayerStem,
        ));
        commands.spawn((
            Mesh3d(meshes.add(Cylinder::new(10.0, 1.0))),
            MeshMaterial3d(player_mat),
            Transform::default(),
            BriefingVisual,
            BriefingToEnemyArrow,
        ));

        // 6. Enemy Simultaneous-Takeoff Climb Paths (Enemy Airfield -> Enemy Intercept!) & Rank Markers
        let enemy_cone = meshes.add(Cone::new(48.0, 136.0));
        let enemy_stem = meshes.add(Cylinder::new(5.0, 1.0));
        let enemy_beam_mesh = meshes.add(Cylinder::new(8.0, 1.0));
        for (idx, slot) in enc.enemies.iter().enumerate() {
            let Some(est) = env.enemies.get(idx) else {
                continue;
            };
            let col = match slot.rank {
                EnemyRank::Regular => Color::srgb(0.98, 0.34, 0.28),
                EnemyRank::MiniBoss => Color::srgb(1.0, 0.72, 0.16),
                EnemyRank::BigBoss => Color::srgb(1.0, 0.16, 0.38),
            };
            let mat = materials.add(StandardMaterial {
                base_color: col,
                emissive: LinearRgba::from(col) * 1.8,
                unlit: true,
                ..default()
            });
            let trail_mat = materials.add(StandardMaterial {
                base_color: col.with_alpha(0.36),
                emissive: LinearRgba::from(col) * 0.55,
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            });
            let e_rot = est.rot * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
            commands.spawn((
                Mesh3d(enemy_cone.clone()),
                MeshMaterial3d(mat),
                Transform::from_translation(est.pos).with_rotation(e_rot),
                BriefingVisual,
            ));
            // Climb beam from Enemy Virtual Airfield -> Enemy's Champion-AI predicted intercept point!
            let e_delta = est.pos - env.enemy_airfield;
            let e_len = e_delta.length().max(1.0);
            commands.spawn((
                Mesh3d(enemy_beam_mesh.clone()),
                MeshMaterial3d(trail_mat.clone()),
                Transform::from_translation(env.enemy_airfield + e_delta * 0.5)
                    .with_rotation(Quat::from_rotation_arc(Vec3::Y, e_delta / e_len))
                    .with_scale(Vec3::new(1.0, e_len, 1.0)),
                BriefingVisual,
            ));
            let stem_h = est.pos.y.max(10.0);
            commands.spawn((
                Mesh3d(enemy_stem.clone()),
                MeshMaterial3d(trail_mat),
                Transform::from_translation(Vec3::new(est.pos.x, stem_h * 0.5, est.pos.z))
                    .with_scale(Vec3::new(1.0, stem_h, 1.0)),
                BriefingVisual,
            ));
        }
    }

    // Smoothly update player's selected climb point, climb beam from Friendly Airfield, & arrow to enemy!
    if let Ok(mut tf) = sector_q.single_mut() {
        tf.translation = env.friendly_airfield;
        tf.scale = Vec3::new(env.player_r_horiz, env.player_r_vert, env.player_r_horiz);
    }
    if let Ok(mut tf) = beam_q.single_mut() {
        let delta = env.player_pos - env.friendly_airfield;
        let len = delta.length().max(1.0);
        tf.translation = env.friendly_airfield + delta * 0.5;
        tf.rotation = Quat::from_rotation_arc(Vec3::Y, delta / len);
        tf.scale = Vec3::new(1.0, len, 1.0);
    }
    if let Ok(mut tf) = p_mark_q.single_mut() {
        tf.translation = env.player_pos;
        tf.rotation = env.player_rot * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    }
    if let Ok(mut tf) = p_stem_q.single_mut() {
        let h = env.player_pos.y.max(10.0);
        tf.translation = Vec3::new(env.player_pos.x, h * 0.5, env.player_pos.z);
        tf.scale = Vec3::new(1.0, h, 1.0);
    }
    if let Ok(mut tf) = arrow_q.single_mut() {
        let target_pt = env.enemies.first().map_or(env.enemy_airfield, |e| e.pos);
        let delta = target_pt - env.player_pos;
        let len = delta.length().max(1.0);
        let arrow_len = (len * 0.45).clamp(240.0, 1200.0);
        let dir = delta / len;
        tf.translation = env.player_pos + dir * (arrow_len * 0.5 + 110.0);
        tf.rotation = Quat::from_rotation_arc(Vec3::Y, dir);
        tf.scale = Vec3::new(1.0, arrow_len, 1.0);
    }
}
