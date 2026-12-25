//! WWII Europe Strategic Theater Cartography & 3D God's-Eye Briefing Visualizer:
//!
//! 1. **`EuropeMapTexture` (`Handle<Image>`)**: Generated procedurally on `Startup`
//!    (`960 × 560` RGBA) using authentic WWII European lat/lon coastline polygons
//!    (`lon: -12°..+22°`, `lat: 34°..59°`) covering Ireland, Great Britain, France,
//!    Iberia, Low Countries, Germany/Berlin, Alps, Italy, Corsica, Sicily,
//!    Scandinavia, and North Africa (Tunisia/Algeria) with vintage war-room
//!    bathymetry, military gridlines, and frontline shading!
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
// 1. Authentic WWII Europe Coastline Procedural Map Generator (`960 × 560`)
// ============================================================================

const MAP_W: usize = 960;
const MAP_H: usize = 560;
const LON_MIN: f32 = -12.0;
const LON_MAX: f32 = 22.0;
const LAT_MIN: f32 = 34.0;
const LAT_MAX: f32 = 59.0;

fn lonlat_to_px(lon: f32, lat: f32) -> (f32, f32) {
    let u = (lon - LON_MIN) / (LON_MAX - LON_MIN);
    let v = (LAT_MAX - lat) / (LAT_MAX - LAT_MIN);
    (u * (MAP_W as f32), v * (MAP_H as f32))
}

fn point_in_poly(px: f32, py: f32, poly: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        let intersect =
            ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / ((yj - yi) + 1e-6) + xi);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn poly_to_px(coords: &[(f32, f32)]) -> Vec<(f32, f32)> {
    coords.iter().map(|&(lon, lat)| lonlat_to_px(lon, lat)).collect()
}

