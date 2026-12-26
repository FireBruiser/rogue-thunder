//! Screen-space labels anchored to geographic waypoints on a clipped, pannable chart.
use super::*;
use crate::europe_briefing::{CHART_DEGREES, chart_uv};
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::ui::RelativeCursorPosition;

#[derive(Component)]
pub struct Viewport;
#[derive(Component)]
pub struct Board;
#[derive(Component)]
pub struct Readout;

#[derive(Clone, Copy, Debug)]
pub enum Control {
    In,
    Out,
    Fit,
    Locate,
    Reveal,
}

#[derive(Resource)]
pub struct View {
    zoom: f32,
    // Offset in logical pixels from the centered chart.
    pan: Vec2,
    size: Vec2,
    drag: Option<Vec2>,
    selected: Option<usize>,
    seed: Option<u64>,
    pending: Option<Control>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            zoom: 1.,
            pan: Vec2::ZERO,
            size: Vec2::ZERO,
            drag: None,
            selected: None,
            seed: None,
            pending: None,
        }
    }
}

impl View {
    pub fn request(&mut self, action: Control) {
        self.pending = Some(action);
    }

    // Use the overscan around the theater to fill widescreen and 4:3 windows.
    fn extent(&self) -> Vec2 {
        let unit = (self.size.y / 21.6).min(self.size.x / 31.);
        (CHART_DEGREES * Vec2::new(0.965, 1.) * unit).max(self.size) * self.zoom
    }

    fn label_sizes(&self) -> (f32, f32) {
        let extra = ((self.zoom - 1.) * 2.).min(5.) + ((self.size.x - 916.) / 640.).clamp(0., 2.);
        (15. + extra, 13. + extra * 0.8)
    }

    fn origin(&self) -> Vec2 {
        (self.size - self.extent()) * 0.5 + self.pan
    }

    fn clamp_pan(&mut self) {
        // Limit panning to the geographic area visible in the overview.
        let limit = (self.zoom - 1.) * self.size * 0.5;
        self.pan = self.pan.clamp(-limit, limit);
    }

    fn zoom_about(&mut self, next: f32, anchor: Vec2) {
        let old = self.zoom;
        self.zoom = next.clamp(1., 5.);
        let offset = anchor - self.size * 0.5;
        self.pan = offset + (self.pan - offset) * (self.zoom / old);
        self.clamp_pan();
    }

    fn focus(&mut self, uv: Vec2) {
        self.pan = (Vec2::splat(0.5) - uv) * self.extent();
        self.clamp_pan();
    }
}

