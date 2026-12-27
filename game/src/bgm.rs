//! A shuffled menu playlist, post-flight national themes and pilot/boss music.
//! Only the decoder thread touches the MP3. The stereo mixer never waits for
//! disk I/O or a game frame.
use std::collections::HashMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, mpsc};

use bevy::prelude::*;
use openthunder::settings::Settings;
use rodio::conversions::{ChannelCountConverter, SampleRateConverter};
use rodio::{Decoder, Source};

use super::{AudioEngineHandle, SAMPLE_RATE, sync_flight_audio};
use crate::rewards::Perk;
use crate::roguelike::{EnemyRank, RoguelikeRun, RoomTier, RunPhase};

#[path = "bgm_ui.rs"]
mod ui;
pub(crate) use ui::{boss_caption, controls};

pub(crate) struct BgmPlugin;
impl Plugin for BgmPlugin {
    fn build(&self, app: &mut App) {
        let settings = Settings::load().unwrap_or_default();
        let tracks = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(playlist))
            .unwrap_or_default();
        app.insert_resource(Player::new(tracks, &settings))
            .add_systems(PostUpdate, control.before(sync_flight_audio))
            .add_systems(
                PostUpdate,
                ui::refresh
                    .after(sync_flight_audio)
                    .after(control)
                    .before(bevy::ui::UiSystems::Prepare),
            );
    }
}

