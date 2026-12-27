//! Artwork and layout used by the dynamic flight instruments and coach strip.
pub(crate) use crate::roguelike_ui::poster::{at, block, sprite};
use crate::{roguelike_ui::air_art, ui_theme::*};
use bevy::prelude::*;

// Tint only the backing artwork. Keep type, gauge fills and contacts bright.
pub(crate) fn panel(image: &Handle<Image>) -> ImageNode {
    sprite(image, Color::WHITE.with_alpha(0.77))
}

pub(crate) fn ink_shadow() -> TextShadow {
    TextShadow {
        offset: Vec2::new(0., 1.),
        color: INK.with_alpha(0.85),
    }
}

#[derive(Resource)]
pub(crate) struct Instruments {
    pub flight: Handle<Image>,
    pub tape: Handle<Image>,
    pub damage: Handle<Image>,
    pub scope: Handle<Image>,
    pub sight: Handle<Image>,
    pub slash: Handle<Image>,
    pub target: Handle<Image>,
    pub tag: Handle<Image>,
    pub leader: Handle<Image>,
    pub ammo: Handle<Image>,
    pub coach: Handle<Image>,
    pub parts: [Handle<Image>; 6],
    pub outline: Handle<Image>,
    track: Handle<Image>,
    fill: Handle<Image>,
}
pub(super) fn load(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    macro_rules! art {
        ($file:literal) => {
            images.add(air_art::decode(include_bytes!(concat!(
                "../art/hud/",
                $file,
                ".png"
            ))))
        };
    }
    commands.insert_resource(Instruments {
        flight: art!("flight"),
        tape: art!("tape"),
        damage: art!("damage"),
        scope: art!("scope"),
        sight: art!("sight"),
        slash: art!("slash"),
        target: art!("target"),
        tag: art!("tag"),
        leader: art!("leader"),
        ammo: art!("ammo"),
        coach: art!("coach"),
        parts: [
            art!("body"),
            art!("left"),
            art!("right"),
            art!("engine"),
            art!("tail"),
            art!("pilot"),
        ],
        outline: art!("outline"),
        track: art!("track"),
        fill: art!("fill"),
    });
}

// 1280 x 720 design units. Anchor to the nearest edge and scale text at its
// rendered size so the numerals stay sharp on larger or ultrawide screens.
#[derive(Component, PartialEq)]
pub(crate) struct Dock(pub f32, pub f32, pub f32, pub f32);
pub(crate) const COACH_DOCK: Dock = Dock(0., -18., 827., 67.);
pub(super) const OBJECTIVE_DOCK: Dock = Dock(0., 12., 361., 36.);
/// Just below the coach alerts and clear of the aiming point.
pub(super) const BVVD_DOCK: Dock = Dock(0., 151., 566., 72.);
impl Dock {
    pub(crate) fn hit(cjk: bool) -> Self {
        Self(0., 410., if cjk { 295. } else { 421. }, 34.)
    }
    pub(super) fn kill(cjk: bool) -> Self {
        // Share the portrait banner's center line, with room for long bailout reasons.
        let height = 56.;
        let top = BVVD_DOCK.1 + (BVVD_DOCK.3 - height) * 0.5;
        Self(0., top, if cjk { 434. } else { 566. }, height)
    }
    pub(crate) fn rect(&self, view: Vec2, s: f32) -> Rect {
        let x = if self.0 < 0. {
            view.x + (self.0 - self.2) * s
        } else if self.0 == 0. {
            (view.x - self.2 * s) * 0.5
        } else {
            self.0 * s
        };
        let y = if self.1 < 0. {
            view.y + (self.1 - self.3) * s
        } else if self.1 >= 360. {
            // Messages below the gunsight follow the optical center on taller displays.
            view.y * 0.5 + (self.1 - 360.) * s
        } else {
            self.1 * s
        };
        Rect::from_corners(Vec2::new(x, y), Vec2::new(x + self.2 * s, y + self.3 * s))
    }
}
pub(crate) fn scale(view: Vec2) -> f32 {
    let base = (view.x / 1280.).min(view.y / 720.);
    // Leave small CJK captions more room at 720p than at 1080p and above.
    let t = ((base - 1.) / 0.5).clamp(0., 1.);
    base * (0.90 - 0.08 * t)
}
#[derive(Component, PartialEq)]
pub(crate) struct PointSize(pub f32);

