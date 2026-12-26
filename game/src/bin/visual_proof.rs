#![allow(dead_code)]
//! ROGUE THUNDER 肉鸽雷霆 — a War Thunder "Air Realistic Battle"-style flight prototype.
//!
//! A small flight prototype: several aircraft, a simple map, a physical flight
//! model with stalls, and a per-section damage model. There is no combat yet.
//!
//! Run with `cargo run --release` (or `cargo run`).

#[path = "../ai.rs"]
mod ai;
#[path = "../ai_arena.rs"]
mod ai_arena;
#[path = "../aircraft.rs"]
mod aircraft;
#[path = "../audio.rs"]
mod audio;
#[path = "../camera.rs"]
mod camera;
#[path = "../combat.rs"]
mod combat;
#[path = "../crosshair.rs"]
mod crosshair;
#[path = "../damage.rs"]
mod damage;
#[path = "../death_replay.rs"]
mod death_replay;
#[path = "../europe_briefing.rs"]
mod europe_briefing;
#[path = "../flight.rs"]
mod flight;
#[path = "../hud.rs"]
mod hud;
#[path = "../lithograph.rs"]
mod lithograph;
#[path = "../match_client.rs"]
mod match_client;
#[path = "../menu.rs"]
mod menu;
#[path = "../models.rs"]
mod models;
#[path = "../net.rs"]
mod net;
#[path = "../p0_probe.rs"]
mod p0_probe;
#[path = "../pilot.rs"]
mod pilot;
#[path = "../pilot_assist.rs"]
mod pilot_assist;
#[path = "../roguelike.rs"]
mod roguelike;
#[path = "../roguelike_ui.rs"]
mod roguelike_ui;
#[path = "../spawn_menu.rs"]
mod spawn_menu;
#[path = "../spotting.rs"]
mod spotting;
#[path = "../targets.rs"]
mod targets;
#[path = "../ui_theme.rs"]
mod ui_theme;
#[path = "../vfx.rs"]
mod vfx;
#[path = "../world.rs"]
mod world;
#[path = "../wt_aircraft_anim.rs"]
mod wt_aircraft_anim;
#[path = "../wt_assets.rs"]
mod wt_assets;
#[path = "../wt_audio.rs"]
mod wt_audio;
#[path = "../wt_lighting.rs"]
mod wt_lighting;
#[path = "../wt_map_ui.rs"]
mod wt_map_ui;
#[path = "../wt_maps.rs"]
mod wt_maps;
#[path = "../wt_vfx.rs"]
mod wt_vfx;
#[path = "../wt_weather.rs"]
mod wt_weather;

use bevy::light::DirectionalLightShadowMap;
use bevy::prelude::*;
use bevy::window::WindowMode;

use openthunder::settings::Settings;

