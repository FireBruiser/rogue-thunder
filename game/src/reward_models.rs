//! Reusable, locally built store meshes. Nose points along aircraft -Z.
use super::{Aircraft, Perk, PlayerControlled, pod_drop};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};

pub(super) struct StoreModels;
#[derive(Component)]
pub(super) struct Detached(pub Perk);
#[derive(Component)]
pub(super) struct Falling(pub Vec3, pub f32);
#[derive(Component)]
struct Mounted(Entity, Perk);
#[derive(Component)]
struct Glow(Entity);
#[derive(Resource)]
struct Parts {
    cube: Handle<Mesh>,
    tube: Handle<Mesh>,
    orb: Handle<Mesh>,
    flame: Handle<Mesh>,
    ember: Handle<StandardMaterial>,
    paint: [Handle<StandardMaterial>; 6],
}

impl Plugin for StoreModels {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, prepare)
            .add_systems(Update, sync.after(super::fly));
    }
}

fn prepare(
    mut cmd: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let colors = [
        (25, 43, 49),
        (232, 200, 144),
        (179, 41, 22),
        (89, 112, 113),
        (66, 246, 244),
        (255, 159, 40),
    ];
    cmd.insert_resource(Parts {
        cube: meshes.add(Cuboid::new(1., 1., 1.)),
        tube: meshes.add(Cylinder::new(1., 1.)),
        orb: meshes.add(Sphere::new(1.)),
        flame: meshes.add(Cone::new(1., 1.)),
        ember: mats.add(StandardMaterial {
            base_color: Color::srgb_u8(240, 58, 19),
            emissive: LinearRgba::rgb(1.8, 0.08, 0.01),
            unlit: true,
            ..default()
        }),
        paint: colors.map(|(r, g, b)| {
            let base = Color::srgb_u8(r, g, b);
            mats.add(StandardMaterial {
                base_color: base,
                metallic: 0.32,
                perceptual_roughness: 0.48,
                emissive: if b > 200 || g == 159 {
                    LinearRgba::from(base) * 3.
                } else {
                    LinearRgba::BLACK
                },
                ..default()
            })
        }),
    });
}