pub(super) fn build(plot: &mut ChildSpawnerCommands, font: &FontSource, cjk: bool) {
    let lang = |a, b| copy(cjk, a, b);
    plot.spawn(Node {
        padding: UiRect::axes(px(10), px(7)),
        flex_shrink: 0.,
        ..row()
    })
    .with_children(|bar| {
        bar.spawn(group()).with_children(|help| {
            text(
                help,
                font,
                lang(
                    "滚轮缩放   /   拖动平移      ",
                    "Scroll to zoom  /  Drag to pan   ",
                ),
                14.,
                TEXT_SECONDARY,
            );
            text(
                help,
                font,
                lang("红线为后续航线", "Red shows next legs"),
                14.,
                ACCENT_GOLD,
            );
        });
        bar.spawn(group()).with_children(|group| {
            let control = |parent: &mut ChildSpawnerCommands, command, label: &str| {
                parent
                    .spawn((
                        Button,
                        UiAction::MapView(command),
                        BtnStyle::Control,
                        Node {
                            padding: UiRect::axes(px(10), px(5)),
                            border: UiRect::all(px(1)),
                            ..default()
                        },
                        BackgroundColor(SHADE),
                        BorderColor::all(BORDER_SUBTLE),
                    ))
                    .with_children(|b| text(b, font, label, 14., PAPER));
            };
            control(group, Control::Out, "-");
            group.spawn((
                Readout,
                Text::new("100%"),
                TextFont {
                    font: font.clone(),
                    font_size: FontSize::Px(15.),
                    ..default()
                },
                TextColor(ACCENT_GOLD),
            ));
            control(group, Control::In, "+");
            control(group, Control::Locate, lang("定位所选", "Locate"));
            control(group, Control::Fit, lang("全图  0", "Fit  0"));
        });
    });
    plot.spawn((
        Viewport,
        RelativeCursorPosition::default(),
        Node {
            width: percent(100),
            flex_grow: 1.,
            min_height: px(0),
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(Color::srgb(0.05, 0.12, 0.20)),
    ));
}

fn uv(n: &MapNode) -> Vec2 {
    Vec2::new(n.map_x, n.map_y)
}

#[allow(clippy::too_many_arguments)]
pub fn update(
    mut commands: Commands,
    run: Res<RoguelikeRun>,
    menu: Res<GameMenu>,
    overlay: Res<OverlayState>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut wheel: MessageReader<MouseWheel>,
    mut view: ResMut<View>,
    viewport: Query<(Entity, &ComputedNode, &RelativeCursorPosition), With<Viewport>>,
    mut board: Query<&mut Node, With<Board>>,
    mut readout: Query<&mut Text, With<Readout>>,
    texture: Option<Res<EuropeMapTexture>>,
    maps: Option<Res<crate::wt_maps::WtMapManager>>,
    font: Res<NameplateFont>,
) {
    let scroll: f32 = wheel
        .read()
        .map(|e| match e.unit {
            MouseScrollUnit::Line => e.y,
            MouseScrollUnit::Pixel => e.y / 90.,
        })
        .sum();
    if !run.active
        || matches!(run.phase, RunPhase::Hangar | RunPhase::OpeningEvent)
        || view.seed != Some(run.seed)
    {
        if view.seed.is_some() {
            *view = View::default();
        }
        if !run.active || run.phase != RunPhase::RouteMap {
            return;
        }
        view.seed = Some(run.seed);
    }
    if run.phase != RunPhase::RouteMap {
        view.drag = None;
        return;
    }
    let Ok((viewport, computed, cursor)) = viewport.single() else {
        return;
    };
    let size = computed.size() * computed.inverse_scale_factor();
    let size = if size.min_element() > 0. {
        size
    } else {
        view.size
    };
    if size.min_element() <= 0. {
        return;
    }
    let reachable = run.reachable_nodes();
    let Some(id) = run
        .selected_node
        .filter(|i| reachable.contains(i))
        .or_else(|| reachable.first().copied())
    else {
        return;
    };
    let target = uv(&run.map.nodes[id]);
    let previous = (view.size, view.zoom);
    if view.size != size {
        let old = view.size.max(Vec2::ONE);
        view.pan *= size / old;
        view.size = size;
        view.clamp_pan();
    }
    let blocked = menu.open
        || maps.is_some_and(|m| m.picker_open)
        || overlay.open
        || overlay.confirm.is_some();
    if blocked {
        view.drag = None;
    } else {
        if keys.just_pressed(KeyCode::Equal) || keys.just_pressed(KeyCode::NumpadAdd) {
            view.request(Control::In);
        } else if keys.just_pressed(KeyCode::Minus) || keys.just_pressed(KeyCode::NumpadSubtract) {
            view.request(Control::Out);
        } else if keys.just_pressed(KeyCode::Digit0) || keys.just_pressed(KeyCode::Numpad0) {
            view.request(Control::Fit);
        }
        let selected = view.origin() + target * view.extent();
        let factor = view.zoom;
        let pending = view.pending.take();
        match pending {
            Some(Control::In) | Some(Control::Out) => {
                let step = if matches!(pending, Some(Control::In)) {
                    1.35
                } else {
                    1. / 1.35
                };
                view.zoom_about(factor * step, size * 0.5);
                view.focus(target);
            }
            Some(Control::Fit) => view.zoom_about(1., size * 0.5),
            Some(Control::Locate) => {
                view.zoom_about(factor.max(2.5), size * 0.5);
                view.focus(target);
            }
            _ if view.selected != Some(id) || pending.is_some() => {
                let safe = Rect::from_corners(Vec2::splat(85.), size - Vec2::splat(85.));
                if factor > 1. && !safe.contains(selected) {
                    view.focus(target);
                }
            }
            _ => {}
        }
        if let Some(relative) = cursor.normalized {
            let point = (relative + Vec2::splat(0.5)) * size;
            if cursor.cursor_over() && scroll != 0. {
                view.zoom_about(factor * 1.25_f32.powf(scroll), point);
            }
            if mouse.just_pressed(MouseButton::Left) && cursor.cursor_over() {
                view.drag = Some(point);
            }
            if mouse.pressed(MouseButton::Left)
                && let Some(start) = view.drag
            {
                view.pan += point - start;
                view.clamp_pan();
                view.drag = Some(point);
            } else {
                view.drag = None;
            }
        } else {
            view.drag = None;
        }
    }
    view.selected = Some(id);
    let origin = view.origin();
    if previous == (size, view.zoom)
        && let Ok(mut board) = board.single_mut()
    {
        if (board.left, board.top) != (px(origin.x), px(origin.y)) {
            board.left = px(origin.x);
            board.top = px(origin.y);
        }
        return;
    }
    if let Ok(mut text) = readout.single_mut() {
        **text = format!("{:.0}%", 100. * view.zoom);
    }
    // Pan moves the parent. Only a new scale, selection or resize needs a fresh layout.
    let extent = view.extent();
    commands
        .entity(viewport)
        .despawn_children()
        .with_children(|p| {
            let mut layer = p.spawn((Board, absolute(origin, extent)));
            if let Some(tex) = texture {
                layer.insert(ImageNode::new(tex.handle.clone()));
            }
            layer.with_children(|map| {
                draw(
                    map,
                    &run,
                    id,
                    &reachable,
                    &view,
                    &font.source,
                    font.supports_cjk,
                )
            });
        });
}

fn absolute(pos: Vec2, size: Vec2) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(pos.x),
        top: px(pos.y),
        width: px(size.x),
        height: px(size.y),
        ..default()
    }
}

