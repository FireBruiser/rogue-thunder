//! The gun boresight crosshair and the mouse-aim reticle.
//!
//! * **Gun crosshair**: projects where the aircraft's nose/guns actually point
//!   in 3D space (1000 m ahead), using the **same-frame** camera transform so it
//!   never lags by a frame, and hides cleanly when behind the camera.
//! * **Mouse-aim reticle**: projects the world-space `MouseAim` direction onto
//!   the viewport (centred in normal flight; stays anchored in world space during
//!   `C` free-look). It is a pure display element and **never overwrites**
//!   `MouseAim::target`.

use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow, Window};

use crate::aircraft::PlayerControlled;
use crate::camera::{CameraSet, ChaseCamera};
use crate::flight::MouseAim;
use crate::menu::GameMenu;

/// How far along the guns to project the crosshair (metres).
const GUN_RANGE: f32 = 1000.0;

#[derive(Component)]
struct Crosshair;

/// The mouse-aim reticle showing the desired direction of flight.
#[derive(Component)]
struct AimCursor;

pub struct CrosshairPlugin;

impl Plugin for CrosshairPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_crosshair).add_systems(
            Update,
            (
                // Strictly after CameraSet so both overlays project with this
                // frame's final camera & aircraft transforms (zero 1-frame lag).
                update_crosshair.after(CameraSet),
                update_aim_cursor.after(CameraSet),
                manage_cursor,
            ),
        );
    }
}

fn spawn_crosshair(mut commands: Commands) {
    let color = Color::srgba(0.95, 1.0, 0.90, 0.90);

    // Gun boresight crosshair (where the aircraft nose is actually pointing).
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: px(28),
                height: px(28),
                ..default()
            },
            GlobalZIndex(5),
            Crosshair,
        ))
        .with_children(|reticle| {
            // Left / right bars with an open centre so it doesn't obscure distant planes.
            reticle.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    top: px(13),
                    width: px(9),
                    height: px(2),
                    ..default()
                },
                BackgroundColor(color),
            ));
            reticle.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(19),
                    top: px(13),
                    width: px(9),
                    height: px(2),
                    ..default()
                },
                BackgroundColor(color),
            ));
            // Top / bottom bars.
            reticle.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(13),
                    top: px(0),
                    width: px(2),
                    height: px(9),
                    ..default()
                },
                BackgroundColor(color),
            ));
            reticle.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(13),
                    top: px(19),
                    width: px(2),
                    height: px(9),
                    ..default()
                },
                BackgroundColor(color),
            ));
            // Centre dot.
            reticle.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(12),
                    top: px(12),
                    width: px(4),
                    height: px(4),
                    ..default()
                },
                BackgroundColor(Color::srgba(1.0, 0.85, 0.3, 0.95)),
            ));
        });

    // Mouse-aim reticle: War Thunder style crisp white aiming ring/frame.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                width: px(32),
                height: px(32),
                border: UiRect::all(px(2)),
                ..default()
            },
            BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.88)),
            GlobalZIndex(6),
            AimCursor,
        ))
        .with_children(|ring| {
            ring.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(13),
                    top: px(13),
                    width: px(2),
                    height: px(2),
                    ..default()
                },
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.9)),
            ));
        });
}

/// The world point the guns are aimed at, [`GUN_RANGE`] metres along the nose.
fn gun_point(translation: Vec3, rotation: Quat) -> Vec3 {
    translation + (rotation * Vec3::NEG_Z) * GUN_RANGE
}

/// Prefer the live same-frame `Transform` (no 1-frame `GlobalTransform` lag);
/// fall back to `GlobalTransform` for headless tests that don't spawn `Transform`.
fn effective_camera_global(
    transform: Option<&Transform>,
    global: &GlobalTransform,
) -> GlobalTransform {
    transform.map(|t| GlobalTransform::from(*t)).unwrap_or(*global)
}

