//! Lay the menu's dry brush print behind the label, including the resting selected state.
use super::*;
use bevy::{
    asset::uuid_handle,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
    ui::{FocusPolicy, UiSystems},
};
use poster::{Tint, at};

pub(super) const SHADER: Handle<Shader> = uuid_handle!("9ff23596-9f71-4807-a125-7368e3bd6883");

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Paint {
    #[uniform(0)]
    frame: Vec4,
    #[uniform(1)]
    pigment: Vec4,
    #[texture(2)]
    #[sampler(3)]
    stencil: Handle<Image>,
    #[uniform(4)]
    shape: Vec4,
}

impl UiMaterial for Paint {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

pub(super) fn install(app: &mut App) {
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wgsl(include_str!("paint_ui.wgsl"), "paint_ui.wgsl"),
        )
        .expect("static paint shader handle");
    app.add_plugins(UiMaterialPlugin::<Paint>::default())
        .add_systems(
            PostUpdate,
            (attach, animate).chain().before(UiSystems::Prepare),
        );
}

#[derive(Component, Default)]
pub(crate) struct KeyFocus(pub bool);

#[derive(Default, Debug)]
struct Sweep {
    fill: f32,
    lift: f32,
    residue: f32,
    hovering: bool,
}

impl Sweep {
    // Reversals share one continuous brush position. Lifting the brush leaves
    // a short-lived dry imprint at the point where the stroke was interrupted.
    fn advance(&mut self, hover: bool, dt: f32) -> bool {
        if self.hovering && !hover {
            self.lift = self.fill;
            self.residue = 1.;
        }
        self.hovering = hover;
        let dt = dt.min(0.04);
        let speed = if hover { 1. / 0.235 } else { -1. / 0.15 };
        let next = (self.fill + speed * dt).clamp(0., 1.);
        let fading = self.residue > 0.;
        self.residue = (self.residue - dt / 0.19).max(0.);
        let changed = next != self.fill || fading;
        self.fill = next;
        changed
    }

    fn frame(&self) -> Vec4 {
        Vec4::new(
            self.fill,
            self.lift,
            self.residue,
            if self.hovering { 1. } else { 0. },
        )
    }
}

#[derive(Component)]
struct Stroke {
    layer: Entity,
    selected: bool,
    outline: Option<(Entity, Color)>,
    material: Handle<Paint>,
    sweep: Sweep,
    labels: Vec<(Entity, Color, f32)>,
}

// A printed note keeps its own paper backing during the entire hover stroke.
#[derive(Component)]
pub(super) struct FixedInk;

// Untouched neutral buttons need no shader. The layer and its material live
// in the button hierarchy, so switching pages also clears interrupted strokes.
fn attach(
    mut commands: Commands,
    mut paints: ResMut<Assets<Paint>>,
    art: Res<air_art::Stationery>,
    mut buttons: Query<
        (
            Entity,
            &Interaction,
            &Tint,
            Option<&mut ImageNode>,
            Option<&mut BackgroundColor>,
            Option<&KeyFocus>,
            &ComputedNode,
            &UiGlobalTransform,
        ),
        Without<Stroke>,
    >,
    children: Query<&Children>,
    labels: Query<(&TextColor, &UiGlobalTransform), Without<FixedInk>>,
    mut trim: Query<&mut ImageNode, Without<Tint>>,
) {
    for (id, interaction, base, image, bg, key, size, transform) in &mut buttons {
        let selected = base.0 == RED;
        if !selected && *interaction == Interaction::None && !key.is_some_and(|k| k.0) {
            continue;
        }
        // Keep the same bent bristles on the two ends. Wide rectangular cards
        // use a narrower edge so the print never erases the caption margins.
        let edge = if image.is_none() { 0.36 } else { 1.0 };
        if selected {
            if let Some(mut img) = image {
                img.color = Color::NONE;
            } else if let Some(mut bg) = bg {
                bg.0 = INK;
            }
        }
        let outline = children.get(id).ok().and_then(|list| {
            list.iter().find_map(|child| {
                let mut node = trim.get_mut(child).ok()?;
                if node.image != art.outline {
                    return None;
                }
                let color = node.color;
                if selected {
                    node.color = Color::NONE;
                }
                Some((child, color))
            })
        });
        let material = paints.add(Paint {
            frame: Vec4::ZERO,
            pigment: RED.to_linear().to_vec4(),
            stencil: art.brush.clone(),
            shape: Vec4::new(edge, if selected { 1. } else { 0. }, 0., 0.),
        });
        let layer = commands
            .spawn((
                at(0., 0., 100., 100.),
                MaterialNode(material.clone()),
                FocusPolicy::Pass,
            ))
            .id();
        // Keep white labels and keycaps untouched. Reverse dark ink on light
        // cards as the wet edge passes each caption, then restore its own ink.
        let mut dark_labels = Vec::new();
        if base.0 == PAPER {
            for child in children.iter_descendants(id) {
                if let Ok((color, pos)) = labels.get(child) {
                    let ink = color.0.to_srgba();
                    if ink.green < 0.55 && ink.blue < 0.55 {
                        // The sweep is in local coordinates, including on inset cards.
                        let x = transform.try_inverse().map_or(0.5, |inverse| {
                            0.5 + inverse.transform_point2(pos.translation).x
                                / size.size().x.max(1.)
                        });
                        dark_labels.push((child, color.0, x.clamp(0.15, 0.85)));
                    }
                }
            }
        }
        commands
            .entity(id)
            .insert_children(0, &[layer])
            .insert(Stroke {
                layer,
                selected,
                outline,
                material,
                sweep: default(),
                labels: dark_labels,
            });
    }
}

