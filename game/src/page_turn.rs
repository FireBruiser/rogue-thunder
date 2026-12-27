//! Transitions are keyed to visible pages, not to individual UI rebuilds.
//! Every screen uses the same one-shot GPU copy as the reward animation.
use super::*;
use bevy::{
    camera::Hdr,
    ui::{DefaultUiCamera, FocusPolicy},
};
use reward_tear::{Capture, TornPaper};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    Flight,
    Pause,
    Aircraft,
    Airfields(usize),
    Campaign(RunPhase),
    Guide(usize),
    Tree(usize),
    Tab(u8, usize),
    Rack,
}

impl Page {
    fn current(
        run: &RoguelikeRun,
        overlay: &OverlayState,
        menu: &GameMenu,
        maps: Option<&crate::wt_maps::WtMapManager>,
        aircraft: bool,
    ) -> Self {
        if let Some(m) = maps.filter(|m| m.picker_open) {
            return Self::Airfields(m.picker_page);
        }
        if menu.open {
            return Self::Pause;
        }
        if aircraft {
            return Self::Aircraft;
        }
        if !run.active || matches!(run.phase, RunPhase::InCombat | RunPhase::BossIntro) {
            return Self::Flight;
        }
        if overlay.open {
            return Self::Tree(overlay.tree_era);
        }
        if let Some(i) = overlay.book {
            return Self::Guide(i / 12);
        }
        let page = overlay.cursor / campaign::PAGE;
        match overlay.panel {
            Some(Panel::Fleet(FleetMode::Rack(_))) => Self::Rack,
            Some(Panel::Fleet(_)) => Self::Tab(0, 0),
            Some(Panel::Rewards) => Self::Tab(1, page),
            Some(Panel::Map) => Self::Tab(2, 0),
            Some(Panel::Gold) => Self::Tab(3, page),
            None => Self::Campaign(run.phase),
        }
    }