pub(super) fn resize(
    camera: Query<&Camera, With<crate::camera::ChaseCamera>>,
    mut prev: Local<Vec2>,
    mut docks: Query<(Ref<Dock>, &mut Node)>,
    mut fonts: Query<(Ref<PointSize>, &mut TextFont)>,
) {
    let Some(view) = camera.single().ok().and_then(Camera::logical_viewport_size) else {
        return;
    };
    if view.min_element() <= 0. {
        return;
    }
    let resized = *prev != view;
    *prev = view;
    let s = scale(view);
    for (dock, mut node) in &mut docks {
        if !resized && !dock.is_changed() {
            continue;
        }
        let r = dock.rect(view, s);
        node.left = px(r.min.x);
        node.top = px(r.min.y);
        node.width = px(r.width());
        node.height = px(r.height());
    }
    for (size, mut font) in &mut fonts {
        if resized || size.is_changed() {
            font.font_size = FontSize::Px(size.0 * s);
        }
    }
}
pub(crate) fn field(
    p: &mut ChildSpawnerCommands,
    n: Node,
    face: &FontSource,
    size: f32,
    marker: impl Component,
) {
    p.spawn(n).with_children(|cell| {
        cell.spawn((
            Text::new(""),
            TextFont {
                font: face.clone(),
                font_size: FontSize::Px(size),
                ..default()
            },
            TextLayout::no_wrap(),
            TextColor(PAPER),
            ink_shadow(),
            PointSize(size),
            marker,
        ));
    });
}
pub(crate) fn caption(
    p: &mut ChildSpawnerCommands,
    n: Node,
    face: &FontSource,
    size: f32,
    text: &str,
) {
    p.spawn(n).with_children(|cell| {
        cell.spawn((
            Text::new(text),
            TextFont {
                font: face.clone(),
                font_size: FontSize::Px(size),
                ..default()
            },
            TextLayout::no_wrap(),
            TextColor(PAPER),
            ink_shadow(),
            PointSize(size),
        ));
    });
}
pub(crate) fn bar(p: &mut ChildSpawnerCommands, n: Node, art: &Instruments, id: impl Component) {
    p.spawn((n, sprite(&art.track, PAPER.with_alpha(0.62))))
        .with_children(|b| {
            b.spawn((at(0., 0., 100., 100.), sprite(&art.fill, PAPER), id));
        });
}
pub(crate) fn fill(node: &mut Node, image: &mut ImageNode, level: f32, tint: Color) {
    let level = level.clamp(0., 1.);
    // Crop the ten segments instead of stretching the last part of the gauge.
    node.display = if level > 0. {
        Display::Flex
    } else {
        Display::None
    };
    node.width = percent(100. * level);
    image.rect = Some(Rect::new(0., 0., (600. * level).max(1.), 54.));
    image.color = tint;
}
pub(crate) fn readout(
    text: &mut Text,
    color: &mut TextColor,
    value: impl Into<String>,
    tint: Color,
) {
    let value = value.into();
    if text.0 != value {
        text.0 = value;
    }
    if color.0 != tint {
        color.0 = tint;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cockpit_keeps_corners_and_objective_on_resize() {
        for view in [
            Vec2::new(1280., 720.),
            Vec2::new(1920., 1080.),
            Vec2::new(3440., 1440.),
            Vec2::new(1024., 768.),
        ] {
            let s = scale(view);
            let radar = Dock(-17., 12., 159., 159.).rect(view, s);
            let objective = OBJECTIVE_DOCK.rect(view, s);
            let coach = COACH_DOCK.rect(view, s);
            let damage = Dock(13., -20., 258., 122.).rect(view, s);
            assert!((radar.width() - radar.height()).abs() < 0.01);
            assert!((view.x - radar.max.x - 17. * s).abs() < 0.01);
            assert!((objective.center().x - view.x * 0.5).abs() < 0.01);
            assert!(objective.intersect(radar).is_empty());
            let bvvd = BVVD_DOCK.rect(view, s);
            assert!((bvvd.center().x - view.x * 0.5).abs() < 0.01);
            assert!(bvvd.min.y > 128. * s && bvvd.max.y < view.y * 0.36);
            assert!(bvvd.intersect(radar).is_empty());
            for cjk in [true, false] {
                let kill = Dock::kill(cjk).rect(view, s);
                assert!(kill.center().distance(bvvd.center()) < 0.01);
                assert!(kill.intersect(radar).is_empty());
                assert!(kill.min.y > 128. * s && kill.max.y < view.y * 0.36);
            }
            assert!((coach.center().x - view.x * 0.5).abs() < 0.01);
            assert!(damage.max.x + 8. * s < coach.min.x);
            assert!(Dock::hit(true).rect(view, s).min.y > view.y * 0.545);
        }
    }
}
