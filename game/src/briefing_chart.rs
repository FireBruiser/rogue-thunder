//! The briefing uses the same airfields, climb envelope and aircraft positions
//! as the sortie. Project them on an oblique chart, independently of the 3D
//! flight camera, so foliage and terrain can never hide a formation.
use super::*;
use crate::{roguelike::BriefingEnvelope, world::Ground};
use bevy::{
    asset::RenderAssetUsages,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use tiny_skia as sk;

const WIDTH: f32 = 940.;
const HEIGHT: f32 = 465.;
const RES: f32 = 2.;
const BLUE: [u8; 3] = [9, 52, 66];
const VERMILION: [u8; 3] = [174, 39, 20];
const CREAM: [u8; 3] = [255, 233, 186];

#[derive(Component)]
pub(crate) struct Plot {
    env: BriefingEnvelope,
    entries: [Vec3; 3],
    selected: Option<usize>,
}
#[derive(Component)]
pub(crate) struct Label(usize);

/// Own aircraft in normalized chart coordinates, including the player's Q/E orbit.
#[derive(Component)]
pub(crate) struct LaunchPoint(pub Vec2);
#[derive(Default)]
pub(crate) struct Sheet {
    terrain: Option<Relief>,
    orbit: f32,
    handle: Option<Handle<Image>>,
    hover: Option<usize>,
}

pub(super) fn build(
    root: &mut ChildSpawnerCommands,
    desk: &Desk,
    env: &BriefingEnvelope,
    options: &[BriefingEnvelope; 3],
    selected: Option<usize>,
) {
    let Some(enemy) = env.enemies.first() else {
        return;
    };
    root.spawn((
        Node {
            overflow: Overflow::clip(),
            ..at(24.1, 14.85, 74.77, 65.75)
        },
        ImageNode::default(),
        LaunchPoint(Vec2::splat(0.5)),
        Plot {
            env: env.clone(),
            entries: options.each_ref().map(|a| a.player_pos),
            selected,
        },
    ))
    .with_children(|p| {
        for (index, caption) in [
            format!("{}   {:.0} m", desk.lang("我机", "YOU"), env.player_pos.y),
            format!("{}   {:.0} m", desk.lang("敌长机", "LEAD"), enemy.pos.y),
            format!("{:.1} km", env.standoff_dist_m / 1000.),
            "1 km".to_string(),
        ]
        .into_iter()
        .enumerate()
        {
            if index == 0 && selected.is_some() {
                continue;
            }
            p.spawn((at(0., 0., 0., 0.), Label(index)))
                .with_children(|b| {
                    centered(
                        b,
                        at(0., 0., 100., 100.),
                        desk.bold,
                        caption,
                        if index == 3 { 1. } else { 1.26 },
                        if index < 2 { PAPER } else { INK },
                    );
                });
        }
        // Both the actual entry point and its printed key select the same plan.
        // All visible ink is on the chart so neither target adds button chrome.
        for (i, entry) in options.iter().enumerate() {
            p.spawn((
                at(0., 0., 0., 0.),
                Label(7 + i),
                Button,
                UiAction::Approach(i),
            ));
            let selected = selected == Some(i);
            let title = [
                desk.lang("高速切入", "Dash"),
                desk.lang("抢占高度", "Climb"),
                desk.lang("侧翼接近", "Flank"),
            ][i];
            p.spawn((
                at(0., 0., 0., 0.),
                Label(4 + i),
                Button,
                UiAction::Approach(i),
            ))
            .with_children(|b| {
                centered(
                    b,
                    at(0., 0., 20., 100.),
                    desk.bold,
                    ["Z", "X", "C"][i],
                    1.45,
                    PAPER,
                );
                left(
                    b,
                    at(22., 0., 77., 50.),
                    desk.bold,
                    title,
                    1.39,
                    if selected { RED } else { INK },
                );
                centered(
                    b,
                    at(20., 53., 76., 42.),
                    desk.bold,
                    format!(
                        "{:.0} m / {:.0} km/h / {:.1} km",
                        entry.player_pos.y,
                        entry.entry_speed_mps * 3.6,
                        entry.standoff_dist_m / 1000.
                    ),
                    1.0,
                    INK,
                );
            });
        }
    });
}

pub(crate) fn update(
    mut plot: Query<(&Plot, &mut ImageNode, &mut LaunchPoint)>,
    mut labels: Query<(&Label, &mut Node, Option<&Interaction>)>,
    mut sheet: Local<Sheet>,
    ground: Res<Ground>,
    mut images: ResMut<Assets<Image>>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time<Real>>,
    menu: Res<GameMenu>,
    overlay: Res<OverlayState>,
    maps: Option<Res<crate::wt_maps::WtMapManager>>,
) {
    if ground.is_changed() {
        sheet.terrain = None;
    }
    let Ok((plot, mut node, mut launch)) = plot.single_mut() else {
        sheet.orbit = 0.;
        return;
    };
    let blocked = menu.open || overlay.open || overlay.confirm.is_some()
        || maps.is_some_and(|m| m.picker_open);
    let turn = if blocked {
        0
    } else {
        keys.pressed(KeyCode::KeyE) as i32 - keys.pressed(KeyCode::KeyQ) as i32
    };
    let hover = labels.iter().find_map(|(label, _, state)| {
        (matches!(state, Some(Interaction::Hovered | Interaction::Pressed)) && !blocked)
            .then(|| (label.0 - 4) % 3)
    });
    if turn == 0
        && sheet.handle.as_ref() == Some(&node.image)
        && sheet.terrain.is_some()
        && sheet.hover == hover
    {
        return;
    }
    sheet.hover = hover;
    sheet.orbit = (sheet.orbit + turn as f32 * time.delta_secs().min(0.05) * 1.05)
        .rem_euclid(std::f32::consts::TAU);
    let view = View::new(plot, sheet.orbit);
    launch.0 = view.point(plot.env.player_pos) / Vec2::new(WIDTH, HEIGHT);
    let terrain = sheet.terrain.get_or_insert_with(|| Relief::sample(&ground));
    let (map, rects) = paint(plot, &view, terrain, hover);
    for (id, mut n, _) in &mut labels {
        let r = rects[id.0];
        n.left = percent(r.min.x * 100. / WIDTH);
        n.top = percent(r.min.y * 100. / HEIGHT);
        n.width = percent(r.width() * 100. / WIDTH);
        n.height = percent(r.height() * 100. / HEIGHT);
    }
    if let Some(mut image) = sheet.handle.as_ref().and_then(|h| images.get_mut(h)) {
        image.data = Some(map.take());
    } else {
        sheet.handle = Some(images.add(Image::new(
            Extent3d {
                width: map.width(),
                height: map.height(),
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            map.take(),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )));
    }
    node.image = sheet.handle.clone().unwrap();
    node.image_mode = bevy::ui::widget::NodeImageMode::Stretch;
}

struct View {
    right: Vec2,
    down: Vec2,
    scale: f32,
    offset: Vec2,
    floor: f32,
}
impl View {
    fn new(plot: &Plot, orbit: f32) -> Self {
        let env = &plot.env;
        let (s, c) = (0.54 + orbit).sin_cos();
        let mut v = Self {
            right: env.base_fwd.xz() * c + env.base_right.xz() * s,
            down: env.base_right.xz() * c - env.base_fwd.xz() * s,
            scale: 1.,
            offset: Vec2::ZERO,
            floor: env.friendly_airfield.y,
        };
        // Fit all three routes together so changing plans doesn't move the map.
        let mut min = v.point(env.player_pos);
        let mut max = min;
        for pos in env.enemies.iter().map(|e| e.pos).chain(plot.entries) {
            let p = v.point(pos);
            min = min.min(p);
            max = max.max(p);
        }
        let extent = (max - min).max(Vec2::ONE);
        v.scale = (560. / extent.x).min(257. / extent.y).min(0.151);
        v.offset = Vec2::new(WIDTH * 0.5, HEIGHT * 0.5) - (min + max) * 0.5 * v.scale;
        v
    }
    fn point(&self, p: Vec3) -> Vec2 {
        self.offset
            + Vec2::new(
                self.right.dot(p.xz()),
                self.down.dot(p.xz()) * 0.76 - (p.y - self.floor) * 0.22,
            ) * self.scale
    }
    fn ground(&self, p: Vec2) -> Vec2 {
        let d = (p - self.offset) / self.scale;
        self.right * d.x + self.down * (d.y / 0.76)
    }
}

// Cache metric ground samples, not an image of the flight scene. Water and
// contours therefore remain registered to the battlefield under Q/E rotation.
struct Relief {
    samples: Vec<f32>,
    water: f32,
    interval: f32,
    low: f32,
    relief_range: f32,
}
impl Relief {
    const N: usize = 1024;
    const STEP: f32 = 24.;
    fn sample(ground: &Ground) -> Self {
        let water = ground
            .wt_elevation
            .as_ref()
            .and_then(|g| g.water_level)
            .unwrap_or(if ground.terrain.water {
                ground.terrain.water_level
            } else if ground.kind == crate::world::WorldKind::Islands {
                0.
            } else {
                -1.0e6
            });
        let mut samples = Vec::with_capacity(Self::N * Self::N);
        let mut low = f32::MAX;
        let mut high = f32::MIN;
        for j in 0..Self::N {
            for i in 0..Self::N {
                let p = (Vec2::new(i as f32, j as f32) - Vec2::splat(Self::N as f32 * 0.5))
                    * Self::STEP;
                let h = ground.height_at(p.x, p.y);
                if p.abs().max_element() < 4600. {
                    low = low.min(h);
                    high = high.max(h);
                }
                samples.push(h);
            }
        }
        let interval = if high - low > 1000. {
            50.
        } else if high - low > 450. {
            25.
        } else if high - low > 180. {
            10.
        } else {
            5.
        };
        Self {
            samples,
            water,
            interval,
            low,
            relief_range: (high - low).max(10.),
        }
    }
    fn shade(&self, world: Vec2, meters: f32, x: u32, y: u32) -> [u8; 4] {
        let uv = (world / Self::STEP + Vec2::splat(Self::N as f32 * 0.5))
            .clamp(Vec2::ZERO, Vec2::splat((Self::N - 2) as f32));
        let i = uv.x as usize + uv.y as usize * Self::N;
        let uv = uv.fract();
        let row = &self.samples[i..i + Self::N + 2];
        let (a, b, c, d) = (row[0], row[1], row[Self::N], row[Self::N + 1]);
        let dx = (b - a).lerp(d - c, uv.y);
        let dz = (c - a).lerp(d - b, uv.x);
        let h = a + uv.x * (b - a) + dz * uv.y;
        let grade = (dx * dx + dz * dz).sqrt() / Self::STEP;
        let grid = world / 500.;
        let grid = ((grid - grid.round()).abs().min_element() * 500. / meters).min(1.45);
        let mut seed = (x.wrapping_mul(1597334677)) ^ y.wrapping_mul(3812015801);
        seed = (seed ^ (seed >> 16)).wrapping_mul(2246822519);
        let grain = (seed >> 24) as f32 / 255. - 0.5;
        let (rgb, light) = if h <= self.water + 0.02 {
            let wave = if y % 19 == 0 && (x + 17 * y) % 107 < 39 {
                11.
            } else {
                0.
            };
            ([24., 83., 94.], wave + grain * 27. + (1.45 - grid) * 18.)
        } else {
            let level = h / self.interval;
            let distance = (level - level.round()).abs() * self.interval;
            let line = (1.45 - distance / (grade * meters).max(0.015)).clamp(0., 1.);
            let contour = if grade < 0.0002 {
                0.
            } else if level.round() as i32 % 5 == 0 {
                71.
            } else {
                43.
            };
            let relief = ((dx + dz) * 3.5).clamp(-39., 22.);
            let hatch = if (x + y * 2) % 9 < 2 {
                (grade * 260.).min(47.)
            } else {
                0.
            };
            let coast = if h - self.water < (grade * meters * 2.).max(0.3) {
                54.
            } else {
                0.
            };
            // Print broad height bands beneath the fine contour strokes.
            let band = (((h - self.low) / self.relief_range).clamp(0., 1.) * 7.).floor();
            (
                [244. - 6. * band, 216. - 5.5 * band, 158. - 3.5 * band],
                relief - grain * 23. - line * contour - hatch - coast - (1.45 - grid) * 17.,
            )
        };
        [
            (rgb[0] + light) as u8,
            (rgb[1] + light) as u8,
            (rgb[2] + light) as u8,
            255,
        ]
    }
    fn background(&self, view: &View) -> sk::Pixmap {
        let mut map = sk::Pixmap::new((WIDTH * RES) as u32, (HEIGHT * RES) as u32).unwrap();
        let w = map.width();
        let meters = 1. / (RES * view.scale);
        let step = view.right * meters;
        use bevy::tasks::{ComputeTaskPool, ParallelSliceMut};
        let row = w as usize * 4;
        const STRIP: usize = 24;
        map.data_mut()
            .par_chunk_map_mut(ComputeTaskPool::get(), row * STRIP, |strip, rows| {
                for (local, scan) in rows.chunks_exact_mut(row).enumerate() {
                    let y = strip * STRIP + local;
                    let start = view.ground(Vec2::new(0., y as f32 / RES));
                    for (x, pixel) in scan.chunks_exact_mut(4).enumerate() {
                        pixel.copy_from_slice(&self.shade(
                            start + step * x as f32,
                            meters,
                            x as u32,
                            y as u32,
                        ));
                    }
                }
            });
        map
    }
}
type Ink = [u8; 3];
fn ink(color: Ink, alpha: u8) -> sk::Paint<'static> {
    let mut p = sk::Paint::default();
    p.set_color_rgba8(color[0], color[1], color[2], alpha);
    p
}
fn path(points: &[Vec2], close: bool) -> sk::Path {
    let mut b = sk::PathBuilder::new();
    b.move_to(points[0].x, points[0].y);
    for v in &points[1..] {
        b.line_to(v.x, v.y);
    }
    if close {
        b.close();
    }
    b.finish().unwrap()
}
fn fill(map: &mut sk::Pixmap, p: &sk::Path, color: Ink, alpha: u8) {
    map.fill_path(
        p,
        &ink(color, alpha),
        sk::FillRule::Winding,
        sk::Transform::from_scale(RES, RES),
        None,
    );
}
fn stroke(map: &mut sk::Pixmap, p: &sk::Path, color: Ink, alpha: u8, width: f32, dash: bool) {
    let style = sk::Stroke {
        width,
        line_join: sk::LineJoin::Round,
        dash: if dash {
            sk::StrokeDash::new(vec![10., 5.], 0.)
        } else {
            None
        },
        ..default()
    };
    map.stroke_path(
        p,
        &ink(color, alpha),
        &style,
        sk::Transform::from_scale(RES, RES),
        None,
    );
}
fn line(map: &mut sk::Pixmap, a: Vec2, b: Vec2, color: Ink, alpha: u8, width: f32) {
    if a.distance_squared(b) > 0.01 {
        stroke(map, &path(&[a, b], false), color, alpha, width, false);
    }
}

fn route(map: &mut sk::Pixmap, start: Vec2, end: Vec2, color: Ink, width: f32) {
    if start.distance(end) < 22. {
        return;
    }
    let dir = (end - start).normalize();
    let normal = dir.perp() * width * 1.36;
    let rear = end - dir * width * 3.6;
    let p = path(&[start, rear], false);
    stroke(map, &p, CREAM, 180, width + 1.6, true);
    stroke(map, &p, color, 245, width, true);
    let head = path(&[end, rear + normal, rear - normal], true);
    stroke(map, &head, CREAM, 220, 2., false);
    fill(map, &head, color, 255);
}

// A small two-ink aircraft counter drawn in local space, nose along +X.
// Each counter follows the sortie's actual heading and altitude.
fn fighter(
    map: &mut sk::Pixmap,
    view: &View,
    position: Vec3,
    rot: Quat,
    size: f32,
    color: Ink,
    hostile: bool,
) {
    let center = view.point(position);
    let nose = (view.point(position + rot * Vec3::NEG_Z * 250.) - center).normalize_or(Vec2::X);
    let local = |x: f32, y: f32| center + (nose * x + nose.perp() * y) * (size / 50.);
    let half = [
        (43., 0.),
        (41., 3.),
        (35., 5.),
        (27., 6.),
        (18., 6.),
        (11., 43.),
        (8., 48.),
        (3., 50.),
        (-2., 49.),
        (-5., 45.),
        (-8., 6.),
        (-29., 3.),
        (-34., 17.),
        (-39., 18.),
        (-40., 15.),
        (-39., 3.),
        (-43., 1.),
        (-44., 0.),
    ];
    let mut shape = Vec::with_capacity(34);
    for &(x, y) in &half {
        shape.push(local(x, y));
    }
    for &(x, y) in half[1..half.len() - 1].iter().rev() {
        shape.push(local(x, -y));
    }
    let ground = view.point(position.with_y(view.floor));
    let offset = (ground - center).clamp_length_max(34.) + Vec2::new(3., 5.);
    let shadow: Vec<_> = shape.iter().map(|p| *p + offset).collect();
    fill(map, &path(&shadow, true), BLUE, 54);
    line(map, center, ground, BLUE, 120, 1.3);
    let plane = path(&shape, true);
    stroke(map, &plane, BLUE, 90, 7., false);
    stroke(map, &plane, CREAM, 255, 5.5, false);
    fill(map, &plane, color, 255);
    line(map, local(-35., 0.), local(36., 0.), CREAM, 105, 1.);
    line(map, local(39., -10.), local(39., 10.), color, 230, 1.8);
    for side in [-1., 1.] {
        let p = local(2., side * 31.);
        let radius = size * 0.103;
        fill(
            map,
            &sk::PathBuilder::from_circle(p.x, p.y, radius).unwrap(),
            CREAM,
            255,
        );
        if hostile {
            fill(
                map,
                &sk::PathBuilder::from_circle(p.x, p.y, radius * 0.64).unwrap(),
                color,
                255,
            );
        } else {
            let star: Vec<_> = (0..10)
                .map(|i| {
                    p + Vec2::from_angle(i as f32 * std::f32::consts::PI / 5. - 1.57)
                        * radius
                        * if i % 2 == 0 { 0.95 } else { 0.44 }
                })
                .collect();
            fill(map, &path(&star, true), VERMILION, 255);
        }
    }
    line(map, local(7., -2.), local(19., -2.), CREAM, 172, 1.5);
}

fn tag_rect(center: Vec2, opposite: Vec2, width: f32) -> Rect {
    let below = (opposite.x - center.x).abs() < 185. && center.y > opposite.y;
    let plate = Vec2::new(
        (center.x - 21.).clamp(14. + width * 0.5, WIDTH - 14. - width * 0.5),
        (center.y + if below { 74. } else { -74. }).clamp(21., HEIGHT - 21.),
    );
    Rect::from_center_size(plate, Vec2::new(width, 29.))
}

fn callout(map: &mut sk::Pixmap, center: Vec2, rect: Rect, color: Ink) {
    let above = rect.center().y < center.y;
    let sign = if above { -1. } else { 1. };
    let r = rect.max;
    let l = rect.min;
    let bottom = if above { r.y } else { l.y };
    let tip = Vec2::new(center.x, center.y + sign * 34.);
    let stem = Vec2::new(center.x.clamp(l.x + 19., r.x - 19.), bottom);
    let pointer = path(&[tip, stem - Vec2::X * 9., stem + Vec2::X * 3.], true);
    let badge = path(
        &[
            l + Vec2::X * 7.,
            Vec2::new(r.x, l.y),
            r - Vec2::X * 7.,
            Vec2::new(l.x, r.y),
        ],
        true,
    );
    stroke(map, &pointer, CREAM, 255, 3., false);
    stroke(map, &badge, CREAM, 255, 4., false);
    fill(map, &pointer, color, 255);
    fill(map, &badge, color, 255);
}

// Fit the three notes to the paper, keeping their leaders short and out of
// other notes, the scale, aircraft silhouettes and the active intercept.
fn annotations(entries: [Vec2; 3], blocked: &mut Vec<Rect>) -> [Rect; 3] {
    let size = Vec2::new(231., 51.);
    let mut notes = [Rect::default(); 3];
    for (i, p) in entries.into_iter().enumerate() {
        let mut best = f32::INFINITY;
        let margin = size * 0.5 + Vec2::splat(12.);
        for row in -12..=12 {
            for col in -14..=14 {
                let offset = Vec2::new(col as f32 * 25., row as f32 * 21.);
                let center = (p + offset).clamp(margin, Vec2::new(WIDTH, HEIGHT) - margin);
                let r = Rect::from_center_size(center, size);
                let end = note_end(r, p);
                let mut cost = end.distance(p) + (center.x - p.x).abs() * 0.2;
                if (i == 0) != (center.y > p.y) {
                    cost += 34.;
                }
                if cost >= best {
                    continue;
                }
                for b in blocked.iter() {
                    let overlap = r.inflate(5.).intersect(*b);
                    if !overlap.is_empty() {
                        cost += 2000. + overlap.width() * overlap.height();
                    } else if !b.contains(p)
                        && (1..5).any(|k| b.contains(p.lerp(end, k as f32 / 5.)))
                    {
                        cost += 100.;
                    }
                }
                if cost < best {
                    best = cost;
                    notes[i] = r;
                }
            }
        }
        blocked.push(notes[i]);
    }
    notes
}

fn note_end(rect: Rect, anchor: Vec2) -> Vec2 {
    Vec2::new(
        if anchor.x < rect.center().x {
            rect.min.x + 23.
        } else {
            rect.max.x - 4.
        },
        rect.center().y,
    )
}

fn note(map: &mut sk::Pixmap, r: Rect, p: Vec2, active: bool, hover: bool) {
    let color = if active { VERMILION } else { BLUE };
    let end = note_end(r, p);
    let weight = if active || hover { 3. } else { 1.6 };
    line(map, p, end, CREAM, 237, weight + 2.);
    line(map, p, end, color, 255, weight);
    let point = sk::PathBuilder::from_circle(p.x, p.y, if hover { 10. } else { 7. }).unwrap();
    fill(map, &point, CREAM, 255);
    stroke(map, &point, color, 255, weight, false);
    let key = Vec2::new(r.min.x + 23., r.center().y);
    let right = Vec2::new(r.max.x - 4., key.y);
    let paper = path(
        &[
            r.min + Vec2::new(24., 2.),
            r.min.with_x(r.max.x),
            r.max - Vec2::new(10., 0.),
            r.max.with_x(r.min.x + 18.),
        ],
        true,
    );
    fill(
        map,
        &paper,
        if hover { [255, 208, 111] } else { CREAM },
        if active || hover { 244 } else { 196 },
    );
    line(map, key, right, color, 255, weight);
    let circle = sk::PathBuilder::from_circle(key.x, key.y, 18.).unwrap();
    stroke(map, &circle, CREAM, 255, 4., false);
    fill(map, &circle, color, 255);
}

fn paint(
    plot: &Plot,
    view: &View,
    terrain: &Relief,
    hover: Option<usize>,
) -> (sk::Pixmap, [Rect; 10]) {
    let env = &plot.env;
    let mut map = terrain.background(view);
    let player = view.point(env.player_pos);
    let leader = &env.enemies[0];
    let hostile = view.point(leader.pos);
    let entries = plot.entries.map(|pos| view.point(pos));
    // Three contour arcs trace the same reachable envelope as the flight model.
    let angle = crate::roguelike::BRIEFING_MAX_AZIMUTH_DEG.to_radians();
    for fraction in [0., 0.5, 1.] {
        let elev = 68_f32.to_radians() * fraction;
        let arc: Vec<_> = (0..=64)
            .map(|i| {
                let az = angle * (i as f32 / 32. - 1.);
                let horizontal = env.base_fwd * az.cos() + env.base_right * az.sin();
                view.point(
                    env.friendly_airfield
                        + horizontal * env.player_r_horiz * elev.cos()
                        + Vec3::Y * env.player_r_vert * elev.sin(),
                )
            })
            .collect();
        let arc = path(&arc, false);
        stroke(&mut map, &arc, CREAM, 170, 3., false);
        stroke(&mut map, &arc, BLUE, 185, 1.35, false);
    }
    let axis = (hostile - player).normalize_or_zero();
    let home = view.point(env.friendly_airfield);
    for (i, entry) in entries.into_iter().enumerate() {
        if plot.selected == Some(i) {
            continue;
        }
        let course = (hostile - entry).normalize_or_zero();
        let trace = path(&[home, entry, hostile - course * 39.], false);
        stroke(&mut map, &trace, CREAM, 170, 3.3, true);
        stroke(
            &mut map,
            &trace,
            BLUE,
            if hover == Some(i) { 248 } else { 140 },
            if hover == Some(i) { 2.8 } else { 1.5 },
            true,
        );
    }
    route(
        &mut map,
        home,
        player - (player - home).normalize_or_zero() * 50.,
        BLUE,
        2.6,
    );
    for enemy in &env.enemies {
        let base = view.point(env.enemy_airfield);
        let jet = view.point(enemy.pos);
        route(
            &mut map,
            base,
            jet - (jet - base).normalize_or_zero() * 34.,
            VERMILION,
            2.7,
        );
    }
    route(
        &mut map,
        player + axis * 40.,
        hostile - axis * 41.,
        BLUE,
        4.,
    );
    let own = tag_rect(player, hostile, 138.);
    let foe = tag_rect(hostile, player, 154.);
    let mid = (player + hostile) * 0.5;
    let mut range = Rect::from_center_size(mid, Vec2::new(87., 30.));
    if !range.intersect(own).is_empty()
        || !range.intersect(foe).is_empty()
        || player.distance(hostile) < 155.
    {
        let shift = if mid.x > WIDTH * 0.5 { -124. } else { 124. };
        range = Rect::from_center_size(mid + Vec2::X * shift, range.size());
    }
    let scale_center = Vec2::new(819., HEIGHT - 32.);
    let mut occupied = vec![
        foe,
        range,
        Rect::from_center_size(scale_center, Vec2::new(180., 40.)),
    ];
    if plot.selected.is_none() {
        occupied.push(own);
        occupied.push(Rect::from_center_size(player, Vec2::splat(99.)));
    }
    for e in &env.enemies {
        occupied.push(Rect::from_center_size(view.point(e.pos), Vec2::splat(75.)));
    }
    for pos in entries {
        // Reserve a full counter at every option, even the inactive dots.
        // The pointer can stay on the same note while the player changes plan.
        occupied.push(Rect::from_center_size(pos, Vec2::splat(99.)));
    }
    let notes = annotations(entries, &mut occupied);
    for i in 0..3 {
        note(
            &mut map,
            notes[i],
            entries[i],
            plot.selected == Some(i),
            hover == Some(i),
        );
    }
    for e in env.enemies.iter().skip(1).rev() {
        fighter(&mut map, view, e.pos, e.rot, 24., VERMILION, true);
    }
    fighter(&mut map, view, leader.pos, leader.rot, 36., VERMILION, true);
    fighter(
        &mut map,
        view,
        env.player_pos,
        env.player_rot,
        49.,
        BLUE,
        false,
    );
    if plot.selected.is_none() {
        callout(&mut map, player, own, BLUE);
    }
    callout(&mut map, hostile, foe, VERMILION);
    let badge = sk::PathBuilder::from_rect(
        sk::Rect::from_xywh(range.min.x, range.min.y, range.width(), range.height()).unwrap(),
    );
    stroke(&mut map, &badge, CREAM, 255, 5., false);
    fill(&mut map, &badge, CREAM, 255);
    stroke(&mut map, &badge, BLUE, 255, 2., false);

    let bar = 1000. * view.scale;
    let backing = sk::PathBuilder::from_rect(
        sk::Rect::from_xywh(scale_center.x - 90., scale_center.y - 20., 180., 39.).unwrap(),
    );
    fill(&mut map, &backing, CREAM, 224);
    let begin = scale_center + Vec2::new(-bar * 0.5, 10.);
    line(&mut map, begin, begin + Vec2::X * bar, BLUE, 255, 2.);
    for i in 0..=4 {
        let base = begin + Vec2::X * i as f32 * bar / 4.;
        line(
            &mut map,
            base,
            base - Vec2::Y * if i % 2 == 0 { 6. } else { 3. },
            BLUE,
            255,
            1.8,
        );
    }
    let scale_text = Rect::from_center_size(scale_center - Vec2::Y * 7., Vec2::new(100., 19.));
    let border =
        sk::PathBuilder::from_rect(sk::Rect::from_xywh(1., 1., WIDTH - 2., HEIGHT - 2.).unwrap());
    stroke(&mut map, &border, BLUE, 255, 1.7, false);
    for i in 1..47 {
        let a = Vec2::new(20. * i as f32, 1.);
        let b = a.with_y(HEIGHT - 1.);
        let len = if i % 5 == 0 { 8. } else { 4. };
        line(&mut map, a, a + Vec2::Y * len, BLUE, 208, 1.);
        line(&mut map, b, b - Vec2::Y * len, BLUE, 208, 1.);
    }
    let mut rects = [Rect::default(); 10];
    rects[..4].copy_from_slice(&[own, foe, range, scale_text]);
    rects[4..7].copy_from_slice(&notes);
    rects[7..].copy_from_slice(&entries.map(|p| Rect::from_center_size(p, Vec2::splat(36.))));
    (map, rects)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roguelike::BriefingPlan;

    #[test]
    fn all_entries_and_aircraft_stay_on_the_rotating_chart() {
        let run =
            RoguelikeRun::new_campaign(true, STARTER_PLANES[0].into(), 93, RunPhase::RouteMap);
        let (_, encounter) = run.preview_sortie(run.map.columns[0][0]).unwrap();
        let spec = AircraftSpec::from_config(&openthunder::plane_config::default_planes()[0]);
        let evaluate = |(alt_frac, azimuth_deg)| {
            BriefingPlan {
                alt_frac,
                azimuth_deg,
                arena_yaw_rad: 1.3,
                ..default()
            }
            .evaluate_encounter(&spec, 0., &encounter.enemies, |_| Some(spec.clone()))
        };
        let options = APPROACHES.map(evaluate);
        let entries = options.each_ref().map(|e| e.player_pos);
        let bounds = Rect::new(189., 103., 751., 362.);
        for plan in APPROACHES
            .into_iter()
            .chain([(0.5, 0.), (1., 50.), (0., -50.)])
        {
            let plot = Plot {
                env: evaluate(plan),
                entries,
                selected: None,
            };
            for degrees in (0..360).step_by(5) {
                let view = View::new(&plot, (degrees as f32).to_radians());
                for pos in plot
                    .env
                    .enemies
                    .iter()
                    .map(|e| e.pos)
                    .chain(entries)
                    .chain([plot.env.player_pos])
                {
                    assert!(bounds.contains(view.point(pos)));
                }
                let world = Vec3::new(580., view.floor, -750.);
                assert!(view.ground(view.point(world)).distance(world.xz()) < 0.02);
            }
        }
    }

    #[test]
    fn approach_names_are_separately_clickable_even_with_coincident_entries() {
        let sheet = Rect::new(0., 0., WIDTH, HEIGHT);
        for point in [Vec2::new(190., 104.), Vec2::new(750., 361.), sheet.center()] {
            let mut reserved = vec![Rect::from_center_size(point, Vec2::splat(99.))];
            let notes = annotations([point; 3], &mut reserved);
            for (i, note) in notes.iter().enumerate() {
                assert!(sheet.contains(note.min) && sheet.contains(note.max));
                assert!(reserved[..=i].iter().all(|r| note.intersect(*r).is_empty()));
            }
        }
    }
}