/// Put the gun crosshair wherever the aircraft's nose is pointing in 3D space.
/// Hides cleanly when the nose points behind the camera (e.g. looking back).
fn update_crosshair(
    run: Option<Res<crate::roguelike::RoguelikeRun>>,
    aircraft: Query<&Transform, (With<PlayerControlled>, Without<ChaseCamera>)>,
    camera: Query<(&Camera, Option<&Transform>, &GlobalTransform), With<ChaseCamera>>,
    mut crosshair: Query<&mut Node, With<Crosshair>>,
) {
    let Ok(mut node) = crosshair.single_mut() else {
        return;
    };
    if run.as_deref().is_some_and(|r| r.is_ui_open()) {
        node.display = Display::None;
        return;
    }
    let Ok(aircraft) = aircraft.single() else {
        node.display = Display::None;
        return;
    };
    let Ok((camera, cam_tf, cam_global_fallback)) = camera.single() else {
        node.display = Display::None;
        return;
    };
    let cam_global = effective_camera_global(cam_tf, cam_global_fallback);
    let point = gun_point(aircraft.translation, aircraft.rotation);
    let in_front = (point - cam_global.translation()).dot(cam_global.forward().as_vec3()) > 0.0;
    if !in_front {
        node.display = Display::None;
        return;
    }
    let Ok(screen) = camera.world_to_viewport(&cam_global, point) else {
        node.display = Display::None;
        return;
    };
    if let Some(size) = camera.logical_viewport_size() {
        if screen.x < -32.0
            || screen.x > size.x + 32.0
            || screen.y < -32.0
            || screen.y > size.y + 32.0
        {
            node.display = Display::None;
            return;
        }
    }
    node.left = px(screen.x - 14.0);
    node.top = px(screen.y - 14.0);
    node.display = Display::Flex;
}

/// Half the aim reticle's size in pixels (32x32).
const AIM_CURSOR_HALF: f32 = 16.0;

/// Project the world-space `MouseAim` direction onto the screen.
/// Pure visualisation — never mutates `MouseAim::target`.
fn update_aim_cursor(
    mouse_aim: Res<MouseAim>,
    run: Option<Res<crate::roguelike::RoguelikeRun>>,
    camera: Query<(&Camera, Option<&Transform>, &GlobalTransform), With<ChaseCamera>>,
    mut cursor: Query<&mut Node, With<AimCursor>>,
) {
    let Ok(mut node) = cursor.single_mut() else {
        return;
    };
    if run.as_deref().is_some_and(|r| r.is_ui_open()) {
        node.display = Display::None;
        return;
    }
    let Ok((camera, cam_tf, cam_global_fallback)) = camera.single() else {
        node.display = Display::None;
        return;
    };
    if !mouse_aim.engaged || mouse_aim.target == Vec3::ZERO {
        node.display = Display::None;
        return;
    }
    let cam_global = effective_camera_global(cam_tf, cam_global_fallback);
    let dir = mouse_aim.target.normalize_or_zero();
    if dir.dot(cam_global.forward().as_vec3()) <= 0.0 {
        node.display = Display::None;
        return;
    }
    let point = cam_global.translation() + dir * 1000.0;
    let Ok(screen) = camera.world_to_viewport(&cam_global, point) else {
        node.display = Display::None;
        return;
    };
    if let Some(size) = camera.logical_viewport_size() {
        if screen.x < -AIM_CURSOR_HALF
            || screen.x > size.x + AIM_CURSOR_HALF
            || screen.y < -AIM_CURSOR_HALF
            || screen.y > size.y + AIM_CURSOR_HALF
        {
            node.display = Display::None;
            return;
        }
    }

    node.left = px(screen.x - AIM_CURSOR_HALF);
    node.top = px(screen.y - AIM_CURSOR_HALF);
    node.display = Display::Flex;
}

/// Hide and lock the OS cursor while flying so the mouse is relative, and
/// release it while any menu / Roguelike UI overlay is open or unfocused.
fn manage_cursor(
    menu: Res<GameMenu>,
    spawn_state: Option<Res<crate::spawn_menu::SpawnState>>,
    run: Option<Res<crate::roguelike::RoguelikeRun>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cursors: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    let Ok(mut cursor) = cursors.single_mut() else {
        return;
    };
    let focused = windows.single().map(|window| window.focused).unwrap_or(false);
    let overlay_open = menu.open
        || spawn_state.as_deref().is_some_and(|s| s.choosing)
        || run.as_deref().is_some_and(|r| r.is_ui_open());
    let captured = should_capture_cursor(focused, overlay_open);
    cursor.visible = !captured;
    cursor.grab_mode = if captured {
        CursorGrabMode::Locked
    } else {
        CursorGrabMode::None
    };
}