fn generate_europe_map_texture(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    // Authentic WWII European landmass polygons in (lon_deg, lat_deg)
    let mainland = poly_to_px(&[
        // Iberia (Portugal / Spain)
        (-9.3, 37.0), (-9.0, 42.8), (-1.8, 43.4),
        // Western France (Biscay -> Brittany -> Normandy -> Calais)
        (-1.5, 45.6), (-4.7, 48.4), (-1.8, 49.6), (1.8, 50.9),
        // Low Countries & German North Sea Coast & Jutland
        (4.8, 52.9), (8.6, 54.0), (8.2, 57.1), (10.5, 57.7), (10.2, 54.5),
        // Baltic Coast (Germany -> Poland -> Lithuania)
        (13.8, 54.1), (18.8, 54.5), (22.5, 55.6), (22.5, 59.0),
        // Eastern edge down through Poland / Balkans / Greece
        (22.5, 38.0), (20.2, 39.5), (19.0, 42.2), (15.5, 44.6), (13.6, 45.7),
        // Italian Peninsula (Adriatic -> Boot Heel -> Toe -> Tyrrhenian -> Liguria)
        (12.4, 44.3), (14.2, 42.4), (18.4, 40.1), (16.5, 38.9), (15.7, 37.9),
        (14.1, 40.8), (11.2, 42.4), (9.0, 44.4),
        // Southern France & Eastern Spain (Mediterranean)
        (5.4, 43.3), (3.1, 42.5), (0.5, 40.6), (-1.2, 37.6), (-5.4, 36.1),
    ]);

    let great_britain = poly_to_px(&[
        (-5.5, 50.1), (-3.0, 51.4), (-4.8, 52.9), (-3.2, 54.8), (-5.6, 57.4),
        (-3.2, 58.6), (-1.8, 57.5), (-2.1, 55.8), (0.1, 53.5), (1.7, 52.5),
        (1.4, 51.1), (-1.8, 50.6),
    ]);

    let ireland = poly_to_px(&[
        (-10.1, 51.6), (-9.9, 53.6), (-8.2, 55.2), (-5.9, 55.0),
        (-6.0, 52.2), (-8.5, 51.5),
    ]);

    let corsica = poly_to_px(&[
        (8.6, 42.6), (9.4, 43.0), (9.5, 41.9), (9.2, 41.3), (8.6, 41.8),
    ]);

    let sardinia = poly_to_px(&[
        (8.2, 40.9), (9.5, 41.2), (9.8, 39.2), (8.4, 38.9),
    ]);

    let sicily = poly_to_px(&[
        (12.4, 37.9), (15.6, 38.3), (15.1, 36.7), (13.3, 37.3),
    ]);

    let north_africa = poly_to_px(&[
        (-12.0, 34.0), (-5.8, 35.8), (-1.0, 35.6), (3.2, 36.8), (8.8, 37.0),
        (11.1, 37.1), (11.1, 34.0),
    ]);

    let scandinavia = poly_to_px(&[
        (5.0, 59.0), (7.5, 58.0), (11.0, 59.0), (13.0, 55.4), (16.5, 56.1),
        (19.0, 59.0),
    ]);

    let alps = poly_to_px(&[
        (6.0, 45.2), (7.4, 46.7), (10.5, 47.4), (14.6, 47.2),
        (14.0, 46.2), (9.6, 45.8), (6.8, 44.4),
    ]);

    let polys = [
        &mainland,
        &great_britain,
        &ireland,
        &corsica,
        &sardinia,
        &sicily,
        &north_africa,
        &scandinavia,
    ];

    let berlin_px = lonlat_to_px(13.4, 52.5);
    let ireland_px = lonlat_to_px(-8.5, 53.0);
    let corsica_px = lonlat_to_px(9.0, 42.1);
    let tunis_px = lonlat_to_px(10.0, 36.6);

    // Precompute land mask so we can detect crisp coastlines in 1 pass!
    let mut land = vec![false; MAP_W * MAP_H];
    let mut alpine = vec![false; MAP_W * MAP_H];
    for y in 0..MAP_H {
        let fy = y as f32 + 0.5;
        for x in 0..MAP_W {
            let fx = x as f32 + 0.5;
            let idx = y * MAP_W + x;
            let is_land = polys.iter().any(|p| point_in_poly(fx, fy, p));
            land[idx] = is_land;
            if is_land && point_in_poly(fx, fy, &alps) {
                alpine[idx] = true;
            }
        }
    }

    let mut rgba = vec![0u8; MAP_W * MAP_H * 4];
    for y in 0..MAP_H {
        for x in 0..MAP_W {
            let idx = y * MAP_W + x;
            let fx = x as f32;
            let fy = y as f32;
            let is_land = land[idx];

            // Detect 2px coastline edge
            let mut near_edge = false;
            if x >= 2 && x + 2 < MAP_W && y >= 2 && y + 2 < MAP_H {
                for dy in -2_isize..=2 {
                    for dx in -2_isize..=2 {
                        let nidx = ((y as isize + dy) as usize) * MAP_W + (x as isize + dx) as usize;
                        if land[nidx] != is_land {
                            near_edge = true;
                            break;
                        }
                    }
                    if near_edge {
                        break;
                    }
                }
            }

            // Base vintage dark naval/air-force war-room chart colors
            let (mut r, mut g, mut b) = if is_land {
                if alpine[idx] {
                    (66.0_f32, 74.0_f32, 66.0_f32) // Alpine snow-slate relief
                } else {
                    (46.0_f32, 58.0_f32, 48.0_f32) // European olive-chart terrain
                }
            } else {
                // Ocean bathymetry subtle gradient
                let depth = (fy / MAP_H as f32) * 8.0;
                (15.0 + depth * 0.4, 30.0 + depth * 0.7, 46.0 + depth * 1.1)
            };

            // Subtle organic topography grain
            let grain = (((x * 37 ^ y * 17) & 31) as f32 - 15.5) * 0.28;
            r += grain;
            g += grain;
            b += grain;

            // Axis Berlin heartland red tactical zone aura
            let d_berlin = ((fx - berlin_px.0).powi(2) + (fy - berlin_px.1).powi(2)).sqrt();
            if d_berlin < 175.0 {
                let f = (1.0 - d_berlin / 175.0).powf(1.5);
                if is_land {
                    r += 78.0 * f;
                    g -= 12.0 * f;
                    b -= 10.0 * f;
                } else {
                    r += 26.0 * f;
                }
            }
            // Concentric radar threat rings around Berlin
            if (d_berlin - 65.0).abs() < 1.1 || (d_berlin - 130.0).abs() < 1.0 {
                r += 85.0;
                g += 15.0;
                b += 15.0;
            }

            // Allied staging base blue-cyan tactical halos (Ireland / Corsica / North Africa)
            for &(sx, sy) in &[ireland_px, corsica_px, tunis_px] {
                let d = ((fx - sx).powi(2) + (fy - sy).powi(2)).sqrt();
                if d < 58.0 {
                    let f = (1.0 - d / 58.0).powf(1.6);
                    g += 28.0 * f;
                    b += 46.0 * f;
                }
            }

            // Crisp illuminated cartography coastline
            if near_edge {
                if is_land {
                    r += 34.0;
                    g += 42.0;
                    b += 34.0;
                } else {
                    r += 16.0;
                    g += 32.0;
                    b += 40.0;
                }
            }

            // Lat/Lon military graticule grid lines (every 4° lon, 4° lat)
            let lon = LON_MIN + (fx / MAP_W as f32) * (LON_MAX - LON_MIN);
            let lat = LAT_MAX - (fy / MAP_H as f32) * (LAT_MAX - LAT_MIN);
            let on_lon = ((lon + 20.0) % 4.0).abs() < 0.045;
            let on_lat = ((lat + 20.0) % 4.0).abs() < 0.045;
            if on_lon || on_lat {
                r += 14.0;
                g += 20.0;
                b += 24.0;
            }

            // Vignette border frame
            let edge_x = (fx / MAP_W as f32).min(1.0 - fx / MAP_W as f32);
            let edge_y = (fy / MAP_H as f32).min(1.0 - fy / MAP_H as f32);
            let edge = edge_x.min(edge_y);
            if edge < 0.045 {
                let vig = (edge / 0.045).clamp(0.45, 1.0);
                r *= vig;
                g *= vig;
                b *= vig;
            }

            let o = idx * 4;
            rgba[o] = r.clamp(0.0, 255.0) as u8;
            rgba[o + 1] = g.clamp(0.0, 255.0) as u8;
            rgba[o + 2] = b.clamp(0.0, 255.0) as u8;
            rgba[o + 3] = 255;
        }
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