// Rotated UI quads can extend beyond the parent's axis-aligned clip.
// Intersect the segment with the viewport before applying the rotation.
#[derive(Component)]
pub struct Segment {
    a: Vec2,
    b: Vec2,
    width: f32,
}

impl Segment {
    fn clipped(&self, bounds: Rect) -> Option<(Vec2, Vec2)> {
        let d = self.b - self.a;
        let mut start = 0f32;
        let mut end = 1f32;
        for i in 0..2 {
            if d[i].abs() < 0.0001 {
                if self.a[i] < bounds.min[i] || self.a[i] > bounds.max[i] {
                    return None;
                }
            } else {
                let near = (bounds.min[i] - self.a[i]) / d[i];
                let far = (bounds.max[i] - self.a[i]) / d[i];
                start = start.max(near.min(far));
                end = end.min(near.max(far));
            }
        }
        (end > start).then(|| (self.a + start * d, self.a + end * d))
    }
}

pub fn clip_segments(
    view: Res<View>,
    board: Query<Ref<Node>, With<Board>>,
    mut segments: Query<(&Segment, &mut Node), Without<Board>>,
) {
    let Ok(layer) = board.single() else { return };
    if !layer.is_changed() {
        return;
    }
    let bounds = Rect::from_corners(-view.origin(), view.size - view.origin()).inflate(-2.);
    for (segment, mut node) in &mut segments {
        if let Some((a, b)) = segment.clipped(bounds) {
            let size = Vec2::new(a.distance(b), segment.width);
            *node = absolute((a + b - size) * 0.5, size);
        } else {
            node.display = Display::None;
        }
    }
}

fn stroke(map: &mut ChildSpawnerCommands, a: Vec2, b: Vec2, width: f32, ink: Color) {
    let diff = b - a;
    let size = Vec2::new(diff.length(), width);
    map.spawn((
        Segment { a, b, width },
        absolute((a + b - size) * 0.5, size),
        UiTransform::from_rotation(Rot2::radians(diff.to_angle())),
        BackgroundColor(ink),
    ));
}

fn dot(map: &mut ChildSpawnerCommands, at: Vec2, diameter: f32, ink: Color) {
    let size = Vec2::splat(diameter);
    map.spawn((
        Node {
            border_radius: BorderRadius::MAX,
            border: UiRect::all(px(2)),
            ..absolute(at - size * 0.5, size)
        },
        BorderColor::all(Color::srgb(0.04, 0.09, 0.14)),
        BackgroundColor(ink),
    ));
}