/// Only capture the mouse while the game window owns focus and no menu is open.
fn should_capture_cursor(window_focused: bool, menu_open: bool) -> bool {
    window_focused && !menu_open
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::{CameraProjection, PerspectiveProjection, RenderTargetInfo};

    #[test]
    fn cursor_capture_follows_window_focus_and_menu() {
        let mut app = App::new();
        app.init_resource::<GameMenu>()
            .add_systems(Update, manage_cursor);
        let entity = app
            .world_mut()
            .spawn((
                Window {
                    focused: false,
                    ..default()
                },
                CursorOptions::default(),
                PrimaryWindow,
            ))
            .id();

        app.update();
        {
            let cursor = app.world().get::<CursorOptions>(entity).unwrap();
            assert!(cursor.visible, "unfocused window must show the system cursor");
            assert_eq!(cursor.grab_mode, CursorGrabMode::None);
        }

        app.world_mut().get_mut::<Window>(entity).unwrap().focused = true;
        app.update();
        {
            let cursor = app.world().get::<CursorOptions>(entity).unwrap();
            assert!(!cursor.visible, "focused flying hides the system cursor");
            assert_eq!(cursor.grab_mode, CursorGrabMode::Locked);
        }

        app.world_mut().get_mut::<Window>(entity).unwrap().focused = false;
        app.update();
        {
            let cursor = app.world().get::<CursorOptions>(entity).unwrap();
            assert!(cursor.visible);
            assert_eq!(cursor.grab_mode, CursorGrabMode::None);
        }

        app.world_mut().get_mut::<Window>(entity).unwrap().focused = true;
        app.world_mut().resource_mut::<GameMenu>().open = true;
        app.update();
        let cursor = app.world().get::<CursorOptions>(entity).unwrap();
        assert!(cursor.visible);
        assert_eq!(cursor.grab_mode, CursorGrabMode::None);
    }

    const SCREEN: UVec2 = UVec2::new(1280, 720);

    fn projection(fov: f32) -> PerspectiveProjection {
        PerspectiveProjection {
            fov,
            aspect_ratio: SCREEN.x as f32 / SCREEN.y as f32,
            ..default()
        }
    }

    fn spawn_camera(
        app: &mut App,
        translation: Vec3,
        rotation: Quat,
        projection: PerspectiveProjection,
    ) {
        let mut camera = Camera::default();
        camera.computed.clip_from_view = projection.get_clip_from_view();
        camera.computed.target_info = Some(RenderTargetInfo {
            physical_size: SCREEN,
            scale_factor: 1.0,
        });
        let tf = Transform::from_translation(translation).with_rotation(rotation);
        app.world_mut()
            .spawn((camera, tf, GlobalTransform::from(tf), ChaseCamera));
    }

    fn spawn_aircraft(app: &mut App, rotation: Quat) -> Entity {
        app.world_mut()
            .spawn((
                Transform::from_translation(Vec3::ZERO).with_rotation(rotation),
                PlayerControlled,
            ))
            .id()
    }

    fn spawn_crosshair_node(app: &mut App) -> Entity {
        app.world_mut().spawn((Node::default(), Crosshair)).id()
    }

    fn node_px(app: &App, entity: Entity) -> (f32, f32) {
        let node = app.world().get::<Node>(entity).unwrap();
        let (Val::Px(left), Val::Px(top)) = (node.left, node.top) else {
            panic!("the node position should be set in pixels");
        };
        (left, top)
    }

    #[test]
    fn the_crosshair_sits_on_the_gun_direction() {
        let mut app = App::new();
        app.add_systems(Update, update_crosshair);

        spawn_aircraft(&mut app, Quat::IDENTITY);
        spawn_camera(
            &mut app,
            Vec3::new(0.0, 0.0, 18.0),
            Quat::IDENTITY,
            projection(std::f32::consts::FRAC_PI_4),
        );
        let crosshair = spawn_crosshair_node(&mut app);

        app.update();

        let (left, top) = node_px(&app, crosshair);
        assert!((left - 626.0).abs() < 1.0, "left = {left}");
        assert!((top - 346.0).abs() < 1.0, "top = {top}");
    }

    #[test]
    fn the_crosshair_follows_the_nose() {
        let mut app = App::new();
        app.add_systems(Update, update_crosshair);

        spawn_aircraft(&mut app, Quat::from_rotation_y(-0.3));
        spawn_camera(
            &mut app,
            Vec3::new(0.0, 0.0, 18.0),
            Quat::IDENTITY,
            projection(std::f32::consts::FRAC_PI_4),
        );
        let crosshair = spawn_crosshair_node(&mut app);

        app.update();

        let (left, _) = node_px(&app, crosshair);
        assert!(
            left > 626.0 + 10.0,
            "the crosshair should follow the nose right, left = {left}"
        );
    }

    #[test]
    fn the_crosshair_hides_when_looking_backward() {
        let mut app = App::new();
        app.add_systems(Update, update_crosshair);

        // Aircraft pointing north (-Z), camera looking south (+Z).
        spawn_aircraft(&mut app, Quat::IDENTITY);
        spawn_camera(
            &mut app,
            Vec3::new(0.0, 0.0, -18.0),
            Quat::from_rotation_y(std::f32::consts::PI),
            projection(std::f32::consts::FRAC_PI_4),
        );
        let crosshair = spawn_crosshair_node(&mut app);

        app.update();

        assert_eq!(
            app.world().get::<Node>(crosshair).unwrap().display,
            Display::None,
            "crosshair must hide when guns point behind the camera"
        );
    }

    #[test]
    fn the_crosshair_stays_on_the_guns_when_the_camera_orbits() {
        let mut app = App::new();
        app.add_systems(Update, update_crosshair);

        spawn_aircraft(&mut app, Quat::IDENTITY);
        spawn_camera(
            &mut app,
            Vec3::new(0.0, 0.0, 18.0),
            Quat::from_rotation_y(0.4),
            projection(std::f32::consts::FRAC_PI_4),
        );
        let crosshair = spawn_crosshair_node(&mut app);

        app.update();

        let (left, _) = node_px(&app, crosshair);
        assert!(
            left > 626.0 + 10.0,
            "the crosshair should leave the screen centre, left = {left}"
        );
    }

    /// Regression test: the aim cursor overlay must NEVER overwrite or clamp
    /// `MouseAim::target` when the view is zoomed or looking away in free-look.
    #[test]
    fn offscreen_aim_cursor_hides_without_corrupting_mouse_aim_target() {
        let mut app = App::new();
        app.init_resource::<MouseAim>()
            .add_systems(Update, update_aim_cursor);

        spawn_camera(
            &mut app,
            Vec3::new(0.0, 0.0, 18.0),
            Quat::IDENTITY,
            projection(0.32),
        );
        let cursor = app.world_mut().spawn((Node::default(), AimCursor)).id();

        let original_target = Quat::from_rotation_y(-0.9) * Vec3::NEG_Z;
        {
            let mut aim = app.world_mut().resource_mut::<MouseAim>();
            aim.engaged = true;
            aim.target = original_target;
        }

        app.update();

        assert_eq!(
            app.world().get::<Node>(cursor).unwrap().display,
            Display::None,
            "offscreen aim reticle should simply hide"
        );
        let after = app.world().resource::<MouseAim>().target;
        assert!(
            (after - original_target).length() < 1e-6,
            "UI overlay must NEVER overwrite MouseAim::target: {original_target:?} -> {after:?}"
        );
    }

    #[test]
    fn an_on_screen_aim_is_displayed_and_not_modified() {
        let mut app = App::new();
        app.init_resource::<MouseAim>()
            .add_systems(Update, update_aim_cursor);

        spawn_camera(
            &mut app,
            Vec3::new(0.0, 0.0, 18.0),
            Quat::IDENTITY,
            projection(0.32),
        );
        let cursor = app.world_mut().spawn((Node::default(), AimCursor)).id();

        let target = Quat::from_rotation_y(-0.05) * Vec3::NEG_Z;
        {
            let mut aim = app.world_mut().resource_mut::<MouseAim>();
            aim.engaged = true;
            aim.target = target;
        }

        app.update();

        assert_eq!(
            app.world().get::<Node>(cursor).unwrap().display,
            Display::Flex
        );
        let after = app.world().resource::<MouseAim>().target;
        assert!(
            (after - target).length() < 1e-6,
            "a centred aim should not move, was {target:?}, now {after:?}"
        );
    }
}
