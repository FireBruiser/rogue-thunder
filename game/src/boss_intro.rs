//! Camera-only intro. All aircraft stay at their normal briefing poses until combat starts.
use bevy::prelude::*;

use super::{AiControlled, P0State};
use crate::{
    ai::NameplateFont,
    aircraft::{Aircraft, AircraftSpec, PlayerControlled},
    camera::{ChaseCamera, NORMAL_FOV, angles_from_dir, chase_pose, orientation_from_angles},
    menu::GameMenu,
    roguelike::{RoguelikeRun, RunPhase},
    roguelike_ui::air_art::Stationery,
    ui_theme::{INK, PAPER, RED},
};

const SWITCH: f32 = 3.;
pub(crate) const END: f32 = 4.;
const MAX_STEP: f32 = 0.075;

fn ease(start: f32, end: f32, time: f32) -> f32 {
    let u = ((time - start) / (end - start)).clamp(0., 1.);
    u * u * (3. - 2. * u)
}

// The two camera positions can be kilometres apart. Hide the cut for a full
// frame even at the largest allowed time step.
fn fade(t: f32) -> f32 {
    let half = MAX_STEP * 0.5;
    let opening = 1. - ease(0., 0.30, t);
    let transition = ease(SWITCH - 0.38, SWITCH - half, t) - ease(SWITCH + half, SWITCH + 0.38, t);
    opening.max(transition)
}

fn camera_at(
    t: f32,
    player: &Transform,
    spec: &AircraftSpec,
    boss: &Transform,
    span: f32,
) -> (Transform, f32) {
    if t < SWITCH {
        let orbit = ease(-0.6, SWITCH + 0.25, t);
        let angle = 1.08 - 0.77 * orbit;
        let radius = span * (1.22 + 0.23 * orbit);
        let eye = Vec3::new(
            -angle.sin() * radius,
            span * (0.34 - 0.17 * orbit),
            -angle.cos() * radius,
        );
        let aim = Vec3::new(span * 0.12, -0.58, 0.);
        let view = Transform::from_translation(boss.translation + boss.rotation * eye)
            .looking_at(boss.translation + boss.rotation * aim, Vec3::Y);
        return (view, (32. + 3. * orbit).to_radians());
    }

    // Ease into the normal aim direction at the regular third-person distance.
    let (yaw, pitch) = angles_from_dir(player.rotation * Vec3::NEG_Z);
    let remaining = 1. - ease(SWITCH, END, t);
    let rotation = orientation_from_angles(yaw + 0.18 * remaining, pitch - 0.08 * remaining);
    (chase_pose(player, spec, rotation, 0., 0.), NORMAL_FOV)
}

#[derive(Component)]
pub(super) enum Framing {
    Bar,
    Title,
    Footer,
    Fade,
}

fn overlay(cmd: &mut Commands, model: &str, art: &Stationery, font: &NameplateFont) -> Entity {
    let size = (49. / model.chars().count() as f32).min(3.9);
    let width = (model.chars().count() as f32 * size * 0.50 + 11.).max(24.);
    let full = Node {
        position_type: PositionType::Absolute,
        width: percent(100.),
        height: percent(100.),
        ..default()
    };
    cmd.spawn((full.clone(), GlobalZIndex(21)))
        .with_children(|ui| {
            for bottom in [false, true] {
                ui.spawn((
                    Node {
                        top: if bottom { Val::Auto } else { px(0) },
                        bottom: if bottom { px(0) } else { Val::Auto },
                        height: vh(7.5),
                        ..full.clone()
                    },
                    BackgroundColor(Color::BLACK),
                    Framing::Bar,
                ));
            }
            ui.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    bottom: vh(11.5),
                    left: vw(-42.),
                    width: vw(width),
                    height: vw(7.1),
                    padding: UiRect::left(vw(6.5)),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                crate::roguelike_ui::poster::sprite(&art.brush, INK.with_alpha(0.94)),
                Framing::Title,
            ))
            .with_children(|plate| {
                plate.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: vw(4.9),
                        top: percent(18.),
                        height: percent(64.),
                        width: vw(0.48),
                        ..default()
                    },
                    BackgroundColor(RED),
                ));
                plate.spawn((
                    Text::new(model.to_owned()),
                    TextFont {
                        font: art.model.as_ref().unwrap_or(&font.source).clone(),
                        font_size: FontSize::Vw(size),
                        ..default()
                    },
                    TextColor(PAPER),
                    TextLayout::no_wrap(),
                ));
            });
            ui.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: vw(3.),
                    bottom: vh(2.4),
                    ..default()
                },
                crate::audio::bgm::boss_caption(),
                Framing::Footer,
            ));
            ui.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: vw(3.),
                    bottom: vh(2.4),
                    ..default()
                },
                Text::new(if font.supports_cjk {
                    "ENTER    跳过"
                } else {
                    "ENTER    SKIP"
                }),
                TextFont {
                    font: font.source.clone(),
                    font_size: FontSize::Vw(1.03),
                    ..default()
                },
                TextColor(PAPER),
                Framing::Footer,
            ));
            ui.spawn((full, BackgroundColor(Color::BLACK), Framing::Fade));
        })
        .id()
}

