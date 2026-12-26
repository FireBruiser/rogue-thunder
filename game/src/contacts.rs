//! Screen-space aircraft markers. Distances for UI layout are logical pixels,
//! while the visibility threshold is measured on the actual render target.
use crate::aircraft::AircraftSpec;
use bevy::prelude::*;

const DOT_THRESHOLD_PX: f32 = 10.;

#[derive(Component, Clone, Copy)]
pub(crate) struct AirframeSize {
    span: f32,
    length: f32,
}

impl From<&AircraftSpec> for AirframeSize {
    fn from(spec: &AircraftSpec) -> Self {
        Self {
            span: spec.wing_span,
            length: spec.length,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Contact {
    pub center: Vec2,
    half_height: f32,
    dot: Option<f32>,
}

impl Contact {
    pub fn project(
        camera: &Camera,
        eye: &GlobalTransform,
        plane: &Transform,
        dimensions: Option<AirframeSize>,
    ) -> Option<Self> {
        let view = camera.logical_viewport_size()?;
        let center = camera.world_to_viewport(eye, plane.translation).ok()?;
        if !Rect::from_corners(Vec2::ZERO, view).contains(center) {
            return None;
        }
        let mut contact = Self {
            center,
            half_height: 0.,
            dot: None,
        };
        let Some(size) = dimensions else {
            return Some(contact);
        };
        // Compare both axes so a banking or side-on fighter does not turn
        // into a dot just because its wingtips line up with the camera.
        let mut span: f32 = 0.;
        for axis in [Vec3::X * size.span, Vec3::Z * size.length] {
            let offset = plane.rotation * (axis * plane.scale * 0.5);
            let Ok(a) = camera.world_to_viewport(eye, plane.translation - offset) else {
                return Some(contact);
            };
            let Ok(b) = camera.world_to_viewport(eye, plane.translation + offset) else {
                return Some(contact);
            };
            span = span.max(a.distance(b));
            contact.half_height = contact.half_height.max(center.y - a.y.min(b.y));
        }
        let dpi = camera.target_scaling_factor()?;
        if span * dpi < DOT_THRESHOLD_PX {
            contact.dot = Some((view.y * dpi / 216.).round().clamp(4., 6.) / dpi);
        }
        Some(contact)
    }

    pub fn above(&self, scale: f32) -> Vec2 {
        self.center - Vec2::Y * (self.half_height + 5. * scale).max(9. * scale)
    }

    pub fn opacity(&self, view: Vec2) -> f32 {
        let r = self.center.distance(view * 0.5) / view.y.max(1.);
        let t = ((r - 0.045) / 0.43).clamp(0., 1.);
        1. - 0.78 * t * t * (3. - 2. * t)
    }
}

#[derive(Component)]
pub(crate) struct ContactDot;

impl ContactDot {
    pub fn bundle() -> impl Bundle {
        (
            Self,
            Node {
                position_type: PositionType::Absolute,
                border_radius: BorderRadius::MAX,
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::BLACK),
            GlobalZIndex(5),
        )
    }

    // The dot is a child so it disappears and despawns with its label.
    // It has independent opacity and is pinned to the projected aircraft.
    pub fn place(node: &mut Node, target: Option<Contact>, origin: Vec2) {
        if let Some(Contact {
            center,
            dot: Some(d),
            ..
        }) = target
        {
            let pos = center - origin - Vec2::splat(d * 0.5);
            node.left = px(pos.x);
            node.top = px(pos.y);
            node.width = px(d);
            node.height = px(d);
            node.display = Display::Flex;
        } else {
            node.display = Display::None;
        }
    }
}

/// Multiplayer and practice targets use plain text in place of the campaign ribbon.
#[derive(Component)]
struct PlainMarker {
    label: Entity,
    dot: Entity,
}

pub(crate) fn spawn_marker(commands: &mut Commands, font_size: f32) -> Entity {
    let label = commands
        .spawn((
            Text::new(""),
            TextFont::from_font_size(FontSize::Px(font_size)),
            TextLayout::no_wrap(),
            TextColor(Color::WHITE),
        ))
        .id();
    let dot = commands.spawn(ContactDot::bundle()).id();
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                align_items: AlignItems::Center,
                height: px(24.),
                ..default()
            },
            GlobalZIndex(4),
            PlainMarker { label, dot },
        ))
        .add_children(&[label, dot])
        .id()
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct PlainMarkers<'w, 's> {
    roots: Query<'w, 's, (&'static PlainMarker, &'static mut Node)>,
    labels: Query<'w, 's, (&'static mut Text, &'static mut TextColor)>,
    dots: Query<'w, 's, &'static mut Node, (With<ContactDot>, Without<PlainMarker>)>,
}

impl PlainMarkers<'_, '_> {
    pub fn hide(&mut self, id: Entity) {
        if let Ok((_, mut node)) = self.roots.get_mut(id) {
            node.display = Display::None;
        }
    }