struct Builder<'a, 'b> {
    parent: &'a mut ChildSpawnerCommands<'b>,
    parts: &'a Parts,
}
impl Builder<'_, '_> {
    fn mesh(&mut self, m: &Handle<Mesh>, color: usize, tf: Transform) {
        self.parent.spawn((
            Mesh3d(m.clone()),
            MeshMaterial3d(self.parts.paint[color].clone()),
            tf,
        ));
    }
    fn tube(&mut self, z: f32, r: f32, len: f32, color: usize) {
        self.mesh(
            &self.parts.tube,
            color,
            Transform::from_xyz(0., 0., z)
                .with_scale(Vec3::new(r, len, r))
                .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
        );
    }
    fn tip(&mut self, z: f32, r: f32, len: f32, color: usize) {
        self.mesh(
            &self.parts.orb,
            color,
            Transform::from_xyz(0., 0., z).with_scale(Vec3::new(r, r, len)),
        );
    }
    fn blade(&mut self, angle: f32, r: f32, z: f32, scale: Vec3, color: usize) {
        let rotation = Quat::from_rotation_z(angle);
        self.mesh(
            &self.parts.cube,
            color,
            Transform::from_translation(rotation * Vec3::new(0., r, z))
                .with_scale(scale)
                .with_rotation(rotation),
        );
    }
    fn draw(&mut self, kind: Perk, holder: Option<(Entity, f32)>) {
        if let Some((_, drop)) = holder {
            self.blade(0., drop * 0.42, 0., Vec3::new(0.16, drop * 0.84, 0.86), 3);
        }
        match kind {
            Perk::Booster => {
                self.tube(0., 0.36, 2.2, 3);
                for (z, c) in [(-1.06, 1), (-0.76, 2), (0.25, 1), (0.87, 0)] {
                    self.tube(z, 0.373, 0.17, c);
                }
                self.tube(-1.16, 0.305, 0.07, 0);
                for k in 0..12 {
                    self.blade(
                        TAU * k as f32 / 12.,
                        0.16,
                        -1.20,
                        Vec3::new(0.025, 0.25, 0.04),
                        3,
                    );
                }
                self.tip(-1.19, 0.105, 0.2, 1);
                self.tube(1.19, 0.29, 0.27, 0);
                self.tube(1.34, 0.21, 0.06, 5);
            }
            Perk::Shield => {
                self.tube(0., 0.34, 1.76, 0);
                self.tip(0., 0.29, 1.11, 4);
                for k in -2..=2 {
                    let z = k as f32 * 0.37;
                    self.tube(z, 0.395, 0.25, 3);
                    self.tube(z, 0.404, 0.075, 4);
                }
                for k in 0..6 {
                    self.blade(
                        TAU * k as f32 / 6.,
                        0.405,
                        0.,
                        Vec3::new(0.09, 0.08, 1.82),
                        1,
                    );
                }
            }
            Perk::Missile => {
                self.tube(0., 0.105, 2.78, 1);
                self.tip(-1.4, 0.105, 0.22, 0);
                for z in [-0.86, 0.58, 1.29] {
                    self.tube(z, 0.109, 0.08, 2);
                }
                for k in 0..4 {
                    let angle = FRAC_PI_2 * (0.5 + k as f32);
                    self.blade(angle, 0.19, -1.03, Vec3::new(0.025, 0.24, 0.24), 3);
                    self.blade(angle, 0.25, 1.1, Vec3::new(0.03, 0.38, 0.5), 1);
                    self.blade(angle, 0.43, 1.15, Vec3::new(0.04, 0.05, 0.4), 2);
                }
                self.tube(1.4, 0.086, 0.04, if holder.is_some() { 0 } else { 5 });
            }
            Perk::Magic => {
                self.tip(0.06, 0.34, 1.24, 3);
                self.tube(-0.32, 0.343, 1.08, 2);
                self.tube(-0.85, 0.35, 0.12, 1);
                self.tube(-0.93, 0.32, 0.06, 0);
                for k in 0..4 {
                    let angle = FRAC_PI_2 * (0.5 + k as f32);
                    self.blade(angle, 0.16, -1.21, Vec3::new(0.086, 0.086, 0.68), 0);
                    self.blade(angle, 0.16, -1.47, Vec3::new(0.105, 0.105, 0.06), 1);
                }
            }
            Perk::Turret => {
                // Ventral ball turret with twin rear-facing (+Z) .50 cal barrels!
                self.tip(0.0, 0.42, 0.44, 3);
                self.tube(0.0, 0.44, 0.12, 1);
                self.tip(0.08, 0.36, 0.36, 0);
                for side in [-0.14, 0.14] {
                    self.mesh(
                        &self.parts.tube,
                        0,
                        Transform::from_xyz(side, -0.06, 0.72)
                            .with_scale(Vec3::new(0.055, 1.05, 0.055))
                            .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                    );
                    self.mesh(
                        &self.parts.tube,
                        5,
                        Transform::from_xyz(side, -0.06, 1.26)
                            .with_scale(Vec3::new(0.072, 0.08, 0.072))
                            .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                    );
                }
            }
            Perk::Rockets => {
                // Multi-tube honeycomb cylindrical rocket launcher pod with red warhead noses!
                self.tube(0.0, 0.39, 1.75, 3);
                self.tube(-0.78, 0.405, 0.14, 2);
                self.tube(0.76, 0.405, 0.14, 1);
                self.tube(-0.88, 0.36, 0.06, 0);
                for k in 0..6 {
                    let ang = TAU * k as f32 / 6.0;
                    let (s, c) = ang.sin_cos();
                    self.mesh(
                        &self.parts.orb,
                        2,
                        Transform::from_xyz(c * 0.21, s * 0.21, -0.96)
                            .with_scale(Vec3::new(0.085, 0.085, 0.16)),
                    );
                }
                self.tip(-0.98, 0.09, 0.16, 1);
            }
            Perk::Chaff => {
                // Sleek streamlined silver-steel countermeasure dispenser pod with flare vents
                self.tube(0.0, 0.24, 1.55, 3);
                self.tip(-0.78, 0.24, 0.36, 1);
                self.tip(0.78, 0.24, 0.30, 0);
                for z in [-0.28, 0.05, 0.38] {
                    self.mesh(
                        &self.parts.cube,
                        5,
                        Transform::from_xyz(0.0, -0.22, z).with_scale(Vec3::new(0.26, 0.07, 0.18)),
                    );
                }
            }
            Perk::NanoRepair => {
                // Steel-and-crimson emergency repair canister with glowing cyan energy ring!
                self.tube(0.0, 0.33, 1.52, 3);
                self.tube(-0.56, 0.35, 0.28, 2);
                self.tube(0.56, 0.35, 0.28, 2);
                self.tube(0.0, 0.36, 0.18, 4);
                self.tip(-0.78, 0.31, 0.24, 4);
                self.tip(0.78, 0.31, 0.24, 0);
                for k in 0..4 {
                    let ang = FRAC_PI_2 * k as f32;
                    self.blade(ang, 0.35, 0.0, Vec3::new(0.06, 0.06, 1.35), 1);
                }
            }
            _ => {}
        }
        if let Some((entity, _)) = holder
            && matches!(kind, Perk::Booster | Perk::Shield)
        {
            if kind == Perk::Booster {
                // A bright core with offset, tapered tongues, like the illustrated exhaust.
                for (x, y, r, len) in [
                    (0., 0., 0.2, 2.45),
                    (0.12, 0.05, 0.115, 1.5),
                    (-0.1, 0.09, 0.11, 1.13),
                    (-0.08, -0.11, 0.11, 1.85),
                    (0.1, -0.09, 0.1, 1.03),
                ] {
                    let mat = if x == 0. {
                        self.parts.paint[5].clone()
                    } else {
                        self.parts.ember.clone()
                    };
                    self.parent.spawn((
                        Glow(entity),
                        Mesh3d(self.parts.flame.clone()),
                        MeshMaterial3d(mat),
                        Transform::from_xyz(x, y, 1.32 + 0.5 * len)
                            .with_scale(Vec3::new(r, len, r))
                            .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                        Visibility::Hidden,
                    ));
                }
            } else {
                self.parent.spawn((
                    Glow(entity),
                    Mesh3d(self.parts.orb.clone()),
                    MeshMaterial3d(self.parts.paint[4].clone()),
                    Transform::from_scale(Vec3::new(0.46, 0.46, 1.17)),
                    Visibility::Hidden,
                ));
            }
        }
    }
}

