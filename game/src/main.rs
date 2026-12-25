//! OpenThunder — a War Thunder "Air Realistic Battle"-style flight prototype.
//!
//! A small flight prototype: several aircraft, a simple map, a physical flight
//! model with stalls, and a per-section damage model. There is no combat yet.
//!
//! Run with `cargo run --release` (or `cargo run`).

mod ai;
mod ai_arena;
mod aircraft;
mod audio;
mod camera;
mod combat;
mod crosshair;
mod damage;
mod death_replay;
mod europe_briefing;
mod flight;
mod hud;
mod match_client;
mod menu;
mod models;
mod net;
mod p0_probe;
mod pilot;
mod pilot_assist;
mod roguelike;
mod roguelike_ui;
mod spawn_menu;
mod spotting;
mod targets;
mod ui_theme;
mod vfx;
mod world;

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

    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: if p0_probe::enabled() {
                    "Flight Roguelike - P0 Probe".to_string()
                } else if p0_probe::instant_combat_enabled() {
                    "Flight Roguelike".to_string()
                } else {
                    "OpenThunder — Air RB Prototype".to_string()
                },
                resolution: (1280, 720).into(),
                mode,
                ..default()
            }),
            ..default()
        }))
        // Warm sunlit Pacific sky colour, matching distance fog in `camera.rs`.
        .insert_resource(ClearColor(Color::srgb(0.42, 0.64, 0.88)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.76, 0.84, 0.96),
            brightness: 620.0,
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
        .add_plugins(vfx::VfxPlugin)
        .add_plugins(audio::FlightAudioPlugin)
        .add_plugins(ai::FighterAiPlugin)
        .add_plugins(pilot_assist::PilotAssistPlugin)
        .add_plugins(roguelike::RoguelikePlugin)
        .add_plugins(europe_briefing::EuropeBriefingPlugin)
        .add_plugins(death_replay::DeathReplayPlugin)
        .add_plugins(roguelike_ui::RoguelikeUiPlugin)
        .add_plugins(p0_probe::P0Plugin)
        .add_plugins(models::ModelsPlugin)
        .run();
}