    pub fn show(
        &mut self,
        id: Entity,
        contact: Contact,
        view: Vec2,
        enemy_plane: bool,
        name: String,
        color: Color,
    ) {
        let Ok((marker, mut node)) = self.roots.get_mut(id) else {
            return;
        };
        let Ok((mut text, mut tint)) = self.labels.get_mut(marker.label) else {
            return;
        };
        let origin = if enemy_plane {
            node.width = px(320.);
            node.justify_content = JustifyContent::Center;
            tint.0 = color.with_alpha(contact.opacity(view));
            contact.above(crate::hud::instruments::scale(view)) - Vec2::new(160., 24.)
        } else {
            node.width = Val::Auto;
            node.justify_content = JustifyContent::FlexStart;
            tint.0 = color;
            contact.center + Vec2::new(18., -28.)
        };
        node.left = px(origin.x);
        node.top = px(origin.y);
        node.display = Display::Flex;
        **text = name;
        if let Ok(mut dot) = self.dots.get_mut(marker.dot) {
            ContactDot::place(&mut dot, enemy_plane.then_some(contact), origin);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::{CameraProjection, PerspectiveProjection, RenderTargetInfo};

    fn camera(dpi: f32, fov: f32) -> Camera {
        let mut camera = Camera::default();
        camera.computed.clip_from_view = PerspectiveProjection {
            fov,
            aspect_ratio: 1.,
            ..default()
        }
        .get_clip_from_view();
        camera.computed.target_info = Some(RenderTargetInfo {
            physical_size: UVec2::splat(1000),
            scale_factor: dpi,
        });
        camera
    }

    #[test]
    fn dot_threshold_is_strict_and_uses_physical_pixels_and_zoom() {
        let eye = GlobalTransform::IDENTITY;
        let size = Some(AirframeSize {
            span: 10.,
            length: 8.,
        });
        for dpi in [1., 2.] {
            let normal = camera(dpi, std::f32::consts::FRAC_PI_2);
            let zoom = camera(dpi, std::f32::consts::FRAC_PI_4);
            let project = |c: &Camera, distance: f32| {
                Contact::project(c, &eye, &Transform::from_xyz(0., 0., -distance), size)
            };
            assert!(project(&normal, 499.).unwrap().dot.is_none());
            assert!(project(&normal, 500.).unwrap().dot.is_none());
            let far = project(&normal, 501.).unwrap();
            assert_eq!(far.dot, Some(5. / dpi));
            assert!(project(&zoom, 501.).unwrap().dot.is_none());
            assert!(project(&normal, -501.).is_none());
            let mut n = Node::default();
            let offset = Vec2::new(20., 30.);
            ContactDot::place(&mut n, Some(far), far.center - offset);
            assert_eq!(n.left, px(20. - 2.5 / dpi));
            assert_eq!(n.top, px(30. - 2.5 / dpi));
            ContactDot::place(&mut n, None, Vec2::ZERO);
            assert_eq!(n.display, Display::None);
        }
    }

    #[test]
    fn side_on_fuselage_counts_and_gaze_does_not_move_a_label() {
        let camera = camera(1., std::f32::consts::FRAC_PI_2);
        let eye = GlobalTransform::IDENTITY;
        let size = Some(AirframeSize {
            span: 12.,
            length: 9.,
        });
        let mut plane = Transform::from_xyz(0., 0., -425.)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
        let view = Vec2::splat(1000.);
        let center = Contact::project(&camera, &eye, &plane, size).unwrap();
        assert!(center.dot.is_none());
        plane.translation.x = 320.;
        let edge = Contact::project(&camera, &eye, &plane, size).unwrap();
        assert!(edge.opacity(view) < center.opacity(view));
        for contact in [center, edge] {
            assert_eq!(contact.above(1.), contact.center - Vec2::Y * 9.);
        }
    }
}
