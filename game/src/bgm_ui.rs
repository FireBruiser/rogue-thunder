//! The hangar and pause menu render the same controls. Neither owns playback.
use super::{Action, Player, Relaxed, SAMPLE_RATE, metadata};
use crate::ai::NameplateFont;
use crate::audio::AudioEventQueue;
use crate::roguelike_ui::{
    air_art::Stationery,
    poster::{Tint, at, block, name_size, sprite},
};
use crate::ui_theme::*;
use bevy::prelude::*;

#[derive(Component)]
pub(super) struct Strip;
#[derive(Component)]
pub(super) struct Progress;

#[derive(Component, Clone, Copy)]
pub(super) enum Label {
    BossCaption,
    Title,
    Info,
    Toggle,
    Next,
    Volume,
    Down,
    Up,
}

pub(crate) fn boss_caption() -> impl Bundle {
    (
        Text::default(),
        TextFont {
            font_size: FontSize::Vw(1.13),
            ..default()
        },
        TextLayout::no_wrap(),
        TextColor(ACCENT_GOLD),
        Label::BossCaption,
    )
}

fn label(parent: &mut ChildSpawnerCommands, id: Label, size: f32, color: Color) {
    parent.spawn((
        Text::default(),
        TextFont {
            font_size: FontSize::Vw(size),
            ..default()
        },
        TextLayout::no_wrap(),
        TextColor(color),
        id,
    ));
}

pub(crate) fn controls(parent: &mut ChildSpawnerCommands, art: &Stationery, x: f32, y: f32) {
    parent
        .spawn((
            Node {
                display: Display::None,
                ..at(x, y, 45., 9.)
            },
            sprite(&art.tab, INK.with_alpha(0.96)),
            Strip,
        ))
        .with_children(|p| {
            for (i, h) in [18., 36., 56., 26., 42.].into_iter().enumerate() {
                block(
                    p,
                    at(5. + i as f32 * 0.84, 50. - h * 0.5, 0.48, h),
                    ACCENT_GOLD,
                );
            }
            for (id, top, size, color) in [
                (Label::Title, 6., 1.48, PAPER),
                (Label::Info, 48., 1.01, ACCENT_CYAN),
            ] {
                p.spawn(Node {
                    justify_content: JustifyContent::FlexStart,
                    overflow: Overflow::clip_x(),
                    ..at(10.7, top, 37.5, 40.)
                })
                .with_children(|b| label(b, id, size, color));
            }
            p.spawn((at(10.7, 91., 37., 2.4), BackgroundColor(BORDER_SUBTLE)))
                .with_children(|b| {
                    b.spawn((at(0., 0., 0., 100.), BackgroundColor(ACCENT_GOLD), Progress));
                });
            for (action, id, left, width, size) in [
                (Action::Toggle, Label::Toggle, 49., 14.4, 1.13),
                (Action::Next, Label::Next, 62.8, 15.8, 1.13),
                (Action::Down, Label::Down, 78., 5.8, 1.72),
                (Action::Up, Label::Up, 90.6, 5.8, 1.55),
            ] {
                p.spawn((
                    Button,
                    action,
                    at(left, 18., width, 64.),
                    sprite(&art.tab, if width < 10. { SHADE } else { INK }),
                    Tint(INK),
                ))
                .with_children(|b| {
                    if width >= 10. {
                        b.spawn((at(0., 0., 100., 100.), sprite(&art.outline, PAPER)));
                    }
                    label(b, id, size, PAPER);
                });
            }
            p.spawn(at(83.7, 18., 7., 64.))
                .with_children(|b| label(b, Label::Volume, 1.08, ACCENT_GOLD));
        });
}

fn clock(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub(super) fn refresh(
    player: Res<Player>,
    sound: Res<AudioEventQueue>,
    font: Res<NameplateFont>,
    art: Res<Stationery>,
    mut strips: Query<&mut Node, With<Strip>>,
    mut bars: Query<&mut Node, (With<Progress>, Without<Strip>)>,
    mut labels: Query<(&Label, &mut Text, &mut TextFont)>,
) {
    let Some((path, position)) = player.current() else {
        for mut node in &mut strips {
            node.display = Display::None;
        }
        for (id, mut text, _) in &mut labels {
            if matches!(id, Label::BossCaption) && !text.0.is_empty() {
                text.0.clear();
            }
        }
        return;
    };
    for mut node in &mut strips {
        if node.display != Display::Flex {
            node.display = Display::Flex;
        }
    }
    let (title, artist) = metadata(path);
    let (elapsed, total) = position.map_or((0., 0), |p| {
        (
            p.frames.load(Relaxed) as f32 / SAMPLE_RATE,
            p.seconds.load(Relaxed),
        )
    });
    let percent_played = if total == 0 {
        0.
    } else {
        (elapsed * 100. / total as f32).min(100.)
    };
    for mut bar in &mut bars {
        if bar.width != percent(percent_played) {
            bar.width = percent(percent_played);
        }
    }
    let zh = font.supports_cjk;
    let lang = |zh_text, en| if zh { zh_text } else { en };
    let muted = sound.muted || player.volume == 0;
    let status = if muted {
        lang("静音", "MUTE")
    } else if !player.enabled {
        lang("已暂停", "PAUSED")
    } else {
        artist
    };
    let duration = if total == 0 {
        String::new()
    } else {
        format!(" / {}", clock(total))
    };
    for (id, mut text, mut tf) in &mut labels {
        let family = art.bold.as_ref().unwrap_or(&font.source);
        if tf.font != *family {
            tf.font = family.clone();
        }
        let value = match id {
            Label::BossCaption if !matches!(player.theme, Some(super::Theme::Boss(_))) => {
                String::new()
            }
            Label::BossCaption if muted || !player.enabled => {
                format!("BGM    {title}    ·    {status}")
            }
            Label::BossCaption => format!("BGM    {title}    ·    {}", clock(elapsed as u64)),
            Label::Title => title.to_owned(),
            Label::Info => format!("{}{duration}    {status}", clock(elapsed as u64)),
            Label::Toggle if player.enabled => lang("暂停  F9", "Pause F9").into(),
            Label::Toggle => lang("播放  F9", "Play F9").into(),
            Label::Next if player.next_replays() => lang("重播 F10", "Replay F10").into(),
            Label::Next => lang("切歌 F10", "Next F10").into(),
            Label::Volume => format!("{}%", player.volume),
            Label::Down => "-".into(),
            Label::Up => "+".into(),
        };
        if text.0 != value {
            if matches!(id, Label::Title) {
                tf.font_size = FontSize::Vw(name_size(title, 16.6, 1.48));
            }
            text.0 = value;
        }
    }
}