fn playlist(dir: &Path) -> Vec<PathBuf> {
    let mut roots = vec![dir];
    // Cargo binaries run from game/target/{debug,release}, even if launched
    // by a shortcut with a different working directory.
    if matches!(
        dir.file_name().and_then(|s| s.to_str()),
        Some("release" | "debug")
    ) && let Some(target) = dir
        .ancestors()
        .skip(1)
        .take(2)
        .find(|p| p.file_name().is_some_and(|s| s == "target"))
        && let Some(repo) = target.ancestors().nth(2)
    {
        roots.push(repo);
    }
    for root in &roots {
        let Ok(entries) = fs::read_dir(root.join("bgm")) else {
            continue;
        };
        let mut tracks: Vec<_> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("mp3"))
                    && path.is_file()
            })
            .collect();
        if !tracks.is_empty() {
            tracks.sort_by_cached_key(|p| p.file_name().unwrap().to_string_lossy().to_lowercase());
            return tracks;
        }
    }
    // Keep pre-player installations working without queuing a duplicate.
    roots
        .iter()
        .map(|p| p.join("music/Danger Zone.mp3"))
        .find(|p| p.is_file())
        .into_iter()
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Theme {
    Mavrick,
    Boss(&'static str),
}

const BOSS_THEMES: [(&str, &str); 5] = [
    ("Japan", "Tatakae"),
    ("Germany", "On-Off"),
    ("USSR", "Wish Me Luck"),
    ("Great Britain", "BURN"),
    ("USA", "ULTRAnumb"),
];

fn reserved_title(title: &str) -> Option<Theme> {
    if title.eq_ignore_ascii_case("Danger Zone") || title.eq_ignore_ascii_case("DangerZone") {
        return Some(Theme::Mavrick);
    }
    BOSS_THEMES.iter().find_map(|&(nation, song)| {
        title
            .eq_ignore_ascii_case(song)
            .then_some(Theme::Boss(nation))
    })
}

fn metadata(path: &Path) -> (&str, &str) {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("MP3");
    // Keep numeric prefixes for sorting, but show the song and region in the player.
    let numbered = stem
        .split_once(" - ")
        .filter(|(n, _)| n.parse::<u16>().is_ok());
    let name = numbered.map_or(stem, |(_, rest)| rest).trim();
    if let Some((region, title)) = name.split_once(['~', '～']) {
        return (title.trim(), region.trim());
    }
    if numbered.is_some()
        && let Some((region, title)) = name.split_once(' ')
        && !region.is_ascii()
        && !title.starts_with("- ")
    {
        return (title.trim(), region);
    }
    // Combat tracks use both "title - artist" and "artist - title".
    let (first, second) = name.split_once(" - ").unwrap_or((name, ""));
    if reserved_title(second.trim()).is_some() {
        (second.trim(), first.trim())
    } else {
        (first.trim(), second.trim())
    }
}

fn combat_theme(path: &Path) -> Option<Theme> {
    let (title, artist) = metadata(path);
    if artist.is_empty() && title.eq_ignore_ascii_case("Blue Stahli") {
        return Some(Theme::Boss("USA"));
    }
    reserved_title(title)
}

fn national_theme(path: &Path, nation: &str) -> bool {
    let region = metadata(path).1;
    let label = match nation {
        "China" => "中系",
        "France" => "法兰西",
        "Italy" => "意系",
        "Sweden" => "瑞系",
        "Israel" => "以色列",
        _ => openthunder::planes::nation_short_zh(nation),
    };
    region.starts_with(label)
}

fn special_theme(run: &RoguelikeRun, in_battle: bool) -> Option<Theme> {
    if !run.active || run.phase == RunPhase::Hangar {
        return None;
    }
    if in_battle && let Some(encounter) = &run.active_encounter {
        match encounter.tier {
            RoomTier::MiniBoss => return None,
            RoomTier::BigBoss => {
                // Keep the original flagship's music even after it has been shot down.
                let flagship = encounter
                    .enemies
                    .iter()
                    .find(|e| e.rank == EnemyRank::BigBoss)?;
                return Some(Theme::Boss(
                    openthunder::planes::find(flagship.plane_name)?.nation,
                ));
            }
            _ => {}
        }
    }
    (run.inventory.pilot == Some(Perk::Mavrick)).then_some(Theme::Mavrick)
}

#[derive(Default)]
struct Position {
    frames: AtomicU64,
    seconds: AtomicU64,
    finished: AtomicBool,
}

/// Four ~93 ms blocks of read-ahead, even for a very long track. Dropping
/// the receiver on skip or shutdown also wakes a blocked decoder and ends it.
pub(super) struct Stream {
    blocks: mpsc::Receiver<Vec<f32>>,
    current: std::vec::IntoIter<f32>,
    position: Arc<Position>,
    gain: f32,
}

// Keep the menu decoder parked at its current frame during a combat theme.
// A separate command slot preserves pending playlist updates during fast transitions.
pub(super) enum ThemeCue {
    Start(Stream),
    End,
}

#[derive(Default)]
pub(super) struct Mixer {
    regular: Option<Stream>,
    theme: Option<Stream>,
    ending: bool,
}

impl Mixer {
    pub(super) fn update(&mut self, mailbox: &mut super::AudioMailbox) {
        if let Some(track) = mailbox.new_track.take() {
            self.regular = Some(track);
        }
        match mailbox.theme_cue.take() {
            Some(ThemeCue::Start(track)) => {
                self.theme = Some(track);
                self.ending = false;
            }
            Some(ThemeCue::End) => self.ending = true,
            None => {}
        }
    }

    #[inline]
    pub(super) fn frame(&mut self, volume: Option<f32>, muted: bool) -> [f32; 2] {
        // Use the same short gain ramps as pause/resume to avoid a click at
        // either cut. Once silent, the regular stream stops consuming samples.
        let park = self.theme.is_some() && !self.ending;
        let mut out = self.regular.as_mut().map_or([0.; 2], |s| {
            s.frame(if park { None } else { volume }, muted)
        });
        if let Some(theme) = &mut self.theme {
            let [left, right] = theme.frame(if self.ending { None } else { volume }, muted);
            out[0] += left;
            out[1] += right;
            if self.ending && theme.gain == 0. {
                self.theme = None;
            }
        }
        out
    }
}

fn decode(
    path: &Path,
    position: &Position,
    blocks: mpsc::SyncSender<Vec<f32>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let decoder = Decoder::try_from(File::open(path)?)?;
    if let Some(length) = decoder.total_duration() {
        position.seconds.store(length.as_secs(), Relaxed);
    }
    let (rate, channels) = (decoder.sample_rate(), decoder.channels());
    info!("BGM: {} ({rate} Hz, {channels} channels)", path.display());
    // Preserve the fractional resampling position across MP3 frame boundaries.
    let stereo = ChannelCountConverter::new(decoder, channels, 2);
    let mut samples = SampleRateConverter::new(stereo, rate, SAMPLE_RATE as u32, 2);
    loop {
        let block: Vec<_> = samples.by_ref().take(8192).collect();
        if block.is_empty() || blocks.send(block).is_err() {
            return Ok(());
        }
    }
}

impl Stream {
    fn open(path: PathBuf, position: Arc<Position>) -> Self {
        let (tx, blocks) = mpsc::sync_channel(4);
        let status = position.clone();
        if let Err(err) = std::thread::Builder::new()
            .name("bgm-decode".into())
            .spawn(move || {
                if let Err(err) = decode(&path, &status, tx) {
                    warn!("Could not play {}: {err}", path.display());
                }
            })
        {
            warn!("Could not start music decoder: {err}");
        }
        Self {
            blocks,
            current: Vec::new().into_iter(),
            position,
            gain: 0.,
        }
    }

    #[inline]
    pub(super) fn frame(&mut self, volume: Option<f32>, muted: bool) -> [f32; 2] {
        // Ramp gain over at most 10 ms so pause, mute and volume changes don't click.
        let target = if muted {
            0.
        } else {
            volume.unwrap_or_default()
        };
        self.gain += (target - self.gain).clamp(-0.0025, 0.0025);
        if volume.is_none() && self.gain == 0. {
            return [0.; 2];
        }
        if self.current.len() < 2 {
            match self.blocks.try_recv() {
                Ok(block) => {
                    self.position
                        .frames
                        .fetch_add((block.len() / 2) as u64, Relaxed);
                    self.current = block.into_iter();
                }
                Err(mpsc::TryRecvError::Empty) => return [0.; 2],
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.position.finished.store(true, Relaxed);
                    return [0.; 2];
                }
            }
        }
        let left = self.current.next().unwrap_or_default();
        let right = self.current.next().unwrap_or_default();
        [left * self.gain, right * self.gain]
    }
}