fn tier_ink(tier: RoomTier) -> Color {
    match tier {
        RoomTier::Event => Color::srgb_u8(250, 193, 155),
        RoomTier::RepairHangar => ACCENT_GREEN,
        RoomTier::BlackMarket => ACCENT_ORANGE,
        RoomTier::MiniBoss => ACCENT_GOLD,
        RoomTier::BigBoss => Color::srgb(1., 0.44, 0.41),
        RoomTier::Skirmish => PAPER,
    }
}

struct Label {
    id: usize,
    pin: Vec2,
    rect: Rect,
    caption: String,
    detail: Option<String>,
    ink: Color,
}

fn ink_width(s: &str, font_px: f32) -> f32 {
    s.chars()
        .map(|c| if c.is_ascii() { 0.62 } else { 1.0 })
        .sum::<f32>()
        * font_px
}

// Keep all pins at the true geographic anchors. Spiral the label around the pin
// until it clears neighboring pins, prior labels and, preferably, the flight paths.
fn place(
    pin: Vec2,
    size: Vec2,
    bounds: Rect,
    labels: &[Label],
    pins: &[Vec2],
    edges: &[(usize, usize)],
) -> Rect {
    let half = size * 0.5;
    let lo = bounds.min + half + Vec2::splat(4.);
    let hi = (bounds.max - half - Vec2::splat(4.)).max(lo);
    let mut best = Rect::from_center_size(pin, size);
    let mut least = f32::INFINITY;
    for ring in 0..16 {
        let radius = 10. + ring as f32 * 9.;
        if radius > least {
            break;
        }
        for i in 0..16 {
            let axis = Vec2::from_angle(i as f32 * std::f32::consts::TAU / 16.);
            let unit = axis / axis.abs().max_element();
            let center = (pin + unit * (half + Vec2::splat(radius))).clamp(lo, hi);
            let rect = Rect::from_center_size(center, size);
            let avoid = rect.inflate(8.);
            if labels.iter().any(|l| !l.rect.intersect(avoid).is_empty()) {
                continue;
            }
            if pins.iter().any(|&p| rect.inflate(7.).contains(p)) {
                continue;
            }
            let mut cost = center.distance(pin);
            for &(from, to) in edges {
                let line = Segment {
                    a: pins[from],
                    b: pins[to],
                    width: 1.,
                };
                if line.clipped(rect.inflate(3.)).is_some() {
                    cost += 30.;
                }
            }
            if cost < least {
                least = cost;
                best = rect;
            }
        }
    }
    // The densest approach to Berlin can fill the local ring on small screens.
    // Look in the adjacent open area before allowing a label to cover a pin.
    if !least.is_finite() {
        for row in 0..=((hi.y - lo.y) / 6.).ceil() as usize {
            for col in 0..=((hi.x - lo.x) / 6.).ceil() as usize {
                let center = (lo + Vec2::new(col as f32, row as f32) * 6.).min(hi);
                let distance = center.distance_squared(pin);
                if distance >= least {
                    continue;
                }
                let rect = Rect::from_center_size(center, size);
                if labels
                    .iter()
                    .all(|l| l.rect.intersect(rect.inflate(4.)).is_empty())
                    && pins.iter().all(|&p| !rect.inflate(6.).contains(p))
                {
                    best = rect;
                    least = distance;
                }
            }
        }
    }
    best
}

// Separate neighboring symbols by a few pixels at overview scale. The true
// geographic dot stays in place and the offset shrinks to zero when zoomed.
fn pin_positions(run: &RoguelikeRun, extent: Vec2) -> Vec<Vec2> {
    let mut pins: Vec<_> = run.map.nodes.iter().map(|n| uv(n) * extent).collect();
    for _ in 0..8 {
        let mut done = true;
        for i in 0..pins.len() {
            for j in 0..i {
                let delta = pins[i] - pins[j];
                if delta.length_squared() < 26. * 26. {
                    let away = (delta.normalize_or_zero() * 26. - delta) * 0.5;
                    pins[i] += away;
                    pins[j] -= away;
                    done = false;
                }
            }
        }
        if done {
            break;
        }
    }
    pins
}