fn sync(
    mut cmd: Commands,
    parts: Res<Parts>,
    time: Res<Time>,
    run: Res<super::RoguelikeRun>,
    player: Query<(Entity, &Aircraft), With<PlayerControlled>>,
    mounts: Query<(Entity, &Mounted)>,
    detached: Query<(Entity, &Detached), Added<Detached>>,
    mut dropped: Query<(Entity, &mut Falling, &mut Transform)>,
    mut lights: Query<(&Glow, &mut Visibility)>,
) {
    for (e, Detached(kind)) in &detached {
        cmd.entity(e).with_children(|parent| {
            Builder {
                parent,
                parts: &parts,
            }
            .draw(*kind, None)
        });
    }
    for (e, mut v, mut tf) in &mut dropped {
        v.0.y -= 9.81 * time.delta_secs();
        tf.translation += v.0 * time.delta_secs();
        tf.rotate_local_x(-time.delta_secs() * 1.35);
        v.1 -= time.delta_secs();
        if v.1 <= 0. {
            cmd.entity(e).despawn();
        }
    }
    for (e, ac) in &player {
        let kind = if run.active && run.is_hangar_camera() {
            run.active_aircraft().loadout.pod.map(|s| s.perk)
        } else {
            ac.kit.kind()
        };
        let mut present = false;
        for (m, Mounted(plane, pod)) in &mounts {
            if *plane == e {
                if Some(*pod) == kind {
                    present = true;
                } else {
                    cmd.entity(m).despawn();
                }
            }
        }
        if let Some(store) = kind
            && !present
        {
            let drop = pod_drop(&ac.spec);
            cmd.spawn((
                Mounted(e, store),
                ChildOf(e),
                Transform::from_xyz(0., -drop, 0.),
                Visibility::default(),
            ))
            .with_children(|parent| {
                Builder {
                    parent,
                    parts: &parts,
                }
                .draw(store, Some((e, drop)))
            });
        }
    }
    for (Glow(owner), mut vis) in &mut lights {
        *vis = if player.get(*owner).is_ok_and(|(_, ac)| ac.kit.running) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}