fn animate(
    time: Res<Time<Real>>,
    mut audio: ResMut<crate::audio::AudioEventQueue>,
    mut cooldown: Local<f32>,
    mut paints: ResMut<Assets<Paint>>,
    mut buttons: Query<(&Interaction, &mut Stroke, Option<&KeyFocus>)>,
    mut layers: Query<&mut Visibility, With<MaterialNode<Paint>>>,
    mut colors: Query<&mut TextColor>,
    mut trim: Query<&mut ImageNode, Without<Tint>>,
) {
    use crate::audio::Cue;
    *cooldown -= time.delta_secs();
    let mut cue = None;
    for (interaction, mut stroke, key) in &mut buttons {
        let hover = *interaction != Interaction::None || key.is_some_and(|k| k.0);
        if hover != stroke.sweep.hovering && !stroke.selected {
            if hover {
                cue = Some(Cue::Brush);
            } else if cue.is_none() && stroke.sweep.fill > 0.06 {
                cue = Some(Cue::Lift);
            }
        }
        if !stroke.sweep.advance(hover, time.delta_secs()) {
            continue;
        }
        let frame = stroke.sweep.frame();
        if let Some(mut paint) = paints.get_mut(&stroke.material) {
            paint.frame = frame;
        }
        if let Ok(mut layer) = layers.get_mut(stroke.layer) {
            layer.set_if_neq(if stroke.selected || frame.x > 0. || frame.z > 0. {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
        if !stroke.selected
            && let Some((id, color)) = stroke.outline
            && let Ok(mut outline) = trim.get_mut(id)
        {
            outline.color = color.with_alpha(color.alpha() * (1. - frame.x));
        }
        for &(id, ink, x) in &stroke.labels {
            if let Ok(mut label) = colors.get_mut(id) {
                label.set_if_neq(TextColor(if frame.x >= x { PAPER } else { ink }));
            }
        }
    }
    if let Some(cue) = cue && (*cooldown <= 0. || cue == Cue::Lift) {
        audio.motion(cue);
        *cooldown = if cue == Cue::Brush { 0.065 } else { 0. };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interruption_preserves_position_and_leaves_a_fading_mark() {
        let mut s = Sweep::default();
        for _ in 0..6 {
            s.advance(true, 0.016);
        }
        let at_lift = s.fill;
        s.advance(false, 0.016);
        assert_eq!(s.lift, at_lift);
        assert!(s.fill > 0. && s.fill < at_lift && s.residue > 0.);
        let midway = s.fill;
        s.advance(true, 0.016);
        assert!(s.fill > midway && s.fill < 1.);
        for _ in 0..20 {
            s.advance(true, 0.016);
        }
        assert_eq!((s.fill, s.residue), (1., 0.));
        for _ in 0..20 {
            s.advance(false, 0.016);
        }
        assert_eq!((s.fill, s.residue), (0., 0.));
        assert!(!s.advance(false, 0.016));
    }
}
