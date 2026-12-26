//! Aviation print palette shared by the menus, chart and flight instruments.
use bevy::prelude::*;
use bevy::ui_render::{ExtractedUiItem, ExtractedUiNodes, RenderUiSystems};

/// Apply the same rightward slant to CJK, Latin, numbers and their shadows.
/// The bundled fonts do not all have an italic face. Shear glyph quads around
/// their individual centers so line breaks and button hit areas stay intact.
pub(crate) fn install_type_style(app: &mut App) {
    use bevy::render::{ExtractSchedule, RenderApp};
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(
            ExtractSchedule,
            slant_type.after(RenderUiSystems::ExtractText),
        );
    }
}

fn slant_type(mut ui: ResMut<ExtractedUiNodes>) {
    let slope = 12_f32.to_radians().tan();
    let ExtractedUiNodes { uinodes, glyphs } = &mut *ui;
    for node in uinodes {
        let ExtractedUiItem::Glyphs { range } = &node.item else {
            continue;
        };
        let x = node.transform.matrix2.x_axis;
        node.transform.matrix2.y_axis -= slope * x;
        for glyph in &mut glyphs[range.clone()] {
            glyph.translation.x += slope * glyph.translation.y;
        }
    }
}

pub const PAPER: Color = Color::srgb_u8(255, 235, 193);
pub const INK: Color = Color::srgb_u8(7, 29, 40);
pub const RED: Color = Color::srgb_u8(201, 45, 24);
pub const SHADE: Color = Color::srgb_u8(19, 62, 73);
pub const BG_OVERLAY_DARK: Color = Color::srgba_u8(4, 23, 33, 221);
pub const BG_OVERLAY_LIGHT: Color = Color::srgba_u8(4, 23, 33, 161);
pub const PANEL_BG: Color = Color::srgba_u8(6, 30, 42, 245);
pub const CARD_HOVER: Color = Color::srgb_u8(26, 83, 93);
pub const HUD_PANEL_BG: Color = Color::srgba_u8(5, 29, 42, 188);
pub const BORDER_SUBTLE: Color = Color::srgba_u8(255, 226, 175, 109);
pub const ACCENT_GOLD: Color = Color::srgb_u8(255, 192, 98);
pub const ACCENT_CYAN: Color = Color::srgb_u8(158, 215, 208);
pub const ACCENT_GREEN: Color = Color::srgb_u8(145, 216, 165);
pub const ACCENT_ORANGE: Color = Color::srgb_u8(255, 161, 83);
pub const ACCENT_RED: Color = Color::srgb_u8(255, 112, 79);
pub const ACCENT_CRIMSON: Color = Color::srgb_u8(255, 75, 50);
pub const TEXT_PRIMARY: Color = PAPER;
pub const TEXT_SECONDARY: Color = Color::srgb_u8(221, 210, 185);
pub const TEXT_MUTED: Color = Color::srgb_u8(157, 173, 166);
pub const BTN_PRIMARY_HOVER: Color = Color::srgb_u8(229, 66, 30);

/// Color representing a part's structural integrity `0.0..=1.0`.
pub fn integrity_color(integrity: f32) -> Color {
    if integrity <= 0.01 {
        Color::srgba(0.22, 0.24, 0.28, 0.92)
    } else if integrity < 0.30 {
        ACCENT_RED
    } else if integrity < 0.60 {
        ACCENT_ORANGE
    } else if integrity < 0.88 {
        ACCENT_GOLD
    } else {
        ACCENT_GREEN
    }
}

/// Spawn a clean horizontal progress/stat bar (`width` px wide, `height` px tall)
/// with a labelled value and colored fill bar.
#[allow(dead_code)]
pub fn spawn_stat_bar_row(
    parent: &mut ChildSpawnerCommands,
    font: &FontSource,
    label: &str,
    value_text: &str,
    fill_frac: f32,
    fill_color: Color,
) {
    let pct = (fill_frac.clamp(0.0, 1.0) * 100.0).clamp(0.0, 100.0);
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(3),
            width: percent(100),
            ..default()
        })
        .with_children(|row| {
            row.spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                width: percent(100),
                ..default()
            })
            .with_children(|hdr| {
                hdr.spawn((
                    Text::new(label),
                    TextFont {
                        font: font.clone(),
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(TEXT_SECONDARY),
                ));
                hdr.spawn((
                    Text::new(value_text),
                    TextFont {
                        font: font.clone(),
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(TEXT_PRIMARY),
                ));
            });

            row.spawn((
                Node {
                    width: percent(100),
                    height: px(7),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.04, 0.06, 0.09, 0.95)),
            ))
            .with_children(|track| {
                track.spawn((
                    Node {
                        width: percent(pct),
                        height: percent(100),
                        ..default()
                    },
                    BackgroundColor(fill_color),
                ));
            });
        });
}