    fn motion(self, next: Self) -> Option<Motion> {
        use Page::*;
        if self == next {
            return None;
        }
        let motion = match (self, next) {
            (Campaign(RunPhase::Briefing), Flight) => Motion::Launch,
            (_, Flight) => return None,
            (
                Flight,
                Campaign(
                    RunPhase::PostCombatReward
                    | RunPhase::RunVictory
                    | RunPhase::RunDefeat
                    | RunPhase::DeathReplay,
                ),
            ) => Motion::Withdraw,
            (Flight, _) => Motion::Reveal,
            (Guide(a), Guide(b)) | (Tree(a), Tree(b)) | (Airfields(a), Airfields(b)) => {
                Motion::Leaf(b > a)
            }
            (Tab(a, i), Tab(b, j)) => Motion::Leaf((b, j) > (a, i)),
            (Tab(..), Rack | Airfields(_)) => Motion::Leaf(true),
            (Rack | Airfields(_), Tab(..)) => Motion::Leaf(false),
            (_, Tab(..) | Rack) => Motion::Panel(true),
            (Tab(..) | Rack, _) => Motion::Panel(false),
            (Campaign(from), Campaign(to)) => Motion::Board(
                to != RunPhase::Hangar
                    && !(to == RunPhase::RouteMap
                        && matches!(
                            from,
                            RunPhase::Briefing
                                | RunPhase::BlackMarket
                                | RunPhase::RepairHangar
                                | RunPhase::RandomEvent
                        )),
            ),
            (_, Campaign(_) | Pause) => Motion::Board(false),
            _ => Motion::Board(true),
        };
        Some(motion)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Motion {
    Board(bool),
    Panel(bool),
    Leaf(bool),
    Reveal,
    Launch,
    Withdraw,
}

impl Motion {
    // The second and third components select the shader pass and direction.
    fn parameters(self) -> (f32, Vec4) {
        let (duration, style, forward) = match self {
            Self::Board(f) => (LAND + RATTLE, 1., f),
            Self::Panel(f) => (0.245, 2., f),
            Self::Leaf(f) => (0.205, 3., f),
            Self::Reveal => (0.19, 4., true),
            Self::Launch => (0.74, 5., true),
            Self::Withdraw => (0.68, 6., true),
        };
        (
            duration,
            Vec4::new(-1., style, if forward { 1. } else { -1. }, 0.),
        )
    }
}

const LAND: f32 = 0.53;
const RATTLE: f32 = 0.16;

// Flight is held under the map, while the real chase camera moves during
// withdrawal. Switch to the debrief only inside the opaque interval.
#[derive(Resource, Default)]
pub(crate) struct BattleCut {
    pub(crate) launching: bool,
    pub(crate) map_visible: bool,
    pub(crate) pullback: Option<f32>,
    covered: bool,
}

impl BattleCut {
    fn advance(&mut self, motion: Motion, prev: f32, t: f32) {
        self.covered = motion == Motion::Withdraw && t < 0.79;
        match motion {
            Motion::Launch => {
                self.map_visible = t < 0.50;
                self.launching = t < 0.84;
            }
            Motion::Withdraw if t < 0.50 => {
                let distance = |u: f32| 92. * (u / 0.50).powi(2);
                self.pullback = Some(distance(t) - distance(prev));
            }
            _ => {}
        }
    }
}

#[derive(PartialEq, Eq)]
enum Stage {
    Layout,
    CaptureBack,
    Playing,
}

#[derive(Component)]
pub(super) struct Turn {
    motion: Motion,
    duration: f32,
    age: f32,
    stage: Stage,
}

pub(super) fn input_ready(cut: Res<BattleCut>) -> bool {
    !cut.covered
}

pub(super) fn show_page(cut: Res<BattleCut>) -> bool {
    cut.pullback.is_none()
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct View<'w, 's> {
    ui: DefaultUiCamera<'w, 's>,
    cameras: Query<'w, 's, (&'static Camera, Has<Hdr>)>,
    dialogs: Query<'w, 's, &'static mut Visibility, With<Dialog>>,
    plot: Query<
        'w,
        's,
        (
            &'static UiGlobalTransform,
            &'static ComputedNode,
            &'static ops::briefing_chart::LaunchPoint,
        ),
    >,
    cut: ResMut<'w, BattleCut>,
}

impl View<'_, '_> {
    fn target(&self) -> Option<(Entity, UVec2, bool)> {
        let camera = self.ui.get()?;
        let (cam, hdr) = self.cameras.get(camera).ok()?;
        let size = cam
            .physical_viewport_size()
            .filter(|s| s.min_element() > 0)?;
        Some((camera, size, hdr))
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time<Real>>,
    run: Res<RoguelikeRun>,
    old: Res<RenderedStamp>,
    overlay: Res<OverlayState>,
    menu: Res<GameMenu>,
    maps: Option<Res<crate::wt_maps::WtMapManager>>,
    spawn: Option<Res<crate::spawn_menu::SpawnState>>,
    mut view: View,
    mut capture: ResMut<Capture>,
    mut images: ResMut<Assets<Image>>,
    mut sheets: ResMut<Assets<TornPaper>>,
    mut turns: Query<(Entity, &mut Turn, &MaterialNode<TornPaper>)>,
    mut previous: Local<Option<Page>>,
    mut audio: ResMut<AudioEventQueue>,
) {
    let page = Page::current(
        &run,
        &overlay,
        &menu,
        maps.as_deref(),
        spawn.is_some_and(|s| s.choosing),
    );
    let motion = previous.replace(page).and_then(|from| from.motion(page));
    // Successful purchases made in the hangar tear off the item from the
    // returning shop on the next frame. Never stack that effect with a wipe.
    let installing = matches!(old.panel, Some(Panel::Fleet(FleetMode::Purchase(_))))
        && old.acquisitions < run.inventory.history.len();
    *view.cut = BattleCut::default();
    let interrupt = capture.requested() || installing || overlay.confirm.is_some();
    for (entity, mut turn, material) in &mut turns {
        let battle = matches!(turn.motion, Motion::Launch | Motion::Withdraw);
        let input = !battle
            && turn.age > 0.
            && (run.pending_reward != old.pending_reward
                || overlay.cursor != old.cursor
                || run.selected_node != old.selected_node
                || run.player_plane != old.plane);
        // Never bake an interrupted turn into another one. The destination
        // already exists under the sheet and can be read immediately.
        if interrupt || input || motion.is_some() || (page == Page::Flight && !battle) {
            commands.entity(entity).despawn();
            continue;
        }
        let Some(mut sheet) = sheets.get_mut(&material.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        if turn.stage == Stage::Layout {
            // Let first-frame glyphs and the selected brush layers reach
            // the renderer before exposing this side of the board.
            sheet.progress(0.);
            turn.stage = Stage::CaptureBack;
            continue;
        }
        if turn.stage == Stage::CaptureBack {
            if let Some((camera, size, hdr)) = view.target() {
                sheet.capture_back(&mut capture, &mut images, camera, size, hdr);
                sheet.progress(-1.);
                turn.stage = Stage::Playing;
            } else {
                commands.entity(entity).despawn();
            }
            continue;
        }
        let prev = turn.age;
        turn.age += time.delta_secs().min(0.055);
        let t = turn.age / turn.duration;
        view.cut.advance(turn.motion, prev / turn.duration, t);
        if matches!(turn.motion, Motion::Board(_)) && prev < LAND && turn.age >= LAND {
            // Always present the first impulse, even below 30 FPS.
            turn.age = LAND;
            audio.motion(Cue::Land);
        }
        if battle && prev < turn.duration * 0.59 && t >= 0.59 {
            audio.motion(Cue::Reveal);
        }
        if turn.age >= turn.duration {
            commands.entity(entity).despawn();
        } else if matches!(turn.motion, Motion::Board(_)) {
            sheet.progress(turn.age / LAND);
        } else {
            sheet.progress(t);
        }
    }
    let Some(motion) = motion else { return };
    if interrupt {
        return;
    }
    let (duration, mut clock) = motion.parameters();
    let mut focus = Vec2::splat(0.5);
    let texture = if matches!(motion, Motion::Reveal | Motion::Withdraw) {
        clock.x = 0.;
        Handle::default()
    } else {
        let Some((camera, size, hdr)) = view.target() else {
            return;
        };
        if motion == Motion::Launch {
            if let Ok((plot, node, point)) = view.plot.single() {
                let position = (point.0 - 0.5) * node.size();
                focus = plot.transform_point2(position) / size.as_vec2();
            }
            // The damage confirmation isn't part of the briefing chart.
            for mut dialog in &mut view.dialogs {
                *dialog = Visibility::Hidden;
            }
        }
        capture.request(&mut images, camera, size, hdr)
    };
    audio.motion(match motion {
        Motion::Board(_) => Cue::Flip,
        Motion::Panel(_) | Motion::Reveal => Cue::Paper,
        Motion::Leaf(_) => Cue::Leaf,
        Motion::Launch => Cue::Launch,
        Motion::Withdraw => Cue::Withdraw,
    });
    view.cut.advance(motion, 0., 0.);
    commands.spawn((
        poster::at(0., 0., 100., 100.),
        GlobalZIndex(115),
        FocusPolicy::Pass,
        MaterialNode(sheets.add(TornPaper::transition(texture, clock, focus))),
        Turn {
            motion,
            duration,
            age: 0.,
            stage: if matches!(motion, Motion::Board(_)) {
                Stage::Layout
            } else {
                Stage::Playing
            },
        },
    ));
}

// Restore the exact authored translation even if a second page interrupts
// the bounce. Stagger neighbouring buttons slightly and leave headings still.
pub(super) fn rattle(
    turns: Query<&Turn>,
    mut buttons: Query<(Entity, &mut UiTransform), With<Button>>,
    mut offsets: Local<Vec<(Entity, Val2)>>,
) {
    for (entity, pos) in offsets.drain(..) {
        if let Ok((_, mut tf)) = buttons.get_mut(entity) {
            tf.translation = pos;
        }
    }
    let Some(turn) = turns
        .iter()
        .find(|t| matches!(t.motion, Motion::Board(_)) && t.age >= LAND)
    else {
        return;
    };
    for (entity, mut tf) in &mut buttons {
        let phase = (entity.index_u32() % 7) as f32 / 6.;
        let t = ((turn.age - LAND - phase * 0.016) / (RATTLE - 0.016)).clamp(0., 1.);
        let amplitude = (1. - t).powi(2);
        let x = (phase - 0.5) * 0.74 * amplitude * (t * 17.).cos();
        let y = 0.98 * amplitude * (t * 14. + 0.55 * phase).cos();
        offsets.push((entity, tf.translation));
        tf.translation = Val2::new(vh(x), vh(y));
    }
}

#[derive(Component, Default)]
pub(super) struct Dialog(f32);

// Let small confirmations settle in place, without covering the page with ink.
pub(super) fn dialogs(
    time: Res<Time<Real>>,
    mut audio: ResMut<AudioEventQueue>,
    mut dialogs: Query<(&mut Dialog, &mut UiTransform, &mut BackgroundColor)>,
) {
    for (mut dialog, mut transform, mut bg) in &mut dialogs {
        if dialog.is_added() {
            audio.motion(Cue::Dialog);
        }
        if dialog.0 >= 1. {
            continue;
        }
        dialog.0 = (dialog.0 + time.delta_secs().min(0.04) / 0.16).min(1.);
        let left = (1. - dialog.0).powi(3);
        transform.scale = Vec2::splat(1. + left * 0.06);
        bg.0 = BG_OVERLAY_LIGHT.with_alpha(BG_OVERLAY_LIGHT.alpha() * (1. - left));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Page::*;

    #[test]
    fn backtracking_reverses_the_motion() {
        let map = Campaign(RunPhase::RouteMap);
        let briefing = Campaign(RunPhase::Briefing);
        assert_eq!(map.motion(briefing), Some(Motion::Board(true)));
        assert_eq!(briefing.motion(map), Some(Motion::Board(false)));
        assert_eq!(map.motion(Tab(0, 0)), Some(Motion::Panel(true)));
        assert_eq!(Tab(0, 0).motion(map), Some(Motion::Panel(false)));
        assert_eq!(Tab(0, 0).motion(Tab(3, 0)), Some(Motion::Leaf(true)));
        assert_eq!(Tab(3, 0).motion(Tab(0, 0)), Some(Motion::Leaf(false)));
    }

    #[test]
    fn battle_cuts_are_reserved_for_sorties_and_outcomes() {
        assert_eq!(
            Campaign(RunPhase::Briefing).motion(Flight),
            Some(Motion::Launch)
        );
        for result in [
            RunPhase::PostCombatReward,
            RunPhase::RunVictory,
            RunPhase::RunDefeat,
            RunPhase::DeathReplay,
        ] {
            assert_eq!(Flight.motion(Campaign(result)), Some(Motion::Withdraw));
        }
        let mut cut = BattleCut::default();
        cut.advance(Motion::Launch, 0., 0.);
        assert!(cut.map_visible && cut.launching);
        cut.advance(Motion::Launch, 0.48, 0.52);
        assert!(!cut.map_visible && cut.launching);
        cut.advance(Motion::Launch, 0.90, 0.95);
        assert!(!cut.map_visible && !cut.launching);
        assert_eq!(Flight.motion(Flight), None);
        assert_eq!(Flight.motion(Pause), Some(Motion::Reveal));
        assert_eq!(Pause.motion(Flight), None);
    }

    #[test]
    fn pullback_is_frame_rate_independent_and_switches_during_black() {
        for steps in [16, 32, 120] {
            let mut distance = 0.;
            for i in 1..=steps {
                let mut cut = BattleCut::default();
                let t = i as f32 / steps as f32;
                cut.advance(Motion::Withdraw, (i - 1) as f32 / steps as f32, t);
                if t < 0.50 {
                    distance += cut.pullback.unwrap();
                } else {
                    assert!(cut.pullback.is_none());
                }
                assert_eq!(cut.covered, t < 0.79);
                if i * 4 == steps {
                    assert!((distance - 23.).abs() < 0.001);
                }
            }
        }
    }

    #[test]
    fn selection_and_flight_have_no_covering_animation() {
        for p in [
            Campaign(RunPhase::Hangar),
            Campaign(RunPhase::OpeningEvent),
            Guide(0),
            Tree(2),
            Rack,
            Tab(1, 0),
        ] {
            assert_eq!(p.motion(p), None);
            assert_eq!(p.motion(Flight), None);
        }
    }
}