#[derive(Component, Clone, Copy)]
enum Action {
    Toggle,
    Next,
    Down,
    Up,
}

#[derive(Resource)]
pub(super) struct Player {
    tracks: Vec<PathBuf>,
    index: usize,
    position: Option<Arc<Position>>,
    themes: HashMap<Theme, PathBuf>,
    theme: Option<Theme>,
    theme_position: Option<Arc<Position>>,
    enabled: bool,
    volume: u8,
    in_battle: bool,
    post_flight_nation: Option<&'static str>,
}

impl Player {
    fn new(mut tracks: Vec<PathBuf>, settings: &Settings) -> Self {
        let mut themes = HashMap::new();
        tracks.retain(|path| {
            if let Some(theme) = combat_theme(path) {
                themes.entry(theme).or_insert_with(|| path.clone());
                return false;
            }
            true
        });
        // Keep music randomness independent of the campaign/map seed.
        fastrand::shuffle(&mut tracks);
        Self {
            tracks,
            index: 0,
            position: None,
            themes,
            theme: None,
            theme_position: None,
            enabled: settings.bgm_enabled,
            volume: settings.bgm_volume,
            in_battle: false,
            post_flight_nation: None,
        }
    }

    pub(super) fn gain(&self) -> Option<f32> {
        if !self.enabled || self.current().is_none() {
            return None;
        }
        let level = self.volume as f32 / 100.;
        // Give the finale more presence at normal listening levels while
        // preserving silence at 0% and unity gain at 100%.
        Some(if matches!(self.theme, Some(Theme::Boss(_))) {
            level * (2. - level)
        } else {
            level
        })
    }

    pub(super) fn engine_gain(&self) -> f32 {
        if self.enabled
            && matches!(self.theme, Some(Theme::Boss(_)))
            && self
                .theme_position
                .as_ref()
                .is_some_and(|p| p.frames.load(Relaxed) > 0)
        {
            // Only make space after the mixer has actually received music.
            1. - 0.52 * (self.volume as f32 / 30.).min(1.)
        } else {
            1.
        }
    }

    fn current(&self) -> Option<(&Path, Option<&Position>)> {
        if let Some(theme) = self.theme {
            Some((self.themes.get(&theme)?, self.theme_position.as_deref()))
        } else if self.in_battle {
            None
        } else {
            Some((self.tracks.get(self.index)?, self.position.as_deref()))
        }
    }

    fn update_for_run(&mut self, run: Option<&RoguelikeRun>) {
        if let (Some(theme), Some(pos)) = (self.theme, &self.theme_position)
            && pos.finished.load(Relaxed)
        {
            if pos.frames.load(Relaxed) == 0 {
                self.themes.remove(&theme);
            }
            self.theme_position = None;
        }
        let was_in_battle = self.in_battle;
        self.in_battle =
            run.is_some_and(|r| matches!(r.phase, RunPhase::BossIntro | RunPhase::InCombat));
        if let Some(r) = run
            && was_in_battle
            && !self.in_battle
            && matches!(
                r.phase,
                RunPhase::PostCombatReward
                    | RunPhase::DeathReplay
                    | RunPhase::RunVictory
                    | RunPhase::RunDefeat
            )
        {
            // Resolve once at debrief, before a reward or hangar selection changes the aircraft.
            self.post_flight_nation = openthunder::planes::find(&r.player_plane).map(|p| p.nation);
            if let Some(index) = self.national_track(0) {
                self.select(index);
            }
        }
        if run.is_none_or(|r| matches!(r.phase, RunPhase::Hangar | RunPhase::OpeningEvent)) {
            self.post_flight_nation = None;
        }
        let theme = run
            .and_then(|r| special_theme(r, self.in_battle))
            .filter(|t| self.themes.contains_key(t));
        if theme != self.theme {
            self.theme = theme;
            self.theme_position = None;
        }
        if self.theme.is_none() && !self.in_battle {
            self.update_track();
        }
    }

    fn national_track(&self, start: usize) -> Option<usize> {
        let nation = self.post_flight_nation?;
        (0..self.tracks.len())
            .map(|offset| (start + offset) % self.tracks.len())
            .find(|&i| national_theme(&self.tracks[i], nation))
    }

    fn select(&mut self, index: usize) {
        self.index = index % self.tracks.len();
        self.position = None;
    }