fn labels(
    run: &RoguelikeRun,
    chosen: usize,
    reachable: &[usize],
    view: &View,
    cjk: bool,
    pins: &[Vec2],
) -> Vec<Label> {
    let extent = view.extent();
    let bounds = Rect::from_center_size(extent * 0.5, view.size * view.zoom);
    let mut nodes: Vec<_> = run.map.nodes.iter().collect();
    let edges = nodes
        .iter()
        .flat_map(|n| n.next.iter().map(move |&j| (n.id, j)))
        .collect::<Vec<_>>();
    nodes.sort_by_key(|n| {
        (
            n.id != chosen,
            !reachable.contains(&n.id),
            run.current_node != Some(n.id),
            n.tier != RoomTier::BigBoss,
            n.col,
        )
    });
    let mut result = Vec::new();
    let (title_px, detail_px) = view.label_sizes();
    for n in nodes {
        let active = reachable.contains(&n.id);
        let full = active || run.current_node == Some(n.id) || view.zoom >= 1.9;
        let badge = if n.cleared {
            copy(cjk, "完成", "OK")
        } else {
            badge(run, n, cjk)
        };
        let ink = if n.cleared {
            ACCENT_GREEN
        } else if n.id == chosen {
            PAPER
        } else if active {
            TEXT_PRIMARY
        } else {
            tier_ink(n.tier)
        };
        let caption = if full { region(n, cjk) } else { badge }.to_string();
        let detail = full.then(|| format!("{:02}  /  {}", n.col + 1, badge));
        let size = if let Some(ref info) = detail {
            Vec2::new(
                ink_width(&caption, title_px)
                    .max(ink_width(info, detail_px))
                    .ceil()
                    + 20.,
                ((title_px + detail_px) * 1.22).ceil() + 11.,
            )
        } else {
            Vec2::new(ink_width(&caption, 14.).ceil() + 14., 24.)
        };
        let pin = pins[n.id];
        let rect = place(pin, size, bounds, &result, pins, &edges);
        result.push(Label {
            id: n.id,
            pin,
            rect,
            caption,
            detail,
            ink,
        });
    }
    result
}

