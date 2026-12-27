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
#[path = "../rewards.rs"]
mod rewards;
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
#[path = "../wt_extractor.rs"]
mod wt_extractor;
#[path = "../wt_lighting.rs"]
mod wt_lighting;
#[path = "../wt_map_ui.rs"]
mod wt_map_ui;
#[path = "../wt_maps.rs"]
mod wt_maps;
#[path = "../wt_resource_selector.rs"]
mod wt_resource_selector;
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
    if std::env::args().any(|s| s == "--boss-intro") {
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1. / 30.),
        ));
        app.add_systems(PostUpdate, verify_boss_formation);
    }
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
    .add_plugins(audio::bgm::BgmPlugin)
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
            .run_if(|| std::env::args().any(|s| s == "--render" || s == "--perks")),
    )
    .add_systems(
        PostUpdate,
        review_effects
            .before(vfx::EffectsSet)
            .run_if(|| std::env::args().any(|s| s == "--fx")),
    )
    .add_systems(Last, record_motion.run_if(|| std::env::args().any(|s| s == "--motion-audio")))
    .add_systems(First, audit_ui)
    .run();
}

// Offline proof of the actual motion bus. No music or gameplay samples.
fn record_motion(
    mut synth: Local<audio::AudioSynth>,
    mut queue: ResMut<audio::AudioEventQueue>,
    mut file: Local<Option<std::fs::File>>,
) {
    use std::io::Write;
    let out = file.get_or_insert_with(|| std::fs::File::create("motion.s16le").unwrap());
    for event in queue.pending.drain(..) {
        if matches!(event, audio::SoundEvent::UiMotion(_)) {
            synth.trigger(event);
        }
    }
    let fps = if std::env::args().any(|s| s == "--boss-intro") { 30 } else { 60 };
    let mut buf = vec![0i16; 44100 / fps * 2];
    let mut state = audio::AudioFlightState::default();
    state.ui_gain = 0.85;
    synth.render_i16(&state, &mut buf);
    let bytes: Vec<_> = buf.iter().flat_map(|s| s.to_le_bytes()).collect();
    out.write_all(&bytes).unwrap();
}

use bevy::camera::RenderTarget;