fn main() {
    if std::env::args()
        .any(|arg| arg == "--train-ai" || arg == "--train-all" || arg == "--sim-campaign")
    {
        ai_arena::run_cli_training();
        return;
    }
    p0_probe::init_clock();
    // Window mode comes from the launcher's setting (fullscreen by default).
    let settings = Settings::load_or_create();
    let mode = if p0_probe::windowed_requested() {
        WindowMode::Windowed
    } else if settings.fullscreen {
        WindowMode::BorderlessFullscreen(MonitorSelection::Primary)
    } else {
        WindowMode::Windowed
    };

    let mut app = App::new();
    #[cfg(feature = "dlss")]
    app.insert_resource(bevy::anti_alias::dlss::DlssProjectId(
        bevy::asset::uuid::uuid!("a73b81f0-4c9a-41b2-9a3e-6c0e442f1945"),
    ));
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: if p0_probe::enabled() {
                        "ROGUE THUNDER 肉鸽雷霆 - P0".to_string()
                    } else {
                        "ROGUE THUNDER 肉鸽雷霆".to_string()
                    },
                    resolution: size().into(),
                    mode,
                    ..default()
                }),
                ..default()
            })
            .disable::<bevy::winit::WinitPlugin>(),
    )
    .add_plugins(bevy::app::ScheduleRunnerPlugin::run_loop(
        std::time::Duration::from_millis(5),
    ))
    // Physically-calibrated sky ambient fill complementing Bevy 0.19 Atmosphere + IBL,
    // plus crisp 4096x4096 4-cascade War Thunder shadow maps.
    .insert_resource(ClearColor(Color::srgb(0.42, 0.64, 0.88)))
    .insert_resource(DirectionalLightShadowMap { size: 4096 })
    .insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.68, 0.80, 0.98),
        brightness: 1200.0,
        ..default()
    })
    .add_plugins((
        world::WorldPlugin,
        aircraft::AircraftPlugin,
        flight::FlightPlugin,
        camera::ChaseCameraPlugin,
        damage::DamagePlugin,
        hud::HudPlugin,
        menu::GameMenuPlugin,
        net::NetPlugin,
        combat::CombatPlugin,
        spawn_menu::SpawnMenuPlugin,
        crosshair::CrosshairPlugin,
        pilot::PilotPlugin,
        match_client::MatchClientPlugin,
        spotting::SpottingPlugin,
        targets::TargetsPlugin,
    ))
    .add_plugins(lithograph::LithographPlugin)
    .add_plugins(vfx::VfxPlugin)
    .init_resource::<audio::AudioEventQueue>()
    .add_plugins(ai::FighterAiPlugin)
    .add_plugins(pilot_assist::PilotAssistPlugin)
    .add_plugins(roguelike::RoguelikePlugin)
    .add_plugins(europe_briefing::EuropeBriefingPlugin)
    .add_plugins(death_replay::DeathReplayPlugin)
    .add_plugins(roguelike_ui::RoguelikeUiPlugin)
    .add_plugins(p0_probe::P0Plugin)
    .add_plugins(models::ModelsPlugin)
    .add_plugins((
        wt_assets::WtAssetsPlugin,
        wt_maps::WtMapsPlugin,
        wt_map_ui::WtMapUiPlugin,
        wt_vfx::WtVfxPlugin,
        wt_lighting::WtLightingPlugin,
        wt_weather::WtWeatherPlugin,
    ))
    .add_systems(
        PreUpdate,
        (
            test_keys
                .after(bevy::input::InputSystems)
                .before(bevy::ui::UiSystems::Focus),
            restore_camera.after(bevy::ui::UiSystems::Focus),
        ),
    )
    .add_systems(PostStartup, setup_review)
    .add_systems(
        PostUpdate,
        review_flight_camera
            .before(TransformSystems::Propagate)
            .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .run_if(|| std::env::args().any(|s| s == "--render")),
    )
    .add_systems(
        PostUpdate,
        review_effects
            .before(vfx::EffectsSet)
            .run_if(|| std::env::args().any(|s| s == "--fx")),
    )
    .add_systems(First, audit_ui)
    .run();
}

use bevy::camera::RenderTarget;
use bevy::render::{
    render_resource::{TextureFormat, TextureUsages},
    view::screenshot::{Screenshot, save_to_disk},
};
use roguelike::RoguelikeRun;
use roguelike_ui::air_art as pages;
#[derive(Resource)]
struct ReviewTarget(Handle<Image>);
fn size() -> (u32, u32) {
    if std::env::args().any(|s| s == "--hd") {
        (1920, 1080)
    } else {
        (1280, 720)
    }
}
fn setup_review(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    cameras: Query<Entity, With<Camera3d>>,
) {
    let (w, h) = size();
    let mut tex = Image::new_target_texture(w, h, TextureFormat::Rgba8UnormSrgb, None);
    tex.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let handle = images.add(tex);
    for e in &cameras {
        commands
            .entity(e)
            .insert((RenderTarget::from(handle.clone()), IsDefaultUiCamera));
    }
    commands.insert_resource(ReviewTarget(handle));
}
fn restore_camera(target: Res<ReviewTarget>, mut q: Query<&mut RenderTarget, With<Camera3d>>) {
    for mut r in &mut q {
        *r = RenderTarget::from(target.0.clone());
    }
}
// --combat --render includes a side view, a high bank and the live AA/weather controls.
fn review_flight_camera(
    mut frame: Local<u32>,
    mut camera: Query<&mut Transform, With<camera::ChaseCamera>>,
    plane: Query<&Transform, (With<aircraft::PlayerControlled>, Without<camera::ChaseCamera>)>,
    mut roots: Query<(Entity, &mut Visibility), (With<Node>, Without<ChildOf>)>,
    mut saved: Local<Vec<(Entity, Visibility)>>,
) {
    *frame += 1;
    // Keep the reticle and hit toast out of the two close-up material studies.
    if *frame == 554 {
        for (entity, mut visibility) in &mut roots {
            saved.push((entity, *visibility));
            *visibility = Visibility::Hidden;
        }
    } else if *frame == 592 {
        for (entity, visibility) in saved.drain(..) {
            if let Ok((_, mut current)) = roots.get_mut(entity) {
                *current = visibility;
            }
        }
    }
    let offset = match *frame {
        554..=572 => Vec3::new(12., 1.9, -9.),
        573..=591 => Vec3::new(-7., 12., 10.),
        _ => return,
    };
    let player = plane.single().unwrap();
    let position = player.translation + player.rotation * offset;
    *camera.single_mut().unwrap() = Transform::from_translation(position)
        .looking_at(player.translation + Vec3::Y * 0.85, Vec3::Y);
}