    fn update_track(&mut self) {
        if let Some(position) = &self.position
            && position.finished.load(Relaxed)
        {
            let next = if position.frames.load(Relaxed) == 0 {
                // Don't retry broken files in a tight loop, even with an all-bad playlist.
                self.tracks.remove(self.index);
                self.position = None;
                if self.tracks.is_empty() {
                    return;
                }
                self.index
            } else {
                self.index + 1
            };
            self.select(self.national_track(next).unwrap_or(next));
        }
    }

    fn next_replays(&self) -> bool {
        self.theme.is_some() || self.tracks.len() == 1
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Toggle => self.enabled = !self.enabled,
            Action::Next if self.theme.is_some() => self.theme_position = None,
            Action::Next => {
                self.post_flight_nation = None;
                self.select(self.index + 1);
            }
            Action::Down => self.volume = self.volume.saturating_sub(5),
            Action::Up => self.volume = (self.volume + 5).min(100),
        }
    }
}

fn control(
    mut player: ResMut<Player>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Query<(&Action, &Interaction), Changed<Interaction>>,
    run: Option<Res<RoguelikeRun>>,
    audio: Option<Res<AudioEngineHandle>>,
) {
    let had_theme = player.theme.is_some();
    player.update_for_run(run.as_deref());
    let before = (player.enabled, player.volume);
    if player.current().is_some() {
        for (key, action) in [
            (KeyCode::F9, Action::Toggle),
            (KeyCode::F10, Action::Next),
            (KeyCode::BracketLeft, Action::Down),
            (KeyCode::BracketRight, Action::Up),
        ] {
            if keys.just_pressed(key) {
                player.apply(action);
            }
        }
        for (action, interaction) in &buttons {
            if *interaction == Interaction::Pressed {
                player.apply(*action);
            }
        }
    }
    // Visual proof renders the same controls without opening an audio device.
    let Some(audio) = audio else { return };
    // Also end the combat stream if the menu playlist is empty.
    if had_theme
        && player.theme.is_none()
        && let Ok(mut mailbox) = audio.mailbox.lock()
    {
        mailbox.theme_cue = Some(ThemeCue::End);
    }
    if before != (player.enabled, player.volume) {
        let result = Settings::load().and_then(|mut settings| {
            settings.bgm_enabled = player.enabled;
            settings.bgm_volume = player.volume;
            settings.save()
        });
        if let Err(err) = result {
            warn!("Could not save music settings: {err}");
        }
    }
    if let Some((path, None)) = player.current() {
        let position = Arc::new(Position::default());
        let track = Stream::open(path.to_owned(), position.clone());
        if let Ok(mut mailbox) = audio.mailbox.lock() {
            if player.theme.is_some() {
                mailbox.theme_cue = Some(ThemeCue::Start(track));
                player.theme_position = Some(position);
            } else {
                mailbox.new_track = Some(track);
                player.position = Some(position);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{AudioEventQueue, AudioFlightState, AudioMailbox, AudioSynth};
    use crate::menu::GameMenu;
    use std::sync::Mutex;

    const BERLIN: [(u32, &str, &str, &str); 5] = [
        (300, "Germany", "On-Off - Fjodor.mp3", "On-Off"),
        (301, "Great Britain", "BURN - 2WEI & Edda Hayes.mp3", "BURN"),
        (302, "USA", "Blue Stahli - ULTRAnumb.mp3", "ULTRAnumb"),
        (
            303,
            "USSR",
            "Wish Me Luck - War Thunder OST.mp3",
            "Wish Me Luck",
        ),
        (304, "Japan", "ALIBI Music - Tatakae.mp3", "Tatakae"),
    ];

    fn berlin_run(variant: u32, starter: &str) -> RoguelikeRun {
        let mut run = RoguelikeRun::new_campaign(true, starter.into(), 123, RunPhase::RouteMap);
        run.seen_variants = (300..305).filter(|&id| id != variant).collect();
        let id = run.map.columns.last().unwrap()[0];
        let (_, encounter) = run.preview_sortie(id).unwrap();
        assert_eq!(encounter.variant_id, variant);
        run.enter_briefing_with_encounter(encounter);
        run
    }

    fn library() -> Vec<PathBuf> {
        let mut tracks: Vec<PathBuf> = [
            "01 - 中系主题~The March to the Revival.mp3",
            "02 - 德系主题~Advance Australia.mp3",
            "03 - 苏系主题~Arise, Great Country!.mp3",
            "04 - 美系主题~Freedom, Glory on the March.mp3",
            "05 - 英系主题~Our Island Home.mp3",
            "06 - 法兰西 La Résistance.mp3",
            "07 - 意系主题~Ode Ai Caduti.mp3",
            "08 - 日系主题~Land of the Risen Sun.mp3",
            "09 - 瑞系主题~Northern Wind.mp3",
            "10 - 英系主题(旧)~Duty, Steel My Heart.mp3",
            "11 - 日系主题(旧)~Rolling out the Waves.mp3",
            "12 - 德系主题(旧)~Die Walkure Ride of the Valkyries.mp3",
            "13 - 以色列～Steeled nerves and steady resolve.mp3",
            "Danger Zone - Kenny Loggins.mp3",
        ]
        .into_iter()
        .map(PathBuf::from)
        .collect();
        tracks.extend(BERLIN.iter().map(|entry| PathBuf::from(entry.2)));
        tracks
    }

    fn finished() -> Arc<Position> {
        Arc::new(Position {
            frames: 512.into(),
            finished: true.into(),
            ..default()
        })
    }

    #[test]
    fn shuffled_menu_cycles_limited_to_the_thirteen_national_themes() {
        let files = library();
        assert_eq!(
            metadata(&files[0]),
            ("The March to the Revival", "中系主题")
        );
        assert_eq!(metadata(&files[5]), ("La Résistance", "法兰西"));
        assert_eq!(
            metadata(&files[12]),
            ("Steeled nerves and steady resolve", "以色列")
        );
        let mut run = berlin_run(304, "P-36A Hawk");
        run.phase = RunPhase::Hangar;
        run.inventory.pilot = Some(Perk::Mavrick);
        let mut p = Player::new(files.clone(), &Settings::default());
        for manual in [true, false] {
            let mut played = std::collections::HashSet::new();
            for _ in 0..13 {
                p.update_for_run(Some(&run));
                let path = p.current().unwrap().0.to_owned();
                assert!(files[..13].contains(&path) && played.insert(path));
                if manual {
                    p.apply(Action::Next);
                } else {
                    p.position = Some(finished());
                    p.update_for_run(Some(&run));
                }
            }
        }
        let mut specials = Player::new(files[13..].to_vec(), &Settings::default());
        specials.update_for_run(Some(&run));
        assert!(specials.current().is_none());
    }

    #[test]
    fn debrief_follows_the_flown_aircraft_once_even_if_campaign_and_enemy_differ() {
        for starter in crate::roguelike::STARTER_PLANES {
            let mut run = berlin_run(300, "P-36A Hawk");
            run.player_plane = starter.into();
            let nation = openthunder::planes::find(starter).unwrap().nation;
            for end in [
                RunPhase::PostCombatReward,
                RunPhase::DeathReplay,
                RunPhase::RunDefeat,
                RunPhase::RunVictory,
            ] {
                let mut player = Player::new(library(), &Settings::default());
                run.phase = RunPhase::InCombat;
                player.update_for_run(Some(&run));
                assert_eq!(player.theme, Some(Theme::Boss("Germany")));
                run.phase = end;
                player.update_for_run(Some(&run));
                assert!(national_theme(player.current().unwrap().0, nation));
                let pos = Arc::new(Position::default());
                player.position = Some(pos.clone());
                run.phase = RunPhase::RouteMap;
                player.update_for_run(Some(&run));
                assert!(Arc::ptr_eq(player.position.as_ref().unwrap(), &pos));
                player.position = Some(finished());
                player.update_for_run(Some(&run));
                assert!(national_theme(player.current().unwrap().0, nation));
                player.apply(Action::Next);
                assert!(player.post_flight_nation.is_none());
            }
        }
    }

    #[test]
    fn all_berlin_flights_follow_the_flagship_not_the_player_or_escort() {
        let tracks = library();
        for (variant, nation, filename, title) in BERLIN {
            for starter in crate::roguelike::STARTER_PLANES {
                let mut run = berlin_run(variant, starter);
                run.inventory.pilot = Some(Perk::Mavrick);
                let mut player = Player::new(tracks.clone(), &Settings::default());
                assert_eq!(player.tracks.len(), 13);
                player.update_for_run(Some(&run));
                assert_eq!(player.theme, Some(Theme::Mavrick));
                // Move the boss behind an escort from another squadron.
                let enemies = &mut run.active_encounter.as_mut().unwrap().enemies;
                enemies.swap(0, 2);
                enemies[0].plane_name = starter;
                run.launch_from_briefing();
                assert_eq!(run.phase, RunPhase::BossIntro);
                player.update_for_run(Some(&run));
                assert_eq!(player.theme, Some(Theme::Boss(nation)));
                let (path, _) = player.current().unwrap();
                assert_eq!(path, Path::new(filename));
                assert_eq!(metadata(path).0, title);
                let theme = Arc::new(Position::default());
                player.theme_position = Some(theme.clone());
                run.phase = RunPhase::InCombat;
                player.update_for_run(Some(&run));
                assert!(Arc::ptr_eq(player.theme_position.as_ref().unwrap(), &theme));
                theme.frames.store(1024, Relaxed);
                theme.finished.store(true, Relaxed);
                player.update_for_run(Some(&run));
                assert!(player.theme_position.is_none());
                assert_eq!(player.current().unwrap().0, Path::new(filename));
                player.apply(Action::Next);
                assert_eq!(player.current().unwrap().0, Path::new(filename));
                run.phase = RunPhase::RunVictory;
                player.update_for_run(Some(&run));
                assert_eq!(player.theme, Some(Theme::Mavrick));
                assert_eq!(metadata(player.current().unwrap().0).0, "Danger Zone");
            }
        }
    }

    #[test]
    fn ace_is_silent_and_missing_or_broken_finale_never_leaks_other_music() {
        let mut run = berlin_run(304, "P-36A Hawk");
        run.inventory.pilot = Some(Perk::Mavrick);
        run.launch_from_briefing();
        let mut p = Player::new(library(), &Settings::default());
        run.active_encounter.as_mut().unwrap().tier = RoomTier::MiniBoss;
        for phase in [RunPhase::BossIntro, RunPhase::InCombat] {
            run.phase = phase;
            p.update_for_run(Some(&run));
            assert!(p.current().is_none());
            assert_eq!(p.gain(), None);
        }
        run.phase = RunPhase::PostCombatReward;
        p.update_for_run(Some(&run));
        assert_eq!(p.theme, Some(Theme::Mavrick));
        run.phase = RunPhase::InCombat;
        run.active_encounter.as_mut().unwrap().tier = RoomTier::BigBoss;
        p.update_for_run(Some(&run));
        assert_eq!(p.theme, Some(Theme::Boss("Japan")));
        p.theme_position = Some(Arc::new(Position {
            finished: true.into(),
            ..default()
        }));
        for _ in 0..3 {
            p.update_for_run(Some(&run));
            assert!(p.current().is_none());
            assert_eq!(p.gain(), None);
        }
    }

    fn test_app(player: Player, run: RoguelikeRun) -> (App, Arc<Mutex<AudioMailbox>>) {
        let mut app = App::new();
        let mailbox = Arc::new(Mutex::new(AudioMailbox {
            state: default(),
            events: default(),
            wt_bank: None,
            new_track: None,
            theme_cue: None,
        }));
        app.add_plugins(MinimalPlugins)
            .init_resource::<GameMenu>()
            .init_resource::<AudioEventQueue>()
            .init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(AudioEngineHandle {
                mailbox: mailbox.clone(),
                _driver: None,
            })
            .insert_resource(player)
            .insert_resource(run)
            .add_systems(PostUpdate, (control, sync_flight_audio).chain());
        (app, mailbox)
    }

    #[test]
    fn ordinary_combat_silences_only_music_even_with_pause_menu_open() {
        let mut player = Player::new(
            vec!["01 - 中系主题~The March to the Revival.mp3".into()],
            &Settings::default(),
        );
        let position = Arc::new(Position::default());
        player.position = Some(position.clone());
        let run = RoguelikeRun::new_campaign(true, "P-36A Hawk".into(), 123, RunPhase::Hangar);
        let (mut app, mailbox) = test_app(player, run);

        for phase in [
            RunPhase::Hangar,
            RunPhase::RouteMap,
            RunPhase::Briefing,
            RunPhase::InCombat,
            RunPhase::DeathReplay,
            RunPhase::PostCombatReward,
            RunPhase::Hangar,
        ] {
            app.world_mut().resource_mut::<RoguelikeRun>().phase = phase;
            app.world_mut().resource_mut::<GameMenu>().open = phase == RunPhase::InCombat;
            app.update();
            let player = app.world().resource::<Player>();
            assert!(Arc::ptr_eq(player.position.as_ref().unwrap(), &position));
            let mb = mailbox.lock().unwrap();
            assert!(mb.new_track.is_none());
            assert_eq!(
                mb.state.music_gain,
                (phase != RunPhase::InCombat).then_some(0.3)
            );
            assert!(!mb.state.muted);
        }
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyM);
        app.update();
        assert!(mailbox.lock().unwrap().state.muted);
        assert!(app.world().resource::<Player>().enabled);
    }

    #[test]
    fn mavrick_loops_across_campaign_sortie_and_debrief_until_replaced() {
        let mut run =
            RoguelikeRun::new_campaign(true, "P-36A Hawk".into(), 123, RunPhase::RouteMap);
        let mut p = Player::new(library(), &Settings::default());
        run.inventory.pilot = Some(Perk::Mavrick);
        p.update_for_run(Some(&run));
        let pos = Arc::new(Position::default());
        p.theme_position = Some(pos.clone());
        for phase in [
            RunPhase::RouteMap,
            RunPhase::Briefing,
            RunPhase::InCombat,
            RunPhase::PostCombatReward,
            RunPhase::BlackMarket,
        ] {
            run.phase = phase;
            p.update_for_run(Some(&run));
            assert_eq!(metadata(p.current().unwrap().0).0, "Danger Zone");
            assert!(Arc::ptr_eq(p.theme_position.as_ref().unwrap(), &pos));
        }
        p.theme_position = Some(finished());
        p.update_for_run(Some(&run));
        assert!(p.theme_position.is_none());
        assert_eq!(p.theme, Some(Theme::Mavrick));
        p.apply(Action::Next);
        assert_eq!(p.theme, Some(Theme::Mavrick));
        p.apply(Action::Toggle);
        run.inventory.pilot = None;
        p.update_for_run(Some(&run));
        assert!(national_theme(p.current().unwrap().0, "USA"));
        assert_eq!(p.gain(), None);
    }

    #[test]
    fn playlist_loops_and_drops_unplayable_tracks() {
        let mut player = Player::new(vec!["A.mp3".into(), "B.mp3".into()], &Settings::default());
        for (frames, expected, remaining) in
            [(512, 1, 2), (512, 0, 2), (0, 0, 1), (512, 0, 1), (0, 0, 0)]
        {
            player.position = Some(Arc::new(Position {
                frames: frames.into(),
                seconds: 0.into(),
                finished: true.into(),
            }));
            player.update_track();
            assert_eq!(player.index, expected);
            assert_eq!(player.tracks.len(), remaining);
            assert!(player.position.is_none());
        }
    }

    fn buffered_stream(level: f32) -> Stream {
        let (tx, blocks) = mpsc::sync_channel(1);
        tx.send(vec![level; 8192]).unwrap();
        Stream {
            blocks,
            current: Vec::new().into_iter(),
            position: default(),
            gain: 0.,
        }
    }

    #[test]
    fn mixer_parks_and_resumes_the_regular_decoder_across_a_finale() {
        let mut mailbox = AudioMailbox {
            state: default(),
            events: default(),
            wt_bank: None,
            new_track: Some(buffered_stream(0.5)),
            theme_cue: None,
        };
        let mut mix = Mixer::default();
        mix.update(&mut mailbox);
        for _ in 0..512 {
            mix.frame(Some(0.4), false);
        }
        assert_eq!(mix.frame(Some(0.4), false), [0.2; 2]);
        mailbox.theme_cue = Some(ThemeCue::Start(buffered_stream(-0.5)));
        mix.update(&mut mailbox);
        for _ in 0..512 {
            mix.frame(Some(0.4), false);
        }
        let left = mix.regular.as_ref().unwrap().current.len();
        for _ in 0..1024 {
            assert_eq!(mix.frame(Some(0.4), false), [-0.2; 2]);
        }
        assert_eq!(mix.regular.as_ref().unwrap().current.len(), left);
        mailbox.theme_cue = Some(ThemeCue::End);
        mix.update(&mut mailbox);
        for _ in 0..512 {
            mix.frame(Some(0.4), false);
        }
        assert!(mix.theme.is_none());
        assert_eq!(mix.regular.as_ref().unwrap().current.len(), left - 1024);
        assert_eq!(mix.frame(Some(0.4), false), [0.2; 2]);
    }

    #[test]
    fn music_pauses_but_master_mute_advances_silently() {
        let mut stream = buffered_stream(0.5);
        for _ in 0..512 {
            stream.frame(Some(0.4), false);
        }
        assert_eq!(stream.frame(Some(0.4), false), [0.2; 2]);
        for _ in 0..512 {
            stream.frame(None, false);
        }
        let paused = stream.current.len();
        assert_eq!(stream.frame(None, false), [0.; 2]);
        assert_eq!(paused, stream.current.len());
        assert_eq!(stream.frame(Some(0.4), true), [0.; 2]);
        assert_eq!(paused - 2, stream.current.len());
        for _ in 0..512 {
            stream.frame(Some(0.8), false);
        }
        assert_eq!(stream.frame(Some(0.8), false), [0.4; 2]);
    }

    #[test]
    fn boss_mix_only_reduces_engine_noise_while_music_is_playing() {
        let mut run = berlin_run(304, "P-36A Hawk");
        let mut player = Player::new(library(), &Settings::default());
        run.launch_from_briefing();
        player.update_for_run(Some(&run));
        assert_eq!(player.engine_gain(), 1.);
        let pos = Arc::new(Position::default());
        player.theme_position = Some(pos.clone());
        pos.frames.store(4096, Relaxed);
        assert!(player.engine_gain() < 0.6);
        assert!(player.gain().unwrap() > 0.3);
        player.apply(Action::Toggle);
        assert_eq!(player.engine_gain(), 1.);
        assert!(player.gain().is_none());
        player.apply(Action::Toggle);
        player.volume = 0;
        assert_eq!(player.engine_gain(), 1.);
        assert_eq!(player.gain(), Some(0.));
        player.volume = 100;
        assert_eq!(player.gain(), Some(1.));
        player.volume = 30;
        run.phase = RunPhase::RunVictory;
        player.update_for_run(Some(&run));
        assert_eq!(player.engine_gain(), 1.);
        assert_eq!(player.gain(), Some(0.3));
    }

    #[test]
    #[ignore = "requires the local Tatakae MP3; compares the final stereo mix with and without music"]
    fn japanese_finale_is_audible_in_the_flight_mix() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/release");
        let player = Player::new(playlist(&dir), &Settings::default());
        let (mut app, mailbox) = test_app(player, berlin_run(304, "I-153 M-62"));
        let (mut mix, mut effects) = (AudioSynth::new(), AudioSynth::new());
        if let Some(bank) = crate::wt_audio::load_wt_sound_bank(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../models"),
        ) {
            eprintln!("Local effects: {} clips", bank.loaded_clips);
            mix.set_wt_bank(bank.clone());
            effects.set_wt_bank(bank);
        }
        app.update();
        mix.music.update(&mut mailbox.lock().unwrap());
        app.world_mut()
            .resource_mut::<RoguelikeRun>()
            .launch_from_briefing();
        for phase in [RunPhase::BossIntro, RunPhase::InCombat] {
            if phase == RunPhase::InCombat {
                app.world_mut().resource_mut::<RoguelikeRun>().phase = phase;
            }
            app.update();
            assert_eq!(app.world().resource::<RoguelikeRun>().phase, phase);
            let player = app.world().resource::<Player>();
            assert_eq!(metadata(player.current().unwrap().0).0, "Tatakae");
            let pos = player.theme_position.clone().unwrap();
            let mut pcm = [0i16; 1024];
            let mut baseline = [0i16; 1024];
            // Start both synths from the same noise seed, with only the
            // real mix receiving the stream through the game's mailbox.
            {
                let mut mb = mailbox.lock().unwrap();
                mix.music.update(&mut mb);
                let start = std::time::Instant::now();
                while pos.frames.load(Relaxed) == 0 {
                    assert!(start.elapsed().as_secs() < 3, "no decoded frames");
                    std::thread::sleep(std::time::Duration::from_millis(2));
                    mix.render_i16(&mb.state, &mut pcm);
                    effects.render_i16(&mb.state, &mut baseline);
                }
            }
            let before = pos.frames.load(Relaxed);
            app.update();
            let mut state = mailbox.lock().unwrap().state;
            state.throttle = 1.;
            state.ias_mps = 145.;
            state.engine_profile = crate::wt_audio::WtEngineProfile::for_plane("I-153 M-62");
            assert!(state.music_gain.is_some() && !state.muted);
            let mut sfx = 0.;
            let mut music = 0.;
            for _ in 0..432 {
                mix.render_i16(&state, &mut pcm);
                effects.render_i16(&state, &mut baseline);
                for (&sample, &fx) in pcm.iter().zip(&baseline) {
                    sfx += (fx as f64).powi(2);
                    music += (sample as f64 - fx as f64).powi(2);
                }
            }
            let played = pos.frames.load(Relaxed);
            eprintln!(
                "{phase:?}: {played} frames, effects RMS {:.0}, music RMS {:.0}, music vs effects {:.1} dB",
                (sfx / (432. * 1024.)).sqrt(),
                (music / (432. * 1024.)).sqrt(),
                10. * (music / sfx).log10()
            );
            assert!(played > before + 4 * SAMPLE_RATE as u64);
            assert!(
                music > sfx * 0.1,
                "theme buried more than 10 dB below engine at default volume"
            );
        }
    }

    #[test]
    #[ignore = "requires a local MP3 in bgm; decodes and mixes offline without a device"]
    fn verify_local_mp3() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/release");
        let paths = playlist(&dir);
        assert!(!paths.is_empty(), "local music");
        for path in paths {
            verify_track(path);
        }
    }

    fn verify_track(path: PathBuf) {
        let position = Arc::new(Position::default());
        let mut synth = AudioSynth::new();
        synth.music.regular = Some(Stream::open(path.clone(), position.clone()));
        let state = AudioFlightState {
            music_gain: Some(0.3),
            ..default()
        };
        let mut pcm = [0i16; 1024];
        let mut peak = 0;
        let start = std::time::Instant::now();
        while !position.finished.load(Relaxed) {
            assert!(start.elapsed().as_secs() < 30, "decoder stalled");
            synth.render_i16(&state, &mut pcm);
            peak = peak.max(pcm.iter().map(|s| s.unsigned_abs()).max().unwrap());
        }
        let seconds = position.frames.load(Relaxed) as f64 / SAMPLE_RATE as f64;
        let reported = position.seconds.load(Relaxed);
        eprintln!(
            "{}: {seconds:.3} s decoded, {reported} s reported, peak {peak}",
            path.display()
        );
        assert!(peak > 100 && seconds > 0.);
        assert!(reported == 0 || (seconds - reported as f64).abs() < 1.1);
    }
}