fn draw(
    map: &mut ChildSpawnerCommands,
    run: &RoguelikeRun,
    chosen: usize,
    reachable: &[usize],
    view: &View,
    f: &FontSource,
    cjk: bool,
) {
    let extent = view.extent();
    let pins = pin_positions(run, extent);
    let tags = labels(run, chosen, reachable, view, cjk, &pins);
    let (title_px, detail_px) = view.label_sizes();
    for (lon, lat, zh, en) in [
        (-11.1, 45.6, "大  西  洋", "ATLANTIC"),
        (-4.1, 54.7, "英 国", "BRITAIN"),
        (4.4, 54.35, "北 海", "NORTH SEA"),
        (0.35, 45.9, "法 国", "FRANCE"),
        (-3.4, 40.2, "西 班 牙", "SPAIN"),
        (3.7, 38.75, "地 中 海", "MEDITERRANEAN"),
        (19.7, 51.7, "波 兰", "POLAND"),
        (18.25, 43.9, "巴 尔 干", "BALKANS"),
        (2.2, 35.8, "北 非", "NORTH AFRICA"),
    ] {
        let at = chart_uv(lon, lat) * extent;
        let size = Vec2::new(ink_width(copy(cjk, zh, en), 16.) + 10., 24.);
        let rect = Rect::from_center_size(at, size);
        if tags
            .iter()
            .any(|t| !t.rect.intersect(rect).is_empty() || rect.contains(t.pin))
        {
            continue;
        }
        map.spawn(Node {
            justify_content: JustifyContent::Center,
            ..absolute(rect.min, size)
        })
        .with_children(|p| {
            text(
                p,
                f,
                copy(cjk, zh, en),
                16.,
                if matches!(en, "ATLANTIC" | "MEDITERRANEAN" | "NORTH SEA") {
                    PAPER.with_alpha(0.68)
                } else {
                    INK.with_alpha(0.53)
                },
            )
        });
    }
    // Draw the highlighted leg last to make it traceable across other routes.
    for highlighted in [false, true] {
        for n in &run.map.nodes {
            let selected = n.id == chosen;
            let current = run.current_node == Some(n.id);
            if highlighted != (selected || current) {
                continue;
            }
            for &to in &n.next {
                let next = &run.map.nodes[to];
                let a = pins[n.id];
                let b = pins[to];
                let flown = n.cleared && next.cleared;
                let bridge = n.id % 3 != to % 3 && next.tier != RoomTier::BigBoss;
                let (color, width) = if selected {
                    (RED, 3.2)
                } else if current {
                    (Color::srgb_u8(14, 100, 112), 2.6)
                } else if flown {
                    (SHADE, 2.6)
                } else if bridge {
                    (INK.with_alpha(0.5), 1.2)
                } else {
                    (INK.with_alpha(0.86), 1.8)
                };
                if bridge && !highlighted && !flown {
                    let count = ((b - a).length() / 15.).ceil().clamp(2., 30.);
                    for i in 0..count as usize {
                        stroke(
                            map,
                            a.lerp(b, i as f32 / count),
                            a.lerp(b, (i as f32 + 0.53) / count),
                            width,
                            color,
                        );
                    }
                } else {
                    stroke(map, a, b, width, color);
                }
                if (highlighted || !bridge) && a.distance(b) > 36. {
                    let tip = a.lerp(b, 0.63);
                    let dir = (b - a).normalize_or_zero();
                    let len = if highlighted { 8. } else { 5. };
                    for side in [-0.64, 0.64] {
                        stroke(
                            map,
                            tip,
                            tip - (dir + dir.perp() * side) * len,
                            width,
                            color,
                        );
                    }
                }
            }
        }
    }
    for tag in &tags {
        stroke(
            map,
            tag.pin,
            tag.pin.clamp(tag.rect.min, tag.rect.max),
            1.3,
            tag.ink.with_alpha(0.76),
        );
    }
    for tag in tags.iter().rev() {
        let n = &run.map.nodes[tag.id];
        let selected = tag.id == chosen;
        let active = reachable.contains(&tag.id);
        let boss = n.tier == RoomTier::BigBoss;
        let (base, edge) = node_colors(n.tier, active, selected, n.cleared);
        let anchor = uv(n) * extent;
        if anchor.distance(tag.pin) > 4. {
            stroke(map, anchor, tag.pin, 1.2, tag.ink);
            dot(map, anchor, 5., tag.ink);
        }
        if active || boss {
            dot(map, tag.pin, 24., tag.ink.with_alpha(0.36));
        }
        map.spawn((
            Node {
                border_radius: BorderRadius::MAX,
                border: UiRect::all(px(2)),
                ..absolute(tag.pin - Vec2::splat(6.), Vec2::splat(12.))
            },
            BorderColor::all(Color::srgb(0.04, 0.09, 0.14)),
            BackgroundColor(tag.ink),
        ));
        if active {
            map.spawn((
                absolute(tag.pin - Vec2::splat(12.), Vec2::splat(24.)),
                Button,
                BackgroundColor(Color::NONE),
                UiAction::MapSelectNode(tag.id),
            ));
        }
        let mut card = map.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: px(2),
                border: UiRect::all(px(if active { 2 } else { 1 })),
                ..absolute(tag.rect.min, tag.rect.size())
            },
            BackgroundColor(base.with_alpha(0.98)),
            BorderColor::all(edge),
        ));
        if active {
            card.insert((
                Button,
                UiAction::MapSelectNode(tag.id),
                BtnStyle::Node {
                    tier: n.tier,
                    reachable: active,
                    selected,
                    cleared: n.cleared,
                },
            ));
        }
        card.with_children(|p| {
            text(
                p,
                f,
                &tag.caption,
                if tag.detail.is_some() { title_px } else { 14. },
                tag.ink,
            );
            if let Some(detail) = &tag.detail {
                text(
                    p,
                    f,
                    detail,
                    detail_px,
                    if selected || n.cleared {
                        tag.ink
                    } else {
                        tier_ink(n.tier)
                    },
                );
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn campaign(seed: u64) -> RoguelikeRun {
        RoguelikeRun::new_campaign(true, STARTER_PLANES[0].into(), seed, RunPhase::RouteMap)
    }

    #[test]
    fn overview_and_zoomed_labels_clear_every_pin_and_each_other() {
        for (w, h, zoom) in [
            (800., 400., 1.),
            (916., 505., 1.),
            (1556., 865., 1.),
            (800., 400., 1.9),
            (916., 505., 2.5),
            (916., 505., 5.),
        ] {
            let view = View {
                size: Vec2::new(w, h),
                zoom,
                ..default()
            };
            let rect = Rect::from_center_size(view.extent() * 0.5, view.size * zoom);
            let mut run = campaign(93);
            let pins = pin_positions(&run, view.extent());
            for (i, &a) in pins.iter().enumerate() {
                assert!(pins.iter().take(i).all(|&b| a.distance(b) >= 25.8));
            }
            for current in std::iter::once(None).chain((0..run.map.nodes.len() - 1).map(Some)) {
                run.current_node = current;
                if let Some(i) = current {
                    run.map.nodes[i].cleared = true;
                }
                let reach = run.reachable_nodes();
                for cjk in [true, false] {
                    let tags = labels(&run, reach[0], &reach, &view, cjk, &pins);
                    assert_eq!(tags.len(), pins.len());
                    for (i, t) in tags.iter().enumerate() {
                        let b = t.rect;
                        assert!(rect.contains(b.min) && rect.contains(b.max));
                        assert!(
                            tags[..i].iter().all(|l| l.rect.intersect(b).is_empty())
                                && pins.iter().all(|&p| !b.inflate(5.).contains(p)),
                            "Overlap in {w}x{h} zoom={zoom}, cjk={cjk}, at {current:?}, tag {} {:?}",
                            t.id,
                            b
                        );
                    }
                }
                if let Some(i) = current {
                    run.map.nodes[i].cleared = false;
                }
            }
        }
    }

    #[test]
    fn wheel_keeps_the_anchor_and_reset_restores_the_entire_chart() {
        let mut view = View {
            size: Vec2::new(916., 505.),
            ..default()
        };
        let mouse = Vec2::new(137., 328.);
        let start = view.origin();
        let anchor = (mouse - start) / view.extent();
        view.zoom_about(2.5, mouse);
        assert!(mouse.distance(view.origin() + anchor * view.extent()) < 0.01);
        view.zoom_about(15., mouse);
        assert_eq!(view.zoom, 5.);
        view.pan += Vec2::new(10000., -10000.);
        view.clamp_pan();
        assert!(view.origin().cmple(Vec2::ZERO).all());
        assert!((view.origin() + view.extent()).cmpge(view.size).all());
        for n in &campaign(1).map.nodes {
            view.focus(uv(n));
            let pos = view.origin() + uv(n) * view.extent();
            assert!(Rect::from_corners(Vec2::ZERO, view.size).contains(pos));
        }
        view.zoom_about(0., mouse);
        assert_eq!(view.origin(), start);
        assert_eq!(view.zoom, 1.);
    }

    #[test]
    fn segment_clipping_handles_offscreen_endpoints_and_vertical_edges() {
        let area = Rect::from_corners(Vec2::ZERO, Vec2::splat(10.));
        let clip = |a, b| Segment { a, b, width: 1. }.clipped(area);
        assert_eq!(
            clip(Vec2::splat(-5.), Vec2::splat(15.)),
            Some((area.min, area.max))
        );
        assert_eq!(
            clip(Vec2::new(2., 15.), Vec2::new(2., 5.)),
            Some((Vec2::new(2., 10.), Vec2::new(2., 5.)))
        );
        assert!(clip(Vec2::new(11., 15.), Vec2::new(11., -2.)).is_none());
    }

    #[test]
    fn seeds_change_routes_without_moving_cities() {
        let base = campaign(1);
        let berlin = base.map.nodes.last().unwrap();
        assert_eq!(uv(berlin), chart_uv(13.4, 52.52));
        assert_eq!(uv(&base.map.nodes[1]), chart_uv(-3.30, 44.15));
        for seed in (3..1000).step_by(2) {
            let run = campaign(seed);
            for (a, b) in run.map.nodes.iter().zip(&base.map.nodes) {
                assert_eq!(uv(a), uv(b));
            }
        }
    }
}
