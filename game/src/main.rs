//! ROGUE THUNDER 肉鸽雷霆 — a War Thunder "Air Realistic Battle"-style flight prototype.
//!
//! Run with `cargo run --release` (or `cargo run`).

#![cfg_attr(all(windows, feature = "standalone", not(test)), windows_subsystem = "windows")]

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
mod lithograph;
mod match_client;
mod menu;
mod models;
mod net;
mod p0_probe;
mod pilot;
mod pilot_assist;
mod rewards;
mod roguelike;
mod roguelike_ui;
mod spawn_menu;
mod spotting;
mod targets;
mod ui_theme;
mod vfx;
mod world;
mod wt_aircraft_anim;
mod wt_assets;
mod wt_audio;
mod wt_extractor;
mod wt_lighting;
mod wt_map_ui;
mod wt_maps;
mod wt_resource_selector;
mod wt_vfx;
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
    // Window mode & War Thunder resource path come from persistent settings + first-launch auto-selector.
    let mut settings = Settings::load_or_create();
    if wt_resource_selector::initialize_startup_wt_source(&mut settings)
        == wt_resource_selector::StartupFlow::ExitRequested
    {
        return;
    }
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
    app
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: if p0_probe::enabled() {
                    "ROGUE THUNDER 肉鸽雷霆 - P0".to_string()
                } else {
                    "ROGUE THUNDER 肉鸽雷霆".to_string()
                },
                resolution: (1280, 720).into(),
                mode,
                ..default()
            }),
            ..default()
        }))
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
        .add_plugins(audio::FlightAudioPlugin)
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
            wt_resource_selector::WtResourceGuardPlugin,
            wt_maps::WtMapsPlugin,
            wt_map_ui::WtMapUiPlugin,
            wt_vfx::WtVfxPlugin,
            wt_lighting::WtLightingPlugin,
            wt_weather::WtWeatherPlugin,
        ))
        .run();
}