// Compare the rendered encounter with a normal briefing launch, including the
// exact frame when the camera hands control back (also exercised by --skip).
fn verify_boss_formation(
    run: Res<roguelike::RoguelikeRun>,
    registry: Res<aircraft::AircraftRegistry>,
    state: Res<p0_probe::P0State>,
    player: Query<(&Transform, &aircraft::Aircraft), With<aircraft::PlayerControlled>>,
    enemies: Query<(&Transform, &aircraft::Aircraft), With<ai::FighterAi>>,
    camera: Query<(&Transform, &Projection), With<camera::ChaseCamera>>,
    mut was_intro: Local<bool>,
) {
    use roguelike::RunPhase;
    let handoff = *was_intro && run.phase == RunPhase::InCombat;
    *was_intro = run.phase == RunPhase::BossIntro;
    if !*was_intro && !handoff {
        return;
    }
    let (p, ac) = player.single().unwrap();
    let enc = run.active_encounter.as_ref().unwrap();
    let normal = run.briefing.evaluate_encounter(
        &ac.spec, run.buffs.next_room_alt_bonus_m, &enc.enemies, |id| registry.get(id).cloned(),
    );
    assert!(p.translation.distance(normal.player_pos) < 0.01);
    let (boss, _) = enemies.get(state.bot_entity.unwrap()).unwrap();
    let separation = boss.translation.distance(p.translation);
    assert!((separation - normal.standoff_dist_m).abs() < 0.01);
    assert_eq!(enemies.iter().count(), normal.enemies.len());
    for expected in &normal.enemies {
        assert!(enemies.iter().any(|(tf, _)| tf.translation.distance(expected.pos) < 0.01));
    }
    if handoff {
        let (cam, projection) = camera.single().unwrap();
        let (yaw, pitch) = camera::angles_from_dir(normal.player_rot * Vec3::NEG_Z);
        let rot = camera::orientation_from_angles(yaw, pitch);
        let chase = camera::chase_pose(p, &ac.spec, rot, 0., 0.);
        assert!(cam.translation.distance(chase.translation) < 0.01);
        assert!(cam.rotation.dot(chase.rotation).abs() > 0.99999);
        assert!(matches!(projection, Projection::Perspective(lens) if lens.fov == camera::NORMAL_FOV));
        println!("Boss handoff: {separation:.1} m, {} enemies, normal chase view", normal.enemies.len());
    }
}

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
        506..=515 if std::env::args().any(|s| s == "--perks") => Vec3::new(6., -3.7, 5.),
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
    for mut r in &mut q {
        *r = RenderTarget::Window(bevy::window::WindowRef::Entity(we));
    }
    if std::env::args().any(|s| s == "--prop-prints") {
        return;
    }
    if std::env::args().any(|s| s == "--time-stop") {
        match *tick {
            75 | 395 => keys.press(KeyCode::KeyX),
            76 | 396 => keys.release(KeyCode::KeyX),
            110 => mouse.press(MouseButton::Left),
            120 => mouse.release(MouseButton::Left),
            145 | 190 | 235 | 310 => keys.press(KeyCode::F8),
            146 | 191 | 236 | 311 => keys.release(KeyCode::F8),
            _ => {}
        }
        return;
    }
    if std::env::args().any(|s| s == "--boss-intro") {
        if std::env::args().any(|s| s == "--skip") {
            match *tick {
                61 | 76 => keys.press(KeyCode::Escape),
                62 | 77 => keys.release(KeyCode::Escape),
                88 => keys.press(KeyCode::Enter),
                89 => keys.release(KeyCode::Enter),
                _ => {}
            }
        }
        return;
    }
    if std::env::args().any(|s| s == "--bgm") {
        // Use the real hangar hit boxes, then resume with the global hotkey.
        for (frame, x) in [(48, 0.544), (58, 0.688)] {
            if *tick == frame {
                let cursor = Vec2::new(win.width() * x, win.height() * 0.924);
                win.set_cursor_position(Some(cursor));
                mouse.press(MouseButton::Left);
            } else if *tick == frame + 1 {
                mouse.release(MouseButton::Left);
                win.set_cursor_position(None);
            }
        }
        for (frame, key) in [(53, KeyCode::F10), (72, KeyCode::F9), (77, KeyCode::BracketLeft)] {
            if *tick == frame { keys.press(key); }
            if *tick == frame + 1 { keys.release(key); }
        }
        return;
    }
    if std::env::args().any(|s| s == "--perks") {
        for (t,key) in [(91,KeyCode::KeyB),(94,KeyCode::KeyS),(97,KeyCode::KeyD),
            (105,KeyCode::Escape),(247,KeyCode::KeyB),(249,KeyCode::KeyS),(251,KeyCode::KeyD),
            (258,KeyCode::Escape),(497,KeyCode::KeyY),(498,KeyCode::Space),(499,KeyCode::KeyX),
            (528,KeyCode::Space)] {
            if *tick==t { keys.press(key); }
            if *tick==t+1 { keys.release(key); }
        }
    }
    if std::env::args().any(|s| s == "--zh-names") {
        match *tick {
            187 => keys.press(KeyCode::Digit4),
            188 => keys.release(KeyCode::Digit4),
            _ => {}
        }
    }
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
    if std::env::args().any(|s| s == "--damaged-launch") {
        for (t, key) in [
            (57, KeyCode::KeyX), (61, KeyCode::Enter), (65, KeyCode::Space),
            (72, KeyCode::Escape), (82, KeyCode::Space), (85, KeyCode::KeyH),
            (100, KeyCode::Digit2),
            (104, KeyCode::Enter), (111, KeyCode::Enter),
        ] {
            if *tick == t { keys.press(key); }
            if *tick == t + 1 { keys.release(key); }
        }
        for (t, title) in [(61, "确认出击"), (92, "取消"), (120, "取消"),
            (126, "确认出击"), (135, "确认出击")] {
            if *tick == t {
                let position = labels.iter().filter(|(text, _)| text.0 == title)
                    .map(|(_, pos)| pos.translation).min_by(|a, b| a.x.total_cmp(&b.x))
                    .unwrap_or_else(|| panic!("Missing button {title}"));
                let cursor = position / win.scale_factor();
                win.set_cursor_position(Some(cursor));
                mouse.press(MouseButton::Left);
            } else if *tick == t + 1 {
                win.set_cursor_position(None);
                mouse.release(MouseButton::Left);
            }
        }
        return;
    }
    if std::env::args().any(|s| s == "--cinema") {
        if *tick == 64 { keys.press(KeyCode::Enter); }
        if *tick == 65 { keys.release(KeyCode::Enter); }
        return;
    }
    if std::env::args().any(|s| s == "--pages") {
        use KeyCode::*;
        for (t,key) in [(64,KeyB),(105,KeyE),(136,Escape),(177,Enter),
            (214,Digit1),(233,Enter),(318,KeyH),(351,KeyB),(380,KeyL),
            (409,KeyG),(436,Escape),(472,Enter),(511,Escape),
            (547,KeyH),(553,KeyG),(558,KeyL),(565,Escape)] {
            if *tick == t { keys.press(key); }
            if *tick == t+1 { keys.release(key); }
        }
        return;
    }
    if std::env::args().any(|s| s == "--tear") {
        for (t, key) in [(48, KeyCode::Digit3), (65, KeyCode::Enter)] {
            if *tick == t { keys.press(key); }
            if *tick == t + 1 { keys.release(key); }
        }
        return;
    }
    if std::env::args().any(|s| s == "--confirm-rewards") {
        // An extra click on the lower right and a repeated card click must both be safe.
        for (t, x, y) in [
            (58,0.855,0.944),(65,0.18,0.53),(71,0.18,0.53),(79,0.50,0.53),
            (85,0.64,0.944),(92,0.82,0.53),(99,0.855,0.944),
            (117,0.26,0.47),(125,0.26,0.47),(134,0.855,0.944),
            (152,0.50,0.43),(160,0.5,0.74),(169,0.845,0.79),(177,0.5,0.74),
            (184,0.855,0.944),(202,0.15,0.61),(211,0.855,0.944),
            (246,0.855,0.944),(250,0.855,0.944),(258,0.50,0.45),(265,0.855,0.944),
        ] {
            if *tick == t {
                let cursor = Vec2::new(win.width() * x, win.height() * y);
                win.set_cursor_position(Some(cursor));
                mouse.press(MouseButton::Left);
            } else if *tick == t+1 {
                win.set_cursor_position(None);
                mouse.release(MouseButton::Left);
            }
        }
        for (t,key) in [(229,KeyCode::KeyR),(233,KeyCode::Enter),(276,KeyCode::KeyF)] {
            if *tick == t { keys.press(key); }
            if *tick == t+1 { keys.release(key); }
        }
        return;
    }
    if std::env::args().any(|s| s == "--repair") {
        for (start, press, title) in [(64, 85, "全面修复"), (95, 96, "03"),
            (108, 109, "返回"), (115, 117, "升级飞机"), (154, 155, "02"), (161, 162, "确认修复")] {
            if *tick == start {
                let (_,pos) = labels.iter().find(|(s,_)| s.0 == title)
                    .unwrap_or_else(|| panic!("Missing service {title}"));
                let cursor = pos.translation / win.scale_factor();
                win.set_cursor_position(Some(cursor));
            }
            if *tick == press { mouse.press(MouseButton::Left); }
            if *tick == press+1 {
                win.set_cursor_position(None);
                mouse.release(MouseButton::Left);
            }
        }
        for (t,key) in [(102,KeyCode::Enter),(122,KeyCode::Digit2),(133,KeyCode::Enter),
            (149,KeyCode::Digit1),(172,KeyCode::KeyH),(178,KeyCode::KeyP)] {
            if *tick == t { keys.press(key); }
            if *tick == t+1 { keys.release(key); }
        }
        return;
    }
    if std::env::args().any(|s| s == "--rack") {
        // Sweep, interrupt, reverse, then traverse neighbouring aircraft rows.
        for (t,x,y) in [(43,0.14,0.46),(51,0.14,0.53),(54,0.14,0.46),
            (70,0.14,0.53),(73,0.14,0.60),(77,0.14,0.68),(82,0.773,0.07)] {
            if *tick == t {
                let cursor = Vec2::new(win.width() * x, win.height() * y);
                win.set_cursor_position(Some(cursor));
            }
        }
        if *tick == 90 { win.set_cursor_position(None); }
        for (t,title) in [
            (134,"机库 4/6"), (143,"挂载库"), (153,"I 立场吊舱"),
            (160,"安装挂载"), (169,"02"), (177,"转移挂载"), (186,"卸下挂载"),
            (196,"返回机库"), (259,"战地纳米修复舱"), (267,"卸下挂载"),
        ] {
            if *tick == t {
                let (_,pos) = labels.iter().find(|(s,_)| s.0 == title)
                    .unwrap_or_else(|| panic!("Missing store control {title} on frame {t}"));
                let cursor = pos.translation / win.scale_factor();
                win.set_cursor_position(Some(cursor));
                mouse.press(MouseButton::Left);
            } else if *tick == t+1 {
                win.set_cursor_position(None);
                mouse.release(MouseButton::Left);
            }
        }
        for (t,key) in [(96,KeyCode::KeyH),(105,KeyCode::KeyP),(114,KeyCode::Escape),
            (118,KeyCode::Escape),(203,KeyCode::KeyP),(207,KeyCode::KeyD),
            (211,KeyCode::Digit4),(216,KeyCode::Enter),(223,KeyCode::Escape),(228,KeyCode::Escape),
            (238,KeyCode::KeyH),(249,KeyCode::KeyP),(252,KeyCode::KeyA)] {
            if *tick == t { keys.press(key); }
            if *tick == t+1 { keys.release(key); }
        }
        return;
    }
    if std::env::args().any(|s| s == "--navigation") {
        // Exercise the actual top bar by pointer, including hover before each press.
        for (start, title) in [(56, "奖励图鉴"), (105, "机库 5/6"), (126, "奖励列表"), (151, "地图"), (179, " G")] {
            if *tick == start {
                let (_, pos) = labels.iter().find(|(text, pos)| {
                    (text.0 == title || (title == " G" && text.0.ends_with(title)))
                        && pos.translation.y < win.height() * win.scale_factor() * 0.1
                }).unwrap_or_else(|| panic!("Missing top bar control {title}"));
                let cursor = pos.translation / win.scale_factor();
                win.set_cursor_position(Some(cursor));
            }
            if *tick == start + 6 { mouse.press(MouseButton::Left); }
            if *tick == start + 7 {
                mouse.release(MouseButton::Left);
                win.set_cursor_position(None);
            }
        }
        for (t, key) in [
            (71, KeyCode::Escape), (78, KeyCode::Enter), (142, KeyCode::KeyS),
            (194, KeyCode::Escape), (202, KeyCode::KeyH), (212, KeyCode::Escape),
            (216, KeyCode::KeyB), (220, KeyCode::Escape),
            (234, KeyCode::KeyB), (238, KeyCode::Enter), (243, KeyCode::Enter), (247, KeyCode::KeyD),
            (254, KeyCode::Escape), (261, KeyCode::KeyH), (264, KeyCode::KeyS),
            (269, KeyCode::Enter), (278, KeyCode::Enter),
        ] {
            if *tick == t { keys.press(key); }
            if *tick == t+1 { keys.release(key); }
        }
        return;
    }
    if std::env::args().any(|s| s == "--market") {
        let click = std::env::args().any(|s| s == "--click");
        // Run identical transactions with keyboard and pointer, including a cancelled removal.
        use KeyCode::*;
        for (t, key, label) in [
            (99, Digit1, "[1]  选择"), (105, Enter, "确认购买   123 G"),
            (109, Digit2, ""), (115, Digit4, "[4]  选择"),
            (122, Digit2, "02"), (129, Enter, "购买安装   85 G"),
            (136, KeyA, ""), (139, ArrowLeft, ""), (142, KeyU, "升级飞机"),
            (146, Digit5, "05"), (150, Enter, ""), (154, Digit2, "02"),
            (162, Enter, "确认升级   90 G"), (170, Delete, "删除飞机"),
            (176, Digit5, "05"), (183, Enter, "删除飞机   45 G"),
            (194, Escape, "取消"), (200, Enter, "删除飞机   45 G"), (207, Enter, "确认"),
            (215, Digit2, "[2]  选择"), (220, Enter, "确认购买   123 G"),
            (234, KeyU, "升级飞机"), (240, Enter, ""),
            (246, Escape, "返回"), (253, Enter, "返回航线"), (266, Digit1, ""),
            (273, Digit4, "回收备件   +20 G"), (279, Enter, "确认回收"),
        ] {
            if click && !label.is_empty() {
                if *tick == t {
                    let (_, pos) = labels.iter().find(|(text, _)| text.0 == label)
                        .unwrap_or_else(|| panic!("Missing shop control {label} on frame {t}"));
                    let cursor = pos.translation / win.scale_factor();
                    win.set_cursor_position(Some(cursor));
                    mouse.press(MouseButton::Left);
                } else if *tick == t + 1 {
                    mouse.release(MouseButton::Left);
                    win.set_cursor_position(None);
                }
            } else {
                if *tick == t { keys.press(key); }
                if *tick == t + 1 { keys.release(key); }
            }
        }
        return;
    }
    if std::env::args().any(|s| s == "--bvvd" || s == "--plain-kill" || s == "--coach") {
        return;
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
        (308, KeyCode::Enter),
        (319, KeyCode::Enter),
        (337, KeyCode::Escape),
        (348, KeyCode::Escape),
        (359, KeyCode::Escape),
        (413, KeyCode::KeyL),
        (425, KeyCode::KeyL),
        (438, KeyCode::Space),
        (441, KeyCode::Digit1),
        (442, KeyCode::Enter),
        (444, KeyCode::Enter),
        (447, KeyCode::Enter),
        (488, KeyCode::Digit1),
        (489, KeyCode::Enter),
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
    banner: Query<&Visibility, With<hud::BvvdBanner>>,
) {
    use roguelike::*;
    *frame += 1;
    let t = *frame;
    if std::env::args().any(|s| s == "--prop-prints") {
        // Exercise the same Print resolution and atlas crops as the hangar.
        static PROPS: std::sync::LazyLock<Vec<&str>> = std::sync::LazyLock::new(|| {
            use openthunder::planes;
            planes::PLANES
                .iter()
                .filter(|p| !planes::is_jet(p.id) && planes::wt_unit_id(p.id).is_some())
                .map(|p| p.id)
                .collect()
        });
        review_prints(&mut cmd, &target, &PROPS, t, "prop-prints");
        if t == 43 + 13 * PROPS.len().div_ceil(16) as u32 {
            exit.write(AppExit::Success);
        }
        return;
    }
    if std::env::args().any(|s| s == "--time-stop") {
        if t == 28 {
            cmd.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1. / 30.),
            ));
            run.start_fresh_run(STARTER_PLANES[0].into(), 125, RunPhase::RouteMap);
            assert!(run.grant_perk(rewards::Perk::Star));
            let next = run.reachable_nodes()[0];
            assert!(run.enter_map_node(next));
            run.launch_from_briefing();
        }
        if t == 98 {
            let (tf, _, _) = player.single().unwrap();
            let (mut enemy, _) = enemies.get_mut(state.bot_entity.unwrap()).unwrap();
            enemy.translation = tf.translation + tf.rotation * Vec3::new(-14., 4., -22.);
            enemy.rotation = tf.rotation * Quat::from_rotation_y(-0.68);
        }
        if matches!(t, 72 | 75 | 76 | 79 | 83 | 95 | 100 | 115 | 172 | 217 | 285 | 354 | 371 | 387 | 399) {
            assert_eq!(run.phase, RunPhase::InCombat);
            assert_eq!(run.time_stopped(), (76..=374).contains(&t), "stop at frame {t}");
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{}-{t}.png", size().0)));
        }
        if t == 405 {
            assert!(run.inventory.stop_used && !run.time_stopped());
            exit.write(AppExit::Success);
        }
        return;
    }
    if std::env::args().any(|s| s == "--boss-intro") {
        let mini = std::env::args().any(|s| s == "--mini");
        let japan = std::env::args().any(|s| s == "--japan");
        if t == 24 {
            let col = if mini { 4 } else { MAP_COLUMNS - 1 };
            run.start_fresh_run("P-51H-5-NA".into(), 123, RunPhase::RouteMap);
            run.current_node = Some(run.map.columns[col - 1][0]);
            let node = run.reachable_nodes()[0];
            run.seen_variants = if mini { vec![201, 202, 203] } else if japan { vec![300, 301, 302, 303] } else { vec![301, 302, 303, 304] };
            assert!(run.enter_map_node(node));
        }
        if t == 40 {
            run.launch_from_briefing();
            assert_eq!(run.phase, RunPhase::BossIntro);
        }
        let skip = std::env::args().any(|s| s == "--skip");
        if skip && t == 70 { assert!(menu.open); }
        // At 30 Hz the launch reaches black twelve frames after confirmation.
        let last_frame = if skip { 88 } else { 51 + (p0_probe::boss_intro::END * 30.) as u32 };
        // The US pilot faces a German or Japanese flagship.
        if (t == 35 || t == 66 || t == last_frame + 4) && std::env::args().any(|s| s == "--bgm") {
            let shows = |s: &str| texts.iter().any(|text| text.0 == s);
            assert!(!shows("Danger Zone"));
            let song = if japan { "Tatakae" } else { "On-Off" };
            assert_eq!(shows(song), !mini && t != 35, "Wrong theme at frame {t}");
            let caption = texts.iter().any(|text| text.0.starts_with("BGM    ") && text.0.contains(song));
            assert_eq!(caption, !mini && t == 66, "Wrong music caption at frame {t}");
        }
        if (41..last_frame).contains(&t) {
            assert_eq!(run.phase, RunPhase::BossIntro);
            assert!(!player.single().unwrap().1.trigger);
            assert!(enemies.iter().all(|(_, ac)| !ac.trigger));
        }
        if t == 66 {
            let lead = run.active_encounter.as_ref().unwrap().enemies[0].plane_name;
            assert!(texts.iter().any(|text| text.0 == lead));
        }
        if t == last_frame + 4 {
            assert_eq!(run.phase, RunPhase::InCombat);
            let (tf, ac, _) = player.single().unwrap();
            let (boss, _) = enemies.get(state.bot_entity.unwrap()).unwrap();
            assert!((boss.translation - tf.translation).dot(ac.velocity) > 0.);
            let lead = run.active_encounter.as_ref().unwrap().enemies[0].plane_name;
            assert!(!texts.iter().any(|text| text.0 == lead));
        }
        if skip {
            if t == 98 { exit.write(AppExit::Success); }
            return;
        }
        if [64, 100, 117, 124, 130, 137, 149, 158, 165].contains(&t)
            || (40..=170).contains(&t) && std::env::args().any(|s| s == "--frames")
        {
            let prefix = if mini { "ace" } else if japan { "kikka" } else { "berlin" };
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{prefix}-{t:03}.png")));
        }
        if t == 184 { exit.write(AppExit::Success); }
        return;
    }
    if std::env::args().any(|s| s == "--bgm") {
        // Run with the local menu playlist and a clean XDG_CONFIG_HOME.
        let shows = |s: &str| texts.iter().any(|t| t.0 == s);
        if matches!(t, 42 | 66 | 83) {
            assert!(shows("切歌 F10"));
            for theme in ["Danger Zone", "Tatakae", "On-Off", "BURN", "ULTRAnumb", "Wish Me Luck"] {
                assert!(!shows(theme), "Combat theme in hangar at frame {t}");
            }
        }
        match t {
            42 => assert!(shows("暂停  F9") && shows("30%")),
            66 => assert!(shows("播放  F9") && shows("35%")),
            83 => {
                assert!(shows("暂停  F9") && shows("30%"));
                menu.open = true;
            }
            145 => { exit.write(AppExit::Success); }
            _ => {}
        }
        if matches!(t, 42 | 66 | 99) {
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{}-bgm-{t}.png", size().0)));
        }
        return;
    }
    if std::env::args().any(|s| s == "--damaged-launch") {
        let shows = |s: &str| texts.iter().any(|t| t.0 == s);
        match t {
            50 => {
                run.start_fresh_run(STARTER_PLANES[0].into(), 125, RunPhase::RouteMap);
                run.squadron[0].part_integrity = Some([1., 1., 1., 1., 1., 0.73]);
                let id = run.reachable_nodes()[0];
                assert!(run.enter_map_node(id));
            }
            69 | 88 | 116 | 131 => {
                assert_eq!(run.phase, RunPhase::Briefing);
                assert!(!run.pending_launch_encounter && run.active_aircraft().sorties == 0);
                assert!(shows("确认带伤出击？") && shows("取消") && !shows("确认选机"));
                // Only the briefing underneath has a change-aircraft control.
                assert_eq!(texts.iter().filter(|t| t.0 == "更换战机").count(), 1);
                assert_eq!(texts.iter().filter(|t| t.0 == "确认出击").count(), 2);
                if t < 100 {
                    assert!(shows("飞行员") && shows("73%") && !shows("51%"));
                } else {
                    assert_eq!(run.active_aircraft_idx, 1);
                    assert!(shows("发动机") && shows("51%") && shows("24%") && !shows("73%"));
                }
            }
            76 => {
                assert!(run.phase == RunPhase::Briefing && !shows("确认带伤出击？"));
                assert_eq!(run.briefing.alt_frac, 0.75);
                run.add_plane_to_squadron("P-40E Warhawk").unwrap();
                run.squadron[1].part_integrity = Some([0.91, 0.24, 0.68, 0.51, 0.83, 0.95]);
                run.select_squadron_idx(0);
            }
            97 | 108 | 124 => {
                assert!(shows("出击简报") && !shows("确认带伤出击？") && !shows("确认选机"));
                assert_eq!(run.active_aircraft_idx, usize::from(t != 97));
            }
            147 => {
                assert_eq!(run.phase, RunPhase::InCombat);
                assert_eq!(run.squadron[0].sorties, 0);
                assert_eq!(run.squadron[1].sorties, 1);
                exit.write(AppExit::Success);
            }
            _ => {}
        }
        if matches!(t, 69 | 88 | 97 | 116 | 124 | 131) {
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{}-{t}.png", size().0)));
        }
        return;
    }
    if std::env::args().any(|s| s == "--cinema") {
        if t == 5 {
            cmd.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1. / 60.)));
            run.start_fresh_run(STARTER_PLANES[0].into(), 125, RunPhase::RouteMap);
            let id = run.reachable_nodes()[0];
            assert!(run.enter_map_node(id));
        }
        if t == 60 { assert_eq!(run.phase, RunPhase::Briefing); }
        if t == 188 {
            assert_eq!(run.phase, RunPhase::InCombat);
            if std::env::args().any(|s| s == "--loss") {
                assert!(player.single_mut().unwrap().2.trigger_manual_bailout());
            } else {
                run.pending_victory = Some(1);
            }
        }
        if t == 244 && std::env::args().any(|s| s == "--loss") {
            assert_eq!(run.phase, RunPhase::DeathReplay);
            assert!(replay.stage_timer > 0. && replay.stage_timer < 0.72);
        } else if t == 244 {
            assert_eq!(run.phase, RunPhase::PostCombatReward);
            assert!(texts.iter().any(|text| text.0.contains("机库")));
        }
        if t == 272 { exit.write(AppExit::Success); }
        if (std::env::args().any(|s| s == "--frames") && (35..=258).contains(&t))
            || matches!(t, 60|64|66|70|75|80|85|89|96|105|114|154|188|189|194|198|202|208|212|216|222|231|244) {
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{}-{t}.png", size().0)));
        }
        return;
    }
    if std::env::args().any(|s| s == "--pages") {
        if t == 5 {
            cmd.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1. / 60.)));
            run.start_fresh_run(STARTER_PLANES[0].into(), 123, RunPhase::Hangar);
        }
        let shows = |s: &str| texts.iter().any(|t| t.0 == s);
        match t {
            93 => assert!(shows("奖励图鉴") && shows("返回")),
            167 => assert!(shows("出击")),
            209 => assert!(shows("开局奖励") && run.pending_reward.is_none()),
            309 => assert!(run.phase == RunPhase::RouteMap && run.inventory.history.len() == 1),
            343 => assert!(shows("挂载库")),
            375 => assert!(shows("奖励列表") && !shows("挂载库")),
            402 => assert!(shows("战役地图")),
            430 => assert!(shows("金币明细")),
            465 | 542 | 591 => assert!(shows("欧洲航线") && run.phase == RunPhase::RouteMap),
            505 => assert!(shows("出击简报")),
            598 => { exit.write(AppExit::Success); }
            _ => {}
        }
        if (std::env::args().any(|s| s == "--frames") && (45..=540).contains(&t))
            || matches!(t, 60|65|68|72|75|78|80|82|84|86|90|93|96|98|99|100|103|112|122|144|150|167|186|193|209|247|275|309|
                322|326|329|343|357|375|387|402|416|430|444|451|465|481|487|505|522|542|552|555|562|569|575|591) {
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{}-{t}.png", size().0)));
        }
        return;
    }
    if std::env::args().any(|s| s == "--tear") {
        if t == 5 {
            cmd.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1. / 60.)));
            run.start_fresh_run(STARTER_PLANES[0].into(), 123, RunPhase::OpeningEvent);
        }
        if t == 60 { assert!(run.pending_reward.is_some() && run.inventory.history.is_empty()); }
        if t > 67 { assert_eq!(run.inventory.history.len(), 1); }
        if matches!(t, 60 | 67 | 71 | 77 | 83 | 89 | 94 | 98 | 101 | 105 | 109 | 113 | 116 | 119 | 123 | 127 | 135)
            || ((60..=135).contains(&t) && std::env::args().any(|s| s == "--frames")) {
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{}-{t}.png", size().0)));
        }
        if t == 142 { assert_eq!(run.phase, RunPhase::RouteMap); exit.write(AppExit::Success); }
        return;
    }
    if std::env::args().any(|s| s == "--confirm-rewards") {
        let shows = |s: &str| texts.iter().any(|t| t.0 == s);
        match t {
            50 => run.start_fresh_run(STARTER_PLANES[0].into(), 123, RunPhase::OpeningEvent),
            62 | 89 => assert!(shows("请先选择") && run.pending_reward.is_none() && run.inventory.history.is_empty()),
            75 | 82 | 96 => {
                let i = match t { 75 => 0, 82 => 1, _ => 2 };
                assert_eq!(run.pending_reward, Some(RewardChoice::Event(i)));
                assert!(shows("确认领取") && shows("已选") && run.inventory.history.is_empty());
            }
            104 => assert!(run.phase == RunPhase::RouteMap && run.inventory.history.len() == 1),
            108 => {
                let id = run.reachable_nodes()[0];
                run.map.nodes[id].tier = RoomTier::Event;
                assert!(run.enter_map_node(id));
            }
            130 => {
                assert_eq!(run.pending_reward,Some(RewardChoice::Event(0)));
                assert!(shows("确认选择") && run.phase == RunPhase::RandomEvent && run.inventory.history.len() == 1);
            }
            140 => assert_ne!(run.phase, RunPhase::RandomEvent),
            144 => {
                run.start_fresh_run(STARTER_PLANES[0].into(), 123, RunPhase::RouteMap);
                let (_, ac, damage) = player.single_mut().unwrap();
                run.on_room_cleared(&ac, &damage, 1);
                run.gold = 100;
            }
            156 => assert!(shows("确认收编") && run.squadron.len() == 1),
            165 | 173 | 181 => assert!(shows("确认回收") && run.gold == 100 && run.phase == RunPhase::PostCombatReward),
            189 => assert!(run.phase == RunPhase::RouteMap && run.gold == 120),
            194 => {
                run.start_fresh_run(STARTER_PLANES[0].into(), 123, RunPhase::RouteMap);
                let id = run.reachable_nodes()[0];
                run.map.nodes[id].tier = RoomTier::BlackMarket;
                assert!(run.enter_map_node(id));
                run.gold = 300;
                run.shop.reward_offers[0] = ShopRewardOffer { perk: rewards::Perk::Bvvd, price: 105, purchased: false };
            }
            207 => assert!(shows("确认购买   105 G") && run.inventory.pilot.is_none() && run.gold == 300),
            218 => {
                assert!(run.inventory.pilot == Some(rewards::Perk::Bvvd) && run.gold == 195);
                run.phase = RunPhase::DeathReplay;
                replay.stage = death_replay::ReplayStage::KillerCam;
                replay.killer_name = "Spitfire Mk Ia".into();
                replay.cause_zh = "飞行员阵亡".into();
                replay.stage_timer = 0.;
            }
            225 | 243 => assert!(shows("新战役") && shows("同图重试") && !shows("快速再战")),
            236 | 254 | 281 => {
                assert_eq!(run.phase, RunPhase::OpeningEvent);
                assert!(run.pending_reward.is_none() && run.inventory.history.is_empty());
                assert!(shows("请先选择") && shows("开局奖励") && !run.pending_launch_encounter);
                assert_eq!(replay.stage, death_replay::ReplayStage::Idle);
            }
            238 | 271 => run.phase = RunPhase::RunDefeat,
            262 => assert!(run.pending_reward == Some(RewardChoice::Event(1)) && run.inventory.history.is_empty()),
            269 => assert!(run.phase == RunPhase::RouteMap && run.inventory.history.len() == 1),
            287 => { exit.write(AppExit::Success); }
            _ => {}
        }
        if matches!(t, 62 | 75 | 82 | 96 | 130 | 156 | 165 | 173 | 207 | 225 | 236 | 243 | 254 | 262 | 281) {
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{}-{t}.png", size().0)));
        }
        return;
    }
    if std::env::args().any(|s| s == "--repair") {
        use damage::AircraftPart;
        let shows = |s: &str| texts.iter().any(|t| t.0 == s);
        if t == 50 {
            cmd.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1. / 60.)));
            run.start_fresh_run(STARTER_PLANES[0].into(), 147, RunPhase::RouteMap);
            for name in ["P-40E Warhawk","P-36C Hawk","F2A-3 Buffalo"] {
                run.add_plane_to_squadron(name).unwrap();
            }
            run.select_squadron_idx(0);
            assert!(run.grant_perk(rewards::Perk::Booster));
            run.squadron[1].part_integrity = Some([0.76, 0.37, 0.82, 1., 0.6, 0.42]);
            let mut pilot_only = [1.; AircraftPart::ALL.len()];
            pilot_only[AircraftPart::Pilot.index()] = 0.88;
            run.squadron[3].part_integrity = Some(pilot_only);
            for _ in 0..4 { run.squadron[3].upgrade_full_tier(); }
            run.gold = 0;
        }
        if t == 50 || t == 143 {
            let id = run.reachable_nodes()[0];
            run.map.nodes[id].tier = RoomTier::RepairHangar;
            assert!(run.enter_map_node(id));
        }
        match t {
            60 | 112 => assert!(shows("选择整备项目") && shows("2 架可选") && shows("3 架可选")
                && run.phase == RunPhase::RepairHangar && run.rooms_cleared == 0),
            91 => assert!(shows("确认修复") && shows("左翼") && shows("37%")),
            105 => assert!(shows("状态完好") && run.phase == RunPhase::RepairHangar),
            128 => assert!(shows("确认升级") && shows("机身修复") && run.squadron[1].mod_tier == 0),
            140 => {
                assert!(run.phase == RunPhase::RouteMap && run.gold == 0);
                assert_eq!(run.squadron[1].mod_tier, 1);
                assert!(run.squadron[1].is_damaged(&run.buffs));
            }
            168 => {
                assert_eq!(run.phase, RunPhase::RouteMap);
                assert!(run.gold == 0 && !run.squadron[1].is_damaged(&run.buffs));
                assert!(run.squadron[3].is_damaged(&run.buffs));
                assert_eq!(run.active_aircraft_idx, 0);
            }
            187 => assert!(shows("挂载库") && shows("可用挂载")),
            195 => { exit.write(AppExit::Success); }
            _ => {}
        }
        if matches!(t, 60 | 70 | 81 | 91 | 105 | 128 | 159 | 187) {
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{}-{t}.png", size().0)));
        }
        return;
    }
    if std::env::args().any(|s| s == "--rack") {
        use rewards::Perk::*;
        let shows = |s: &str| texts.iter().any(|t| t.0 == s);
        let shield = rewards::Store { perk: Shield, seconds: 14.5 };
        match t {
            5 => {
                cmd.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                    std::time::Duration::from_secs_f64(1. / 60.)));
                run.start_fresh_run(STARTER_PLANES[0].into(), 125, RunPhase::Hangar);
            }
            92 => run.start_fresh_run(STARTER_PLANES[0].into(), 125, RunPhase::RouteMap),
            110 => assert!(shows("暂无挂载") && shows("返回机库")),
            125 => {
                for name in ["P-40E Warhawk","P-36C Hawk","F2A-3 Buffalo"] {
                    run.add_plane_to_squadron(name).unwrap();
                }
                run.select_squadron_idx(1);
                assert!(run.grant_perk(Magic));
                run.select_squadron_idx(2);
                assert!(run.grant_perk(Missile));
                run.select_squadron_idx(0);
                assert!(run.grant_perk(Shield));
                run.active_aircraft_mut().loadout.pod = Some(shield);
                assert!(run.grant_perk(Booster));
            }
            140 | 200 => assert!(shows("机库") && shows("挂载库")),
            149 => assert!(shows("卸下挂载") && shows("可用挂载")),
            157 => assert!(shows("安装挂载") && run.inventory.rack.contains(&shield)),
            165 => {
                assert_eq!(run.squadron[0].loadout.pod, Some(shield));
                assert!(run.inventory.rack.iter().any(|s| s.perk == Booster));
            }
            174 => assert!(shows("转移挂载") && run.squadron[1].loadout.pod.unwrap().perk == Magic),
            182 => {
                assert_eq!(run.squadron[1].loadout.pod, Some(shield));
                assert!(run.squadron[0].loadout.pod.is_none() && shows("卸下挂载"));
                assert!(run.inventory.rack.iter().any(|s| s.perk == Magic));
            }
            192 => {
                assert!(run.inventory.rack.contains(&shield) && run.squadron[1].loadout.pod.is_none());
                assert_eq!(run.inventory.rack.len(), 3);
            }
            220 => assert_eq!(run.squadron[3].loadout.pod, Some(shield)),
            234 => {
                assert_eq!(run.phase, RunPhase::RouteMap);
                assert_eq!(run.active_aircraft_idx, 0);
                assert_eq!(run.stores().count(), 4);
                assert_eq!(run.inventory.history.len(), 4);
                for perk in [Turret, Rockets, Chaff, NanoRepair, Alpha, Carbon, Tunnel, Fuel, Proximity, Stalinium, Cryo, Alloy] {
                    assert!(run.grant_perk(perk));
                }
            }
            255 => {
                assert_eq!(run.stores().count(), 8);
                assert!(shows("可用挂载") && shows("试验性喷气装置") && shows("战地纳米修复舱"));
                assert!(shows("安装挂载"));
            }
            264 => assert!(shows("卸下挂载")),
            273 => {
                assert!(run.active_aircraft().loadout.pod.is_none());
                assert!(run.inventory.rack.iter().any(|s| s.perk == NanoRepair));
                exit.write(AppExit::Success);
            }
            _ => {}
        }
        if matches!(t, 41 | 45 | 49 | 52 | 55 | 63 | 75 | 87 | 110 | 140 | 149 | 157 | 165 | 174 | 182 | 192 | 220 | 245 | 255 | 264)
            || ((36..=91).contains(&t) && std::env::args().any(|s| s == "--frames"))
        {
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{}-{t}.png", size().0)));
        }
        return;
    }
    if std::env::args().any(|s| s == "--navigation") {
        let shows = |s: &str| texts.iter().any(|t| t.0 == s);
        if t == 52 {
            assert!(shows("科技树") && shows("奖励图鉴") && !shows("奖励列表"));
        }
        if t == 68 { assert!(shows("奖励图鉴") && shows("返回")); }
        if t == 86 {
            assert!(run.phase == RunPhase::OpeningEvent && shows("机库 1/6") && shows("奖励列表"));
        }
        if t == 92 {
            use rewards::Perk::*;
            run.start_fresh_run(STARTER_PLANES[0].into(), 125, RunPhase::RouteMap);
            for (i, name) in ["P-40E Warhawk","P-36C Hawk","F2A-3 Buffalo","P-39N-0 Airacobra"].iter().enumerate() {
                run.add_plane_to_squadron(name).unwrap();
                for _ in 0..i+1 { run.squadron.last_mut().unwrap().upgrade_full_tier(); }
            }
            run.select_squadron_idx(2);
            assert!(run.grant_perk(Star));
            assert!(run.grant_perk(Missile));
            let (_, ac, damage) = player.single_mut().unwrap();
            run.on_room_cleared(&ac, &damage, 1);
            run.skip_post_combat_plane();
            for perk in [Carbon, Tunnel, Bvvd, Shield] { assert!(run.grant_perk(perk)); }
            run.active_aircraft_mut().loadout.pod.as_mut().unwrap().seconds = 18.5;
            let id = run.map.columns[0][0];
            run.map.nodes[id].tier = RoomTier::BlackMarket;
            run.enter_map_node(id);
        }
        match t {
            102 => assert!(shows("前线商店") && shows("机库 5/6") && !shows("科技树")),
            120 | 209 => assert!(shows("机库") && shows("机身修复")),
            138 | 147 => assert!(shows("已用完") && shows("已替换") && !shows("奖励图鉴")),
            171 => assert!(shows("战役地图")),
            191 => assert!(shows("金币明细") && shows("战斗胜利")),
            199 => assert!(shows("前线商店") && run.squadron.len()==5),
            225 => {
                assert!(shows("前线商店") && run.active_aircraft_idx == 2);
                assert!(run.grant_perk(rewards::Perk::Booster));
                run.leave_black_market();
                let next = run.reachable_nodes()[0];
                run.map.nodes[next].tier = RoomTier::Skirmish;
                assert!(run.enter_map_node(next));
                assert_eq!(run.phase, RunPhase::Briefing);
            }
            241 => assert!(shows("装卸挂载") && shows("机库 5/6")),
            246 => {
                assert!(shows("奖励列表") && shows("下一页"));
                assert_eq!(run.active_aircraft().loadout.pod.is_some(), run.active_aircraft_idx != 2);
            }
            251 => assert!(shows("上一页") && shows("已替换")),
            257 | 275 => assert!(shows("出击简报") && shows("更换战机") && run.phase == RunPhase::Briefing),
            267 => assert!(shows("选择战机") && shows("确认选机")),
            293 => {
                assert_eq!(run.phase, RunPhase::InCombat);
                assert!(!shows("奖励列表") && !shows("机库 5/6"));
                exit.write(AppExit::Success);
            }
            _ => {}
        }
        if matches!(t, 52 | 60 | 68 | 86 | 102 | 109 | 120 | 138 | 147 | 171 | 191 | 241 | 246 | 251 | 267 | 275) {
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{}-{t}.png", size().0)));
        }
        return;
    }
    if std::env::args().any(|s| s == "--market") {
        if t == 50 {
            run.start_fresh_run(STARTER_PLANES[0].into(), 123, RunPhase::RouteMap);
            let first = run.map.columns[0][0];
            run.map.nodes[first].tier = RoomTier::BlackMarket;
            for name in ["P-40E Warhawk", "P-36C Hawk", "F2A-3 Buffalo", "P-39N-0 Airacobra"] {
                run.add_plane_to_squadron(name).unwrap();
            }
            for (i, ac) in run.squadron.iter_mut().enumerate() {
                for _ in 0..i { ac.upgrade_full_tier(); }
            }
            run.unlocked_tech_rank = 2;
            run.gold = 620;
            assert!(run.enter_map_node(first));
            for (slot, (perk, price)) in [(rewards::Perk::Carbon, 85), (rewards::Perk::Shield, 65),
                (rewards::Perk::Bvvd, 105)].into_iter().enumerate() {
                run.shop.reward_offers[slot] = ShopRewardOffer { perk, price, purchased: false };
            }
        }
        let shows = |s: &str| texts.iter().any(|t| t.0 == s);
        match t {
            90 => {
                assert!(shows("机库 5/6") && shows("升级飞机") && shows("删除飞机") && !shows("<  A"));
                assert_eq!(run.shop.plane_offers.len(), 3);
                assert_eq!(run.shop.reward_offers.len(), 3);
                for o in &run.shop.reward_offers { assert!(shows(o.perk.entry().name)); }
            }
            103 => assert!(shows("确认购买   123 G") && !run.hangar_full() && run.gold == 620),
            112 | 126 => {
                assert!(run.hangar_full() && run.shop.plane_offers[0].purchased);
                assert!(!run.shop.plane_offers[1].purchased && !run.shop.reward_offers[0].purchased);
                assert_eq!(run.gold, 620 - run.shop.plane_offers[0].price);
                if t == 126 { assert!(shows("安装奖励") && shows("购买安装   85 G")); }
            }
            134 | 141 => {
                let o = run.shop.reward_offers[0];
                assert!(shows("前线商店") && o.purchased && run.equipped(&run.squadron[1], o.perk));
                assert!(!run.equipped(run.active_aircraft(), o.perk));
                assert_eq!(run.active_aircraft_idx, 5);
            }
            152 => assert!(shows("已满级") && shows("机身修复") && run.squadron[4].mod_tier == 4),
            159 => {
                assert!(shows("确认升级   90 G") && shows("机库 6/6"));
                assert_eq!(run.squadron[1].mod_tier, 1);
                assert_eq!(run.gold, 620 - run.shop.plane_offers[0].price - 85);
            }
            167 => {
                assert!(shows("前线商店") && run.squadron[1].mod_tier == 2);
                assert_eq!(run.gold, 620 - run.shop.plane_offers[0].price - 85 - 90);
                assert_eq!(run.active_aircraft_idx, 5);
            }
            180 | 198 => assert!(shows("删除飞机   45 G") && run.hangar_full() && run.removals_purchased == 0),
            190 => assert!(shows("确认删除这架飞机？") && run.active_aircraft_idx == 5),
            212 => {
                assert!(shows("机库 5/6") && shows("前线商店") && run.removals_purchased == 1);
                assert!(!run.squadron.iter().any(|ac| ac.mod_tier == 4));
                assert_eq!(run.gold, 620 - run.shop.plane_offers[0].price - 85 - 90 - 45);
            }
            225 => {
                assert!(run.hangar_full() && run.shop.plane_offers[1].purchased);
                run.gold = 30;
            }
            243 => assert!(shows("金币不足") && run.gold == 30 && run.active_aircraft().mod_tier == 0),
            259 => {
                assert_eq!(run.phase, RunPhase::RouteMap);
                let (_, ac, damage) = player.single_mut().unwrap();
                run.on_room_cleared(&ac, &damage, 1);
            }
            271 => {
                assert!(run.hangar_full() && run.phase == RunPhase::PostCombatReward);
                assert!(shows("机库已满"));
            }
            277 => assert!(shows("确认回收") && run.phase == RunPhase::PostCombatReward),
            286 => {
                assert!(run.hangar_full() && run.phase == RunPhase::RouteMap);
                exit.write(AppExit::Success);
            }
            _ => {}
        }
        if matches!(t, 90 | 103 | 126 | 152 | 159 | 167 | 180 | 190 | 212 | 230 | 243 | 271 | 277) {
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{}-{t}.png", size().0)));
        }
        return;
    }
    // --coach exercises the real HUD and flight AI against a staged pursuit.
    // Only the opponent's trajectory is scripted, never the guidance itself.
    if std::env::args().any(|s| s == "--coach") {
        if t == 50 {
            cmd.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1. / 60.),
            ));
            run.quick_sortie("P-40E Warhawk".into(), 123);
        }
        if (110..=625).contains(&t) {
            let (tf, plane, _) = player.single_mut().unwrap();
            let (mut foe, mut ac) = enemies.get_mut(state.bot_entity.unwrap()).unwrap();
            let (offset, gain) = match t {
                ..=315 => (Vec3::new(-90., 10., 330.), 8.),
                316..=520 => (Vec3::new(-55., 10., 190.), 44.),
                _ => (Vec3::new(-60., 20., -240.), 32.),
            };
            foe.translation = tf.translation + tf.rotation * offset;
            foe.rotation = tf.rotation;
            ac.velocity = plane.velocity + tf.rotation * Vec3::NEG_Z * gain;
        }
        let expected = match t {
            270 => Some(("向左急转", "Break left")),
            450 => Some(("桶滚诱超", "Barrel roll")),
            600 => Some(("抢尾反击", "Reverse")),
            _ => None,
        };
        if let Some((zh, en)) = expected {
            assert!(texts.iter().any(|s| s.0 == zh || s.0 == en), "Missing {zh} at frame {t}");
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("coach-{}-{t}.png", size().0)));
        }
        if t == 625 {
            exit.write(AppExit::Success);
        }
        return;
    }
    let bvvd = std::env::args().any(|s| s == "--bvvd");
    if bvvd || std::env::args().any(|s| s == "--plain-kill") {
        if t == 50 {
            cmd.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1. / 60.),
            ));
            run.quick_sortie("I-153 M-62".into(), 123);
            run.inventory = Default::default();
            run.active_aircraft_mut().loadout = Default::default();
            if bvvd {
                assert!(run.grant_perk(rewards::Perk::Bvvd));
            }
        }
        if t == 115 {
            assert_eq!(run.phase, RunPhase::InCombat);
            assert_eq!(run.objective, Objective::Intercept);
            let leader = state.bot_entity.unwrap();
            let (tf, _, _) = player.single_mut().unwrap();
            let (mut foe, _) = enemies.get_mut(leader).unwrap();
            foe.translation = tf.translation + tf.rotation * Vec3::new(10., -5., -280.);
            let mut damage = damage::DamageModel::new(100.);
            damage.apply_damage(damage::AircraftPart::Fuselage, 500.);
            cmd.entity(leader).insert(damage);
        }
        let end = if bvvd { 295 } else { 202 };
        if t > 115 && t <= end {
            assert_eq!(run.phase, RunPhase::InCombat);
            assert_eq!(feedback.kill_notice.bvvd, bvvd);
            assert!(feedback.kill_notice.remaining > 0.);
            assert_eq!(run.rooms_cleared, 0);
            assert_eq!(run.pending_victory, Some(1));
            assert!(texts.iter().any(|t| t.0 == "任务完成"));
            assert_eq!(*banner.single().unwrap() != Visibility::Hidden, bvvd);
            assert_eq!(texts.iter().any(|t| t.0.contains("击落  /")), !bvvd);
        }
        if matches!(t, 110 | 140) || t == end - 10 || t == end + 20 {
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{}-{t}.png", size().0)));
        }
        if t == end + 20 {
            assert_eq!(run.phase, RunPhase::PostCombatReward);
            assert_eq!(run.rooms_cleared, 1);
            assert_eq!(run.kills, 1);
            assert!(run.pending_victory.is_none());
            assert!(feedback.kill_notice.remaining <= 0.);
            assert_eq!(*banner.single().unwrap(), Visibility::Hidden);
        }
        if t == end + 31 {
            exit.write(AppExit::Success);
        }
        return;
    }
    if std::env::args().any(|s| s=="--perks") {
        use rewards::Perk::*;
        if t==100 {
            assert!(texts.iter().any(|s|s.0=="奖励图鉴"));
            cmd.spawn(Screenshot::image(target.0.clone())).observe(save_to_disk(format!("{}-{t}.png",size().0)));
        }
        if t==245 {
            run.select_squadron_idx(0);
            run.hangar_selected_uid=Some(run.active_aircraft().uid);
            for p in [Alpha,Carbon,Star,Shield] {assert!(run.grant_perk(p));}
        }
        if t==256 {
            assert!(texts.iter().any(|s|s.0.contains("30.0 s")));
        }
        if t==261 {
            cmd.spawn(Screenshot::image(target.0.clone())).observe(save_to_disk(format!("{}-{t}.png",size().0)));
        }
        if t==490 {
            assert_eq!(run.phase, RunPhase::RouteMap);
            run.inventory=Default::default();
            run.active_aircraft_mut().loadout=Default::default();
            for p in [Star,Alpha,Booster] { assert!(run.grant_perk(p)); }
        }
        if t==501 && std::env::args().any(|s|s=="--combat") {
            let (_,ac,_) = player.single_mut().unwrap();
            assert!(ac.kit.boosting() && ac.kit.unlocked && run.time_stopped());
        }
        if t==534 && std::env::args().any(|s|s=="--combat") {
            let (_,ac,_) = player.single_mut().unwrap();
            assert!(ac.kit.pod.is_none());
        }
    }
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
            .take(HANGAR_CAPACITY - 1)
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
            salvage_gold: 0,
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
    if std::env::args().any(|s| s == "--zh-names") {
        let expected: &[&str] = match t {
            110 => &["P-36A 鹰", "亨克尔 He 112 B-0", "Ki-27 九七式乙型", "飓风 Mk I/L", "I-153 M-62 海鸥"],
            183 => &["P-38E 闪电", "P-51 野马"],
            197 => &["F-14B 雄猫"],
            235 | 274 => &["P-39N-0 空中眼镜蛇"],
            391 => {
                // The market compares stock to the active aircraft, which can be a reserve.
                let current = openthunder::planes::display_name(&run.player_plane, true);
                assert!(texts.iter().any(|t| t.0.contains("当前战机") && t.0.contains(current)));
                &["P-38G-1 闪电", "P-51 野马", "P-51C-10 野马"]
            }
            404 | 495 | 510 | 530 => &["P-36A 鹰"],
            546 => &["梅塞施密特 Bf 109 E-4", "雅克-1B"],
            _ => &[],
        };
        for name in expected {
            assert!(texts.iter().any(|t| t.0.contains(name)), "Missing {name} at frame {t}");
        }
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
                run.add_plane_to_squadron(name).unwrap();
            }
            run.unlocked_tech_rank = 2;
        }
        run.enter_map_node(id);
        if t == 364 && std::env::args().any(|s|s=="--perks") {
            for seed in 0..1024 {
                if run.active_event.as_ref().unwrap().choices.len()==4 {break;}
                run.start_fresh_run(STARTER_PLANES[0].into(),seed,RunPhase::RouteMap);
                let start=run.map.columns[0][0];
                run.map.nodes[start].tier=RoomTier::Event;
                run.enter_map_node(start);
            }
            assert_eq!(run.active_event.as_ref().unwrap().choices.len(),4);
        }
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
    if t >= 520 {
        review_prints(&mut cmd, &target, IDS, t - 520, "prints");
    }
    if t == 602 {
        exit.write(AppExit::Success);
    }
}

fn review_prints(
    cmd: &mut Commands,
    target: &ReviewTarget,
    ids: &[&'static str],
    t: u32,
    label: &str,
) {
    for (idx, group) in ids.chunks(16).enumerate() {
        let start = 32 + idx as u32 * 13;
        if t == start {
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
                for id in group {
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
        if t == start + 10 {
            cmd.spawn(Screenshot::image(target.0.clone()))
                .observe(save_to_disk(format!("{}-{label}-{}.png", size().0, idx + 1)));
        }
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
