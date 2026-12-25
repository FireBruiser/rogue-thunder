//! Unified military-aviation UI design tokens & reusable widget helpers.
//!
//! Warm gunmetal-slate surfaces, aviation brass/amber accents, clear hierarchy,
//! and crisp hover/active colors inspired by War Thunder Hangar & tactical
//! operations briefings.

use bevy::prelude::*;

// --- Surface & Panel Palette ---
pub const BG_OVERLAY_DARK: Color = Color::srgba(0.03, 0.05, 0.08, 0.84);
pub const BG_OVERLAY_LIGHT: Color = Color::srgba(0.03, 0.05, 0.08, 0.52);
pub const PANEL_BG: Color = Color::srgba(0.07, 0.10, 0.14, 0.93);
#[allow(dead_code)]
pub const PANEL_ALT: Color = Color::srgba(0.09, 0.13, 0.19, 0.94);
pub const CARD_BG: Color = Color::srgba(0.10, 0.14, 0.20, 0.95);
pub const CARD_HOVER: Color = Color::srgba(0.15, 0.21, 0.30, 0.97);
pub const CARD_SELECTED: Color = Color::srgba(0.19, 0.24, 0.31, 0.98);
pub const HUD_PANEL_BG: Color = Color::srgba(0.04, 0.07, 0.10, 0.72);

// --- Borders ---
pub const BORDER_SUBTLE: Color = Color::srgba(0.32, 0.42, 0.54, 0.42);
pub const BORDER_ACTIVE: Color = Color::srgba(0.95, 0.72, 0.24, 0.95);
pub const BORDER_HOVER: Color = Color::srgba(0.68, 0.82, 0.96, 0.82);

// --- Semantic Accents ---
pub const ACCENT_GOLD: Color = Color::srgb(0.96, 0.74, 0.26);
pub const ACCENT_CYAN: Color = Color::srgb(0.42, 0.82, 0.98);
pub const ACCENT_GREEN: Color = Color::srgb(0.36, 0.92, 0.56);
pub const ACCENT_ORANGE: Color = Color::srgb(0.98, 0.58, 0.22);
pub const ACCENT_RED: Color = Color::srgb(0.96, 0.32, 0.34);
pub const ACCENT_CRIMSON: Color = Color::srgb(1.0, 0.22, 0.36);

// --- Text Hierarchy ---
pub const TEXT_PRIMARY: Color = Color::srgb(0.94, 0.96, 0.98);
pub const TEXT_SECONDARY: Color = Color::srgb(0.72, 0.78, 0.86);
pub const TEXT_MUTED: Color = Color::srgb(0.50, 0.56, 0.64);

// --- Primary Action Buttons ---
pub const BTN_PRIMARY_BG: Color = Color::srgba(0.78, 0.54, 0.14, 0.95);
pub const BTN_PRIMARY_HOVER: Color = Color::srgba(0.94, 0.68, 0.20, 0.98);
#[allow(dead_code)]
pub const BTN_PRIMARY_TEXT: Color = Color::srgb(0.06, 0.07, 0.09);

pub const BTN_SECONDARY_BG: Color = Color::srgba(0.13, 0.18, 0.26, 0.94);
pub const BTN_SECONDARY_HOVER: Color = Color::srgba(0.20, 0.27, 0.38, 0.96);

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