// --fx holds the actual trigger, damages individual parts and finally queues
// a controlled airburst at a known distance from the review camera.
fn review_effects(
    mut frame: Local<u32>,
    mut camera: Query<&mut Transform, With<camera::ChaseCamera>>,
    plane: Query<&Transform, (With<aircraft::PlayerControlled>, Without<camera::ChaseCamera>)>,
    mut roots: Query<&mut Visibility, (With<Node>, Without<ChildOf>)>,
    mut bursts: ResMut<vfx::VfxQueue>,
    rounds: Query<&combat::Projectile>,
    mut origin: Local<Vec3>,
) {
    *frame += 1;
    if *frame == 520 { assert!(!rounds.is_empty(), "review trigger did not fire"); }
    if *frame < 527 { return; }
    if *frame == 527 {
        for mut v in &mut roots { *v = Visibility::Hidden; }
    }
    let player = plane.single().unwrap();
    let (eye, aim) = match *frame {
        527..=546 => (Vec3::new(10.5, 2.2, -7.1), Vec3::new(0., 0.5, -1.75)),
        547..=571 => (Vec3::new(3.2, 2.35, 10.), Vec3::new(-0.5, 0.7, -7.)),
        572..=602 | 631..=668 => return,
        603..=630 => (Vec3::new(-17., 5.1, -14.), Vec3::new(-1., 0.65, 4.)),
        669..=703 => (Vec3::new(11.5, 3.5, -16.5), Vec3::new(0., 1.1, 4.5)),
        _ => {
            if *frame == 704 {
                *origin = player.translation + Vec3::Y * 200.;
                bursts.push_explosion(*origin, 1.35);
            }
            *camera.single_mut().unwrap() = Transform::from_translation(*origin + Vec3::new(0., 3., 57.))
                .looking_at(*origin + Vec3::Y, Vec3::Y);
            return;
        }
    };
    *camera.single_mut().unwrap() = Transform::from_translation(player.translation + player.rotation * eye)
        .looking_at(player.translation + player.rotation * aim, Vec3::Y);
}