pub(super) struct Shot {
    elapsed: f32,
    paused: bool,
    overlay: Entity,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn animate(
    mut cmd: Commands,
    mut run: ResMut<RoguelikeRun>,
    state: Res<P0State>,
    menu: Res<GameMenu>,
    keys: Res<ButtonInput<KeyCode>>,
    clock: Res<Time<Real>>,
    cut: Option<Res<crate::roguelike_ui::BattleCut>>,
    font: Res<NameplateFont>,
    art: Res<Stationery>,
    players: Query<(&Transform, &Aircraft), (With<PlayerControlled>, Without<ChaseCamera>)>,
    bots: Query<(&Transform, &Aircraft), (With<AiControlled>, Without<ChaseCamera>)>,
    mut camera: Query<(&mut Transform, &mut Projection), With<ChaseCamera>>,
    mut framing: Query<(&Framing, &mut Node, Option<&mut BackgroundColor>)>,
    mut shot: Local<Option<Shot>>,
    mut audio: ResMut<crate::audio::AudioEventQueue>,
) {
    if run.phase != RunPhase::BossIntro {
        if let Some(old) = shot.take() {
            cmd.entity(old.overlay).despawn();
        }
        return;
    }
    // Its own opening matte is opaque. Spawn it inside the black interval
    // so it cannot obscure the map while the launch texture is captured.
    if run.pending_launch_encounter || cut.is_some_and(|c| c.map_visible) {
        return;
    }
    let (Ok((player, ac)), Some((boss, enemy)), Ok((mut cam, mut projection))) = (
        players.single(),
        state.bot_entity.and_then(|e| bots.get(e).ok()),
        camera.single_mut(),
    ) else {
        if let Some(old) = shot.take() {
            cmd.entity(old.overlay).despawn();
        }
        run.phase = RunPhase::InCombat;
        return;
    };
    let current = shot.get_or_insert_with(|| Shot {
        elapsed: 0.,
        paused: false,
        overlay: overlay(&mut cmd, &enemy.spec.name, &art, &font),
    });
    let previous = current.elapsed;
    if !menu.open {
        if !current.paused && keys.just_pressed(KeyCode::Enter) && current.elapsed > 0.25 {
            current.elapsed = END;
        } else {
            current.elapsed = (current.elapsed + clock.delta_secs().min(MAX_STEP)).min(END);
        }
    }
    current.paused = menu.open;
    let t = current.elapsed;
    if t < END {
        if (previous < 0.22 && t >= 0.22) || (previous < 2.35 && t >= 2.35) {
            audio.motion(crate::audio::Cue::Leaf);
        }
        if previous < SWITCH && t >= SWITCH {
            audio.motion(crate::audio::Cue::Reveal);
        }
    }
    let (view, fov) = camera_at(t, player, &ac.spec, boss, enemy.spec.wing_span);
    *cam = view;
    if let Projection::Perspective(lens) = &mut *projection {
        lens.fov = fov;
    }
    for (element, mut node, bg) in &mut framing {
        match element {
            Framing::Bar => node.height = vh(7.5 * (1. - ease(SWITCH + 0.14, END, t))),
            Framing::Title => {
                let slide = ease(0.22, 0.70, t) - ease(2.35, 2.78, t);
                node.left = vw(-42. + 40. * slide);
            }
            Framing::Footer => node.display = if t < SWITCH { Display::Flex } else { Display::None },
            Framing::Fade => {
                if let Some(mut bg) = bg {
                    bg.0 = Color::BLACK.with_alpha(fade(t));
                }
            }
        }
    }
    if current.elapsed >= END {
        cmd.entity(current.overlay).despawn();
        *shot = None;
        run.phase = RunPhase::InCombat;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roguelike::MAP_COLUMNS;

    #[test]
    fn cut_is_hidden_even_at_the_maximum_time_step() {
        assert_eq!(fade(SWITCH - MAX_STEP * 0.5), 1.);
        assert_eq!(fade(SWITCH + MAX_STEP * 0.5), 1.);
        assert_eq!(fade(1.), 0.);
        assert_eq!(fade(END), 0.);
    }

    #[test]
    fn boss_closeups_return_to_the_standard_chase_view() {
        let planes = openthunder::plane_config::default_planes();
        let lookup = |id: &str| {
            planes
                .iter()
                .find(|p| p.name == id)
                .map(AircraftSpec::from_config)
        };
        let player = lookup("P-51H-5-NA").unwrap();
        for (col, base, count) in [(4, 200, 4), (7, 220, 4), (MAP_COLUMNS - 1, 300, 5)] {
            for variant in base..base + count {
                let mut run = RoguelikeRun::new_campaign(true, player.name.clone(), 31, RunPhase::RouteMap);
                run.current_node = Some(run.map.columns[col - 1][0]);
                run.seen_variants = (base..base + count).filter(|&id| id != variant).collect();
                assert!(run.enter_map_node(run.reachable_nodes()[0]));
                run.launch_from_briefing();
                assert_eq!(run.phase, RunPhase::BossIntro);
                let enc = run.active_encounter.as_ref().unwrap();
                assert_eq!(enc.variant_id, variant);
                let boss = lookup(enc.enemies[0].plane_name).unwrap();
                for (alt, az) in [(0., -50.), (0.5, 0.), (1., 50.)] {
                    run.briefing.alt_frac = alt;
                    run.briefing.azimuth_deg = az;
                    let env = run.briefing.evaluate_encounter(&player, 0., &enc.enemies, lookup);
                    let lead = &env.enemies[0];
                    let p = Transform::from_translation(env.player_pos).with_rotation(env.player_rot);
                    let b = Transform::from_translation(lead.pos).with_rotation(lead.rot);
                    for t in [0., 1.5, SWITCH - 0.1] {
                        let (cam, fov) = camera_at(t, &p, &player, &b, boss.wing_span);
                        let local = cam.rotation.inverse() * (b.translation - cam.translation);
                        let half_height = -local.z * (fov * 0.5).tan();
                        assert!(local.y.abs() < half_height && local.x.abs() < half_height * 1.33);
                    }
                    let (yaw, pitch) = angles_from_dir(env.player_rot * Vec3::NEG_Z);
                    let chase = chase_pose(&p, &player, orientation_from_angles(yaw, pitch), 0., 0.);
                    let pivot = crate::camera::cockpit_pivot(&p, &player);
                    for t in [SWITCH, SWITCH + 0.5, END] {
                        let (cam, fov) = camera_at(t, &p, &player, &b, boss.wing_span);
                        assert_eq!(fov, NORMAL_FOV);
                        let delta = cam.translation.distance(pivot) - chase.translation.distance(pivot);
                        assert!(delta.abs() < 0.002);
                        if t == END {
                            assert_eq!(cam, chase);
                        }
                    }
                }
            }
        }
    }
}