fn test_keys(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut tick: Local<u32>,
    mut window: Query<(Entity, &mut Window)>,
    mut q: Query<&mut RenderTarget, With<Camera3d>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    labels: Query<(&Text, &UiGlobalTransform)>,
) {
    *tick += 1;
    let (we, mut win) = window.single_mut().unwrap();
    if std::env::args().any(|s| s == "--briefing-click") {
        match *tick {
            322 | 325 | 328 => {
                let title = ["高速切入", "抢占高度", "侧翼接近"][((*tick - 322) / 3) as usize];
                let (_, position) = labels.iter().find(|(text, _)| text.0 == title).unwrap();
                let cursor = position.translation / win.scale_factor();
                win.set_cursor_position(Some(cursor));
                mouse.press(MouseButton::Left);
            }
            323 | 326 | 329 => mouse.release(MouseButton::Left),
            331 => keys.press(KeyCode::KeyQ),
            336 => keys.release(KeyCode::KeyQ),
            _ => {}
        }
    } else if std::env::args().any(|s| s == "--briefing") {
        match *tick {
            322 => keys.press(KeyCode::KeyZ),
            323 => keys.release(KeyCode::KeyZ),
            325 => keys.press(KeyCode::KeyX),
            326 => keys.release(KeyCode::KeyX),
            328 => keys.press(KeyCode::KeyC),
            329 => keys.release(KeyCode::KeyC),
            331 => keys.press(KeyCode::KeyE),
            336 => keys.release(KeyCode::KeyE),
            _ => {}
        }
    }
    for mut r in &mut q {
        *r = RenderTarget::Window(bevy::window::WindowRef::Entity(we));
    }
    for (t, key) in [
        (114, KeyCode::ArrowRight),
        (126, KeyCode::KeyD),
        (138, KeyCode::KeyS),
        (150, KeyCode::ArrowDown),
        (176, KeyCode::KeyT),
        (201, KeyCode::Escape),
        (210, KeyCode::Enter),
        (305, KeyCode::Digit2),
        (319, KeyCode::Enter),
        (337, KeyCode::Escape),
        (348, KeyCode::Escape),
        (359, KeyCode::Escape),
        (413, KeyCode::KeyL),
        (425, KeyCode::KeyL),
        (438, KeyCode::Space),
        (441, KeyCode::Digit1),
        (444, KeyCode::Enter),
        (447, KeyCode::Enter),
        (488, KeyCode::Digit1),
        (491, KeyCode::Enter),
        (493, KeyCode::Enter),
        (503, KeyCode::Tab),
        (514, KeyCode::Tab),
        (516, KeyCode::KeyH),
        (525, KeyCode::KeyH),
        (526, KeyCode::Tab),
        (541, KeyCode::F6),
        (551, KeyCode::F6),
        (592, KeyCode::F8),
        (664, KeyCode::F8),
        (736, KeyCode::F8),
        (808, KeyCode::F8),
        (814, KeyCode::F7),
        (818, KeyCode::F7),
        (822, KeyCode::F7),
        (826, KeyCode::F7),
        (830, KeyCode::F7),
        (834, KeyCode::F7),
        (865, KeyCode::F7),
    ] {
        if t >= 503 && !std::env::args().any(|s| s == "--combat") {
            continue;
        }
        if t >= 541 && !std::env::args().any(|s| s == "--render") {
            continue;
        }
        if *tick == t {
            keys.press(key);
        }
        if *tick == t + 1 {
            keys.release(key);
        }
    }
    if std::env::args().any(|s| s == "--fx") {
        if std::env::args().any(|s| s == "--fx-msaa") {
            match *tick {
                260 | 332 | 408 => keys.press(KeyCode::F8),
                261 | 333 | 409 => keys.release(KeyCode::F8),
                537 | 545 => keys.press(KeyCode::F6),
                538 | 546 => keys.release(KeyCode::F6),
                _ => {}
            }
        }
        match *tick {
            500 => mouse.press(MouseButton::Left),
            565 => mouse.release(MouseButton::Left),
            _ => {}
        }
    }
    let s = size().0 as f32 / 1280.;
    for (t, x, y) in [
        (163, 142., 281.),
        (185, 367., 369.),
        (293, 1100., 666.),
        (486, 1100., 668.),
    ] {
        if *tick == t {
            win.set_cursor_position(Some(Vec2::new(x * s, y * s)));
            mouse.press(MouseButton::Left);
        }
        if *tick == t + 1 {
            mouse.release(MouseButton::Left);
        }
    }
}
fn audit_ui(
    mut cmd: Commands,
    target: Res<ReviewTarget>,
    mut run: ResMut<RoguelikeRun>,
    mut frame: Local<u32>,
    mut exit: MessageWriter<AppExit>,
    texts: Query<&Text>,
    mut menu: ResMut<menu::GameMenu>,
    mut replay: ResMut<death_replay::DeathReplayState>,
    mut spawn: ResMut<spawn_menu::SpawnState>,
    mut player: Query<
        (
            &Transform,
            &mut aircraft::Aircraft,
            &mut damage::DamageModel,
        ),
        With<aircraft::PlayerControlled>,
    >,
    mut enemies: Query<
        (&mut Transform, &mut aircraft::Aircraft),
        (With<ai::FighterAi>, Without<aircraft::PlayerControlled>),
    >,
    mut feedback: ResMut<combat::CombatFeedback>,
    assist: Res<pilot_assist::PilotAssistState>,
    state: Res<p0_probe::P0State>,
) {
    use roguelike::*;
    *frame += 1;
    let t = *frame;
    if t >= 496 && std::env::args().any(|s| s == "--fx") {
        if t == 496 {
            cmd.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1. / 60.),
            ));
        }
        if t == 572 || t == 631 {
            let (_, _, mut dmg) = player.single_mut().unwrap();
            let part = if t == 572 { damage::AircraftPart::LeftWing } else { damage::AircraftPart::Engine };
            let hit = dmg.part(part).max_health * if t == 572 { 0.8 } else { 0.91 };
            dmg.apply_damage(part, hit);
        }
        if t == 704 {
            player.single_mut().unwrap().2.repair_all();
        }
        // The film records every simulation frame for half-speed playback at 30 fps.
        let film = std::env::args().any(|s| s == "--fx-film");
        let capture = if film {
            (497..=790).contains(&t)
        } else {
            matches!(t, 500 | 505 | 510 | 520 | 530 | 535 | 540 | 550 | 560 | 600 | 624
                | 664 | 690 | 697 | 708 | 714 | 721 | 730 | 746 | 784)
        };
        if capture {
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{}-{t}.png", size().0)));
        }
        if t == 802 { exit.write(AppExit::Success); }
        return;
    }
    // Optional continuation of the real sortie exercises the live cockpit in each
    // assist mode. Only the review executable stages this close-range encounter.
    if t >= 496 && std::env::args().any(|s| s == "--combat") {
        use pilot_assist::PilotAssistMode;
        if t == 496 {
            let (tf, mut ac, mut dmg) = player.single_mut().unwrap();
            let part = damage::AircraftPart::LeftWing;
            let hit = dmg.part(part).max_health * 0.8;
            dmg.apply_damage(part, hit);
            ac.ammo.iter_mut().for_each(|a| *a /= 3);
            ac.gun_heat = 0.92;
            let (mut enemy, mut enemy_ac) = enemies.get_mut(state.bot_entity.unwrap()).unwrap();
            enemy.translation = tf.translation + tf.rotation * Vec3::new(-65., 20., -490.);
            enemy.rotation = tf.rotation * Quat::from_rotation_y(-0.91);
            enemy_ac.velocity = enemy.rotation * Vec3::NEG_Z * 108.;
            feedback.player_hit = 0.6;
            feedback.last_hit_was_player = true;
            feedback.last_hit_part = Some(part);
        }
        if t == 530 && std::env::args().any(|s| s == "--contacts") {
            let (tf, _, _) = player.single_mut().unwrap();
            for (i, (mut enemy, mut ac)) in enemies.iter_mut().enumerate() {
                let x = -140. - 72. * i as f32;
                enemy.translation = tf.translation + tf.rotation * Vec3::new(x, 150., -1950.);
                enemy.rotation = tf.rotation;
                ac.velocity = tf.rotation * Vec3::NEG_Z * 108.;
            }
        }
        if matches!(t, 501 | 510 | 522 | 534) {
            assert_eq!(
                assist.mode,
                match t {
                    510 => PilotAssistMode::Autopilot,
                    522 => PilotAssistMode::Off,
                    _ => PilotAssistMode::Advisor,
                }
            );
            if t == 501 {
                assert!(assist.lead.is_some_and(|l| l.range_m < 1350.));
            }
            if t == 522 {
                assert!(state.show_hint_override);
            }
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{}-{t}.png", size().0)));
        }
        let review_render = std::env::args().any(|s| s == "--render");
        if review_render && matches!(t, 548 | 569 | 588 | 659 | 731 | 803 | 856 | 892) {
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{}-{t}.png", size().0)));
        }
        let last_frame = if review_render { 907 } else { 552 };
        if t == last_frame {
            exit.write(AppExit::Success);
        }
        return;
    }
    if t == 5 || t == 281 {
        run.start_fresh_run(STARTER_PLANES[0].into(), 123, RunPhase::Hangar);
    }
    if t == 171 {
        assert_eq!(run.player_plane, STARTER_PLANES[0]);
    }
    if matches!(t, 219 | 301 | 440 | 488) {
        assert_eq!(run.phase, RunPhase::OpeningEvent);
        assert!(!run.pending_launch_encounter);
    }
    if t == 224 {
        run.phase = RunPhase::PostCombatReward;
        run.field_offer = Some(FieldKit::Roll);
        run.last_gold_earned = 57;
        run.gold += 57;
        run.reward_choices = ["P-40E Warhawk", "P-39N-0 Airacobra", "F4U-4 Corsair"]
            .into_iter()
            .map(|name| {
                let n = openthunder::planes::tech_node(name).unwrap();
                PlaneDropOffer {
                    plane_name: name,
                    br: plane_br(name),
                    br_delta: 0.,
                    tech_rank: n.rank,
                    line_idx: n.line_idx,
                    origin: if n.line_idx == 0 {
                        DropOrigin::SameLineNext
                    } else {
                        DropOrigin::ParallelLine
                    },
                    is_super_leap: false,
                }
            })
            .collect();
    }
    if t == 244 {
        run.phase = RunPhase::RepairHangar;
        run.squadron[0].part_integrity = Some([0.62; damage::AircraftPart::ALL.len()]);
        for (i, n) in openthunder::planes::planes_in_nation("USA")
            .iter()
            .skip(1)
            .take(11)
            .enumerate()
        {
            run.squadron
                .push(OwnedAircraft::new(100 + i as u64, n.id.to_owned()));
        }
    }
    if t == 263 {
        run.phase = RunPhase::PostCombatReward;
        run.pending_miniboss_grant = Some(MiniBossDirectGrant {
            from_plane: "P-36A Hawk".into(),
            granted_plane: "P-39N-0 Airacobra",
            granted_rank: 2,
            line_name_zh: "陆航野马线",
            line_name_ascii: "Mustang",
            newly_unlocked_rank: Some(2),
            fallback_upgraded_tier: None,
        });
    }
    if [
        110, 122, 134, 146, 158, 171, 183, 197, 219, 235, 256, 274, 301, 312, 333, 355, 376, 391,
        404, 421, 453, 467, 495, 510, 530, 546,
    ]
    .contains(&t)
    {
        let visible: Vec<_> = texts
            .iter()
            .filter(|v| v.0.contains("P-") || v.0.contains("出击"))
            .map(|v| v.0.clone())
            .collect();
        println!(
            "VISUAL {t} {:?} {} {:?}",
            run.phase, run.player_plane, visible
        );
        cmd.spawn(Screenshot::image(target.0.clone()))
            .observe(save_to_disk(format!("{}-{t}.png", size().0)));
    }
    if t == 310 {
        assert_eq!(run.phase, RunPhase::RouteMap);
    }
    if matches!(t, 324 | 327 | 330 | 336)
        && std::env::args().any(|s| matches!(s.as_str(), "--briefing" | "--briefing-click"))
    {
        assert_eq!(run.phase, RunPhase::Briefing);
        let expected = match t { 324 => 0.25, 327 => 0.75, _ => 0.5 };
        assert_eq!(run.briefing.alt_frac, expected);
        assert_eq!(run.briefing.azimuth_deg, if t >= 330 { -45. } else { 0. });
        cmd.spawn(Screenshot::image(target.0.clone()))
            .observe(save_to_disk(format!("{}-{t}.png", size().0)));
    }
    if t == 333 {
        assert_eq!(run.phase, RunPhase::Briefing);
    }
    if t == 345 {
        assert_eq!(run.phase, RunPhase::RouteMap);
    }
    if t == 364 || t == 380 {
        run.start_fresh_run(STARTER_PLANES[0].into(), 123, RunPhase::RouteMap);
        let id = run.map.columns[0][0];
        run.map.nodes[id].tier = if t == 364 {
            RoomTier::Event
        } else {
            RoomTier::BlackMarket
        };
        run.gold = 185;
        if t == 380 {
            for name in [
                "P-40E Warhawk",
                "P-36C Hawk",
                "F2A-3 Buffalo",
                "P-39N-0 Airacobra",
            ] {
                run.add_plane_to_squadron(name);
            }
            run.unlocked_tech_rank = 2;
        }
        run.enter_map_node(id);
    }
    if t == 396 {
        run.phase = RunPhase::RunVictory;
        run.kills = 15;
        run.rooms_cleared = 8;
        run.campaign_elapsed_secs = 1087.;
    }
    if t == 409 || t == 479 {
        run.start_fresh_run(STARTER_PLANES[0].into(), 123, RunPhase::Hangar);
    }
    if t == 449 || t == 495 {
        assert_eq!(run.phase, RunPhase::InCombat);
    }
    if t == 458 {
        menu.open = true;
    }
    if t == 476 {
        menu.open = false;
    }
    if t == 499 {
        run.phase = RunPhase::DeathReplay;
        replay.stage = death_replay::ReplayStage::KillerCam;
        replay.killer_name = "Spitfire Mk Ia".into();
        replay.cause_zh = "机翼损毁".into();
        replay.stage_timer = 0.;
    }
    if t == 515 {
        run.phase = RunPhase::RunDefeat;
        run.defeat_cause = "机翼损毁".into();
    }
    if t == 535 {
        run.active = false;
        spawn.choosing = true;
        spawn.selected = 10;
    }
    if t == 550 {
        spawn.choosing = false;
    }
    for idx in 0..3 {
        if t == 552 + idx * 13 {
            cmd.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100.),
                    height: percent(100.),
                    flex_wrap: FlexWrap::Wrap,
                    ..default()
                },
                BackgroundColor(Color::srgb(0.02, 0.06, 0.08)),
                GlobalZIndex(120 + idx as i32),
            ))
            .with_children(|p| {
                for id in IDS.iter().skip(idx as usize * 16).take(16) {
                    p.spawn(Node {
                        width: percent(25.),
                        height: percent(25.),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|card| {
                        card.spawn((
                            pages::painting(id),
                            Node {
                                width: percent(87.),
                                height: percent(87.),
                                ..default()
                            },
                        ));
                        card.spawn((
                            Text::new(*id),
                            TextFont {
                                font_size: FontSize::Vh(2.1),
                                ..default()
                            },
                            TextColor(Color::WHITE),
                        ));
                    });
                }
            });
        }
        if t == 562 + idx * 13 {
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{}-prints-{}.png", size().0, idx + 1)));
        }
    }
    if t == 602 {
        exit.write(AppExit::Success);
    }
}
const IDS: &[&str] = &[
    "P-40E Warhawk",
    "P-36C Hawk",
    "F2A-3 Buffalo",
    "P-39N-0 Airacobra",
    "P-51C-10 Mustang",
    "P-47D-28 Thunderbolt",
    "F4U-4 Corsair",
    "P-51D-30 Mustang",
    "P-51H-5-NA",
    "F4U-4B Corsair",
    "F8F-1B Bearcat",
    "He 100 D-1",
    "Bf 109 E-4",
    "Fw 190 A-5",
    "Bf 109 F-4",
    "Bf 109 G-6",
    "Bf 109 E-1",
    "Fw 190 D-9",
    "Bf 109 K-4",
    "Ta 152 H-1",
    "Gladiator Mk II",
    "Spitfire Mk Vb",
    "Spitfire Mk Ia",
    "Typhoon Mk Ib/L",
    "Spitfire F Mk IXc",
    "Tempest Mk V",
    "Spitfire F Mk XIVe",
    "Spitfire F Mk 24",
    "Spitfire LF Mk IX",
    "I-16 type 10",
    "Yak-1B",
    "La-9",
    "LaGG-3-35",
    "La-5FN",
    "Yak-7B",
    "Yak-3",
    "La-7",
    "I-185 (M-71)",
    "Yak-3U",
    "Ki-43-I Hayabusa",
    "A6M3 Zero",
    "Ki-43-II Hayabusa",
    "Ki-44-II hei",
    "A6M2 Zero",
    "J2M2 Raiden",
    "Ki-84 ko",
    "N1K2-J Shiden-Kai",
    "Ki-84 Hei",
];
