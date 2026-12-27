//! War Thunder resource path auto-selector, native Windows folder picker,
//! and live official-retail War Thunder running-process guard.
//!
//! Responsibilities:
//! 1. **Auto-discovery**: scans Windows Steam Registry (`libraryfolders.vdf` across all drives),
//!    Gaijin Launcher registry keys, and standard Retail / Offline installation paths.
//! 2. **First-launch interactive selector**: on first launch (`WtResourceMode::Unset`), if no
//!    War Thunder installation is detected automatically, prompts the user to either manually pick
//!    their War Thunder folder (via native Windows folder browser) or play with built-in default
//!    models, persisting the choice to `settings.conf`.
//! 3. **Official Retail War Thunder live running detection**: uses native Win32 Toolhelp32 +
//!    `QueryFullProcessImageNameW` (zero console flash, zero external crates) to detect running
//!    official War Thunder / BattlEye / EAC processes (`aces.exe`, `aces_BE.exe`,
//!    `beac_wt_mlauncher.exe`, `eac_wt_mlauncher.exe`, `gaijin_downloader.exe`, and WT's own
//!    `launcher.exe`), warning and safely falling back (to Offline client or default models) at
//!    startup AND pausing new disk reads with a HUD alert if launched mid-game.
//! 4. **In-game switching**: callable from the `Esc` Pause Menu (or `--choose-wt-dir`) to switch
//!    between Retail, Offline, Custom folder, or Built-in Default Models with one-click relaunch.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{OnceLock, RwLock};

use bevy::prelude::*;
use openthunder::settings::{Settings, WtResourceMode};

use crate::ui_theme::*;

/// Kind of local War Thunder installation or extracted resource library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WtClientKind {
    /// Isolated standalone directory extracted by Rogue Thunder (never touches official WT at runtime).
    Extracted,
    /// Official Retail / Steam War Thunder client (ships with BattlEye/EAC launchers & `warthunder.yup`).
    Retail,
    /// Standalone offline client (e.g. `D:\WarThunderOffline\0.9.5+\client`).
    Offline,
}

impl WtClientKind {
    pub fn label_zh(self, is_uhq: bool) -> &'static str {
        match (self, is_uhq) {
            (Self::Extracted, true) => "独立提取资源 (高清)",
            (Self::Extracted, false) => "独立提取资源",
            (Self::Retail, true) => "正式版 (超清)",
            (Self::Retail, false) => "正式版",
            (Self::Offline, true) => "离线版 (超清)",
            (Self::Offline, false) => "离线版",
        }
    }

    pub fn label_en(self, is_uhq: bool) -> &'static str {
        match (self, is_uhq) {
            (Self::Extracted, true) => "Extracted (HD)",
            (Self::Extracted, false) => "Extracted",
            (Self::Retail, true) => "Retail (UHQ)",
            (Self::Retail, false) => "Retail",
            (Self::Offline, true) => "Offline (UHQ)",
            (Self::Offline, false) => "Offline",
        }
    }
}

/// Validated local War Thunder installation candidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WtInstallCandidate {
    pub path: PathBuf,
    pub kind: WtClientKind,
    pub is_uhq: bool,
}

impl WtInstallCandidate {
    pub fn short_label(&self, cjk: bool) -> &'static str {
        if cjk {
            self.kind.label_zh(self.is_uhq)
        } else {
            self.kind.label_en(self.is_uhq)
        }
    }
}

/// One detected running War Thunder process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningWtProcess {
    pub pid: u32,
    pub exe_name: String,
    pub exe_path: Option<PathBuf>,
    pub is_retail: bool,
}

/// Snapshot of currently running War Thunder / Anti-Cheat client processes.
#[derive(Clone, Debug, Default)]
pub struct RunningWtReport {
    pub processes: Vec<RunningWtProcess>,
}

impl RunningWtReport {
    pub fn retail_running(&self) -> bool {
        self.processes.iter().any(|p| p.is_retail)
    }

    pub fn any_running(&self) -> bool {
        !self.processes.is_empty()
    }

    pub fn is_dir_in_use(&self, dir: &Path) -> bool {
        let target = normalize_path_key(dir);
        self.processes.iter().any(|p| {
            p.exe_path
                .as_deref()
                .is_some_and(|ep| normalize_path_key(ep).starts_with(&target))
        })
    }

    pub fn summary(&self) -> String {
        self.processes
            .iter()
            .map(|p| format!("{} (PID {})", p.exe_name, p.pid))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Outcome returned to `main()` before Bevy window creation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupFlow {
    Continue,
    ExitRequested,
}

/// Active resource state resolved at startup and shared across plugins.
#[derive(Clone, Debug, Default)]
pub struct ResolvedWtState {
    pub active: Option<WtInstallCandidate>,
    pub discovered: Vec<WtInstallCandidate>,
    pub retail_running_at_boot: bool,
    pub initial_process_summary: String,
}

static STARTUP_STATE: OnceLock<RwLock<ResolvedWtState>> = OnceLock::new();
static RETAIL_WT_LIVE_RUNNING: AtomicBool = AtomicBool::new(false);

fn state_lock() -> &'static RwLock<ResolvedWtState> {
    STARTUP_STATE.get_or_init(|| RwLock::new(ResolvedWtState::default()))
}

/// Returns the startup-resolved War Thunder directory (`Some(Some(path))` if WT selected,
/// `Some(None)` if Default Models chosen, `None` if `initialize_startup_wt_source` hasn't run,
/// e.g. inside `cargo test`).
pub fn startup_selected_dir() -> Option<Option<PathBuf>> {
    STARTUP_STATE
        .get()
        .and_then(|lock| lock.read().ok())
        .map(|s| s.active.as_ref().map(|c| c.path.clone()))
}

/// Returns a snapshot of the active startup-resolved WT state (if initialized).
pub fn active_wt_state() -> ResolvedWtState {
    state_lock()
        .read()
        .map(|s| s.clone())
        .unwrap_or_default()
}

/// True if the active WT directory is an official Retail installation AND an official Retail
/// War Thunder process is currently detected running on this machine.
pub fn should_pause_retail_disk_reads() -> bool {
    if !RETAIL_WT_LIVE_RUNNING.load(Ordering::Relaxed) {
        return false;
    }
    STARTUP_STATE
        .get()
        .and_then(|l| l.read().ok())
        .is_some_and(|s| s.active.as_ref().is_some_and(|c| c.kind == WtClientKind::Retail))
}

/// True if official Retail War Thunder is currently detected running.
pub fn retail_wt_live_running() -> bool {
    RETAIL_WT_LIVE_RUNNING.load(Ordering::Relaxed)
}

fn normalize_path_key(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\");
    let trimmed = s.trim_end_matches('\\').to_ascii_lowercase();
    trimmed
        .strip_prefix(r"\\?\")
        .unwrap_or(&trimmed)
        .to_string()
}

/// Classifies a validated WT directory as Extracted vs Official Retail vs Offline and detects HD/UHQ textures.
pub fn classify_wt_dir(dir: &Path) -> (WtClientKind, bool) {
    let is_uhq = dir.join("content.hq").is_dir()
        || dir.join("content").join("pkg_uhq_aircraft.ver").is_file()
        || dir.join("content").join("uhq_aircraft").is_dir();
    if crate::wt_extractor::is_extracted_wt_dir(dir) {
        return (WtClientKind::Extracted, is_uhq);
    }
    let low = normalize_path_key(dir);
    let is_offline = low.contains("offline")
        || dir.join("offline-native").is_dir()
        || dir.join("offline").is_dir();
    let is_retail = !is_offline
        && (dir.join("BattlEye").is_dir()
            || dir.join("warthunder.yup").is_file()
            || dir.join("yupmaster.blk").is_file()
            || dir.join("beac.zip").is_file()
            || dir.join("aces_BE.exe").is_file()
            || dir.join("beac_wt_mlauncher.exe").is_file()
            || dir.join("eac_wt_mlauncher.exe").is_file()
            || low.contains(r"\steamapps\common\war thunder"));
    let kind = if is_retail {
        WtClientKind::Retail
    } else {
        WtClientKind::Offline
    };
    (kind, is_uhq)
}

/// Checks if a directory itself is a valid War Thunder root (contains `aces.vromfs.bin` + `content/`).
pub fn is_valid_wt_root(dir: &Path) -> bool {
    if !dir.is_dir() || !dir.join("aces.vromfs.bin").is_file() || !dir.join("content").is_dir() {
        return false;
    }
    dir.join("content").join("base").join("res").is_dir()
        || dir.join("patch").join("content").join("base").join("res").is_dir()
}

/// Returns a display-friendly path with real NTFS casing and without `\\?\` verbatim prefix.
fn pretty_path(dir: &Path) -> PathBuf {
    if let Ok(canon) = std::fs::canonicalize(dir) {
        let s = canon.to_string_lossy();
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
        return canon;
    }
    dir.to_path_buf()
}

/// Validates a user-selected or candidate path. If the user accidentally selected a subfolder
/// such as `War Thunder\win64` or `War Thunder\content`, automatically resolves to the real root!
pub fn validate_wt_dir(raw: &Path) -> Result<WtInstallCandidate, String> {
    let mut probe = Some(raw);
    for _ in 0..3 {
        let Some(cand) = probe else { break };
        if is_valid_wt_root(cand) {
            let clean = pretty_path(cand);
            let (kind, is_uhq) = classify_wt_dir(&clean);
            return Ok(WtInstallCandidate {
                path: clean,
                kind,
                is_uhq,
            });
        }
        probe = cand.parent();
    }
    Err(format!(
        "所选目录不是有效的《战争雷霆》根目录：\n{}\n\n请确认目录内同时包含 aces.vromfs.bin 和 content 文件夹。",
        raw.display()
    ))
}

/// Parses Steam's `libraryfolders.vdf` text and extracts all library root paths.
pub fn parse_steam_library_vdf(vdf_text: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for line in vdf_text.lines() {
        let trimmed = line.trim();
        // Match lines like: `"path"        "D:\\SteamLibrary"`
        let Some(rest) = trimmed.strip_prefix("\"path\"") else {
            continue;
        };
        let rest = rest.trim();
        if let Some(inner) = rest.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
            let unescaped = inner.replace("\\\\", "\\");
            if !unescaped.is_empty() {
                out.push(PathBuf::from(unescaped));
            }
        }
    }
    out
}

/// Discovers all valid local War Thunder installations (existing extracted folders first,
/// then Steam Registry + `libraryfolders.vdf` across all drives, Gaijin launcher registry,
/// and common Retail / Offline folders).
pub fn discover_all_wt_installations() -> Vec<WtInstallCandidate> {
    let mut raw_candidates: Vec<PathBuf> = Vec::new();

    // 0. Check already-extracted standalone folders adjacent to the EXE or in config dir
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            raw_candidates.push(exe_dir.join(crate::wt_extractor::DEFAULT_EXTRACTED_SUBDIR));
        }
    }
    raw_candidates.push(
        openthunder::keybinds::config_dir().join(crate::wt_extractor::DEFAULT_EXTRACTED_SUBDIR),
    );

    // 1. Windows Registry: Steam install path + all Steam library folders in libraryfolders.vdf
    #[cfg(windows)]
    {
        for steam_root in win_detect_steam_roots() {
            raw_candidates.push(steam_root.join("steamapps").join("common").join("War Thunder"));
            let vdf_path = steam_root.join("steamapps").join("libraryfolders.vdf");
            if let Ok(text) = std::fs::read_to_string(&vdf_path) {
                for lib in parse_steam_library_vdf(&text) {
                    raw_candidates.push(lib.join("steamapps").join("common").join("War Thunder"));
                }
            }
        }
        for reg_wt in win_detect_gaijin_wt_roots() {
            raw_candidates.push(reg_wt);
        }
    }

    // 2. Standard Retail Steam & Standalone paths across common drives
    for p in [
        r"C:\Program Files (x86)\Steam\steamapps\common\War Thunder",
        r"C:\Program Files\Steam\steamapps\common\War Thunder",
        r"D:\Steam\steamapps\common\War Thunder",
        r"D:\SteamLibrary\steamapps\common\War Thunder",
        r"E:\Steam\steamapps\common\War Thunder",
        r"E:\SteamLibrary\steamapps\common\War Thunder",
        r"F:\SteamLibrary\steamapps\common\War Thunder",
        r"G:\SteamLibrary\steamapps\common\War Thunder",
        r"C:\WarThunder",
        r"D:\WarThunder",
        r"E:\WarThunder",
        r"C:\Games\War Thunder",
        r"D:\Games\War Thunder",
        r"D:\WarThunderOffline\0.9.5+\client",
        r"C:\WarThunderOffline\0.9.5+\client",
        r"E:\WarThunderOffline\0.9.5+\client",
    ] {
        raw_candidates.push(PathBuf::from(p));
    }

    // Deduplicate and validate
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for path in raw_candidates {
        if let Ok(cand) = validate_wt_dir(&path) {
            let key = normalize_path_key(&cand.path);
            if seen.insert(key) {
                found.push(cand);
            }
        }
    }
    found
}

/// Pure classifier for one OS process `(exe_name, exe_path)` -> `Some(is_retail)` if it is a
/// War Thunder / BattlEye / EAC game process, or `None` for unrelated processes.
pub fn classify_process_entry(exe_name: &str, exe_path: Option<&Path>) -> Option<bool> {
    let name = exe_name.to_ascii_lowercase();
    match name.as_str() {
        "aces_be.exe" | "beac_wt_mlauncher.exe" | "eac_wt_mlauncher.exe" | "gaijin_downloader.exe" => {
            Some(true)
        }
        "aces.exe" | "aces-min-cpu.exe" => {
            if let Some(ep) = exe_path {
                // `win64\aces.exe` -> grandparent is WT root
                let root = ep
                    .parent()
                    .and_then(|p| if is_valid_wt_root(p) { Some(p) } else { p.parent() });
                if let Some(r) = root {
                    let (kind, _) = classify_wt_dir(r);
                    return Some(kind == WtClientKind::Retail);
                }
                let low = normalize_path_key(ep);
                if low.contains("offline") {
                    return Some(false);
                }
            }
            Some(true)
        }
        "launcher.exe" => {
            let ep = exe_path?;
            let dir = ep.parent()?;
            let low = normalize_path_key(ep);
            if is_valid_wt_root(dir)
                || dir.join("warthunder.yup").is_file()
                || low.contains("war thunder")
                || low.contains("warthunder")
            {
                let (kind, _) = classify_wt_dir(dir);
                Some(kind == WtClientKind::Retail)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Scans live OS processes and reports any running War Thunder / Anti-Cheat client processes.
pub fn detect_running_wt_processes() -> RunningWtReport {
    #[cfg(windows)]
    {
        win_scan_wt_processes()
    }
    #[cfg(not(windows))]
    {
        RunningWtReport::default()
    }
}

/// Runs once at the very start of `main()` before Bevy window & asset plugins initialize.
pub fn initialize_startup_wt_source(settings: &mut Settings) -> StartupFlow {
    let args: Vec<String> = std::env::args().collect();
    let probe_mode = crate::p0_probe::enabled() || args.iter().any(|a| a == "--p0-probe");
    let force_choose = args.iter().any(|a| a == "--choose-wt-dir");
    let simulate_missing = args.iter().any(|a| a == "--simulate-missing-wt");

    let running = detect_running_wt_processes();
    RETAIL_WT_LIVE_RUNNING.store(running.retail_running(), Ordering::Relaxed);

    let discovered = if simulate_missing {
        Vec::new()
    } else {
        discover_all_wt_installations()
    };

    let finish = |active: Option<WtInstallCandidate>, running_rep: &RunningWtReport| -> StartupFlow {
        RETAIL_WT_LIVE_RUNNING.store(running_rep.retail_running(), Ordering::Relaxed);
        if let Ok(mut guard) = state_lock().write() {
            guard.active = active;
            guard.discovered = discovered.clone();
            guard.retail_running_at_boot = running_rep.retail_running();
            guard.initial_process_summary = running_rep.summary();
        }
        StartupFlow::Continue
    };

    // 0a. Headless CLI extraction (`--headless-extract <src_wt_dir> <dest_dir>`) for automated tests & scripting
    if let Some(pos) = args.iter().position(|a| a == "--headless-extract") {
        if let (Some(src), Some(dst)) = (args.get(pos + 1), args.get(pos + 2)) {
            match validate_wt_dir(Path::new(src)) {
                Ok(cand) => match crate::wt_extractor::extract_headless(&cand.path, Path::new(dst)) {
                    Ok(summary) => {
                        println!(
                            "WT_EXTRACT_OK dest='{}' files={} copied={} skipped={} total_bytes={} copied_bytes={} elapsed_s={:.1} aircraft={} maps={}",
                            summary.dest_dir.display(),
                            summary.total_files,
                            summary.copied_files,
                            summary.skipped_files,
                            summary.total_bytes,
                            summary.copied_bytes,
                            summary.elapsed_secs,
                            summary.aircraft_count,
                            summary.map_count,
                        );
                    }
                    Err(e) => {
                        eprintln!("WT_EXTRACT_ERR: {e}");
                        std::process::exit(1);
                    }
                },
                Err(e) => {
                    eprintln!("WT_EXTRACT_INVALID_SRC: {e}");
                    std::process::exit(1);
                }
            }
            return StartupFlow::ExitRequested;
        }
    }

    // 0b. Explicit `--no-wt-assets`
    if args.iter().any(|a| a == "--no-wt-assets") {
        return finish(None, &running);
    }

    // 1. Explicit `--extract-to <dest_dir>`: run real-time visual progress bar extraction into `<dest_dir>`
    if let Some(pos) = args.iter().position(|a| a == "--extract-to") {
        if let Some(dest_arg) = args.get(pos + 1) {
            let src_cand = args
                .iter()
                .position(|a| a == "--wt-dir")
                .and_then(|i| args.get(i + 1))
                .and_then(|p| validate_wt_dir(Path::new(p)).ok())
                .or_else(|| pick_best_source_for_extraction(&discovered));
            if let Some(src) = src_cand {
                if let Some((extracted, rep)) =
                    extract_from_source_to_dest(src, Path::new(dest_arg), &discovered)
                {
                    settings.wt_resource_mode = WtResourceMode::Extracted;
                    settings.wt_game_dir = extracted.path.to_string_lossy().into_owned();
                    let _ = settings.save();
                    return finish(Some(extracted), &rep);
                }
                return StartupFlow::ExitRequested;
            }
        }
    }

    // 2. Explicit `--wt-dir <path>` or `WT_GAME_DIR` environment variable
    let explicit_path = args
        .iter()
        .position(|a| a == "--wt-dir")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("WT_GAME_DIR").map(PathBuf::from));

    if let Some(p) = explicit_path {
        if let Ok(cand) = validate_wt_dir(&p) {
            if !probe_mode && cand.kind != WtClientKind::Extracted {
                match guard_running_retail_at_startup(cand, &discovered) {
                    GuardChoice::UseCandidate(c, rep) => return finish(Some(c), &rep),
                    GuardChoice::UseDefaultModels(rep) => return finish(None, &rep),
                    GuardChoice::Exit => return StartupFlow::ExitRequested,
                }
            }
            return finish(Some(cand), &running);
        }
    }

    // 3. Forced interactive extraction wizard (`--choose-wt-dir`)
    if force_choose && !probe_mode {
        return run_first_launch_extract_wizard(settings, &discovered, discovered.is_empty());
    }

    // 4. Respect previously saved user preference unless `Unset` (first launch)
    if !simulate_missing {
        match settings.wt_resource_mode {
            WtResourceMode::DefaultModels => {
                return finish(None, &running);
            }
            WtResourceMode::Extracted | WtResourceMode::Auto | WtResourceMode::Custom => {
                if !settings.wt_game_dir.is_empty() {
                    if let Ok(cand) = validate_wt_dir(Path::new(&settings.wt_game_dir)) {
                        // Isolated extracted folder NEVER touches Official Retail WT -> launch immediately!
                        if cand.kind == WtClientKind::Extracted || probe_mode {
                            return finish(Some(cand), &running);
                        }
                        match guard_running_retail_at_startup(cand, &discovered) {
                            GuardChoice::UseCandidate(c, rep) => return finish(Some(c), &rep),
                            GuardChoice::UseDefaultModels(rep) => return finish(None, &rep),
                            GuardChoice::Exit => return StartupFlow::ExitRequested,
                        }
                    }
                }
                // Saved folder moved/deleted -> fall through to auto-extracted lookup / extraction wizard!
            }
            WtResourceMode::Unset => {}
        }
    }

    // 5. First launch (or moved saved path): if an already-extracted standalone library exists nearby,
    //    bind it immediately with zero prompt and zero touch on Official Retail WT!
    if let Some(extracted) = discovered
        .iter()
        .find(|c| c.kind == WtClientKind::Extracted)
        .cloned()
    {
        if !probe_mode {
            settings.wt_resource_mode = WtResourceMode::Extracted;
            settings.wt_game_dir = extracted.path.to_string_lossy().into_owned();
            let _ = settings.save();
        }
        return finish(Some(extracted), &running);
    }

    // 6. Headless `--p0-probe` smoke tests must never block on interactive dialogs.
    if probe_mode {
        let picked = pick_best_source_for_extraction(&discovered);
        return finish(picked, &running);
    }

    // 7. Interactive first launch: extract War Thunder resources into a dedicated target directory
    //    (with real-time progress bar) so gameplay NEVER affects Official Retail War Thunder!
    run_first_launch_extract_wizard(settings, &discovered, discovered.is_empty())
}

/// Picks the best War Thunder source client for extraction (prefers Offline if Retail is running;
/// otherwise prefers Retail UHQ / Retail / Offline).
fn pick_best_source_for_extraction(discovered: &[WtInstallCandidate]) -> Option<WtInstallCandidate> {
    let running = detect_running_wt_processes();
    if running.retail_running() {
        discovered
            .iter()
            .find(|c| c.kind == WtClientKind::Offline)
            .or_else(|| discovered.iter().find(|c| c.kind == WtClientKind::Retail))
            .cloned()
    } else {
        discovered
            .iter()
            .find(|c| c.kind == WtClientKind::Retail && c.is_uhq)
            .or_else(|| discovered.iter().find(|c| c.kind == WtClientKind::Retail))
            .or_else(|| discovered.iter().find(|c| c.kind == WtClientKind::Offline))
            .cloned()
    }
}

enum GuardChoice {
    UseCandidate(WtInstallCandidate, RunningWtReport),
    UseDefaultModels(RunningWtReport),
    Exit,
}

/// Checks if the chosen candidate is a Retail client currently running (or its folder is actively
/// in use by a running WT process). Offers safe Chinese options if so.
fn guard_running_retail_at_startup(
    cand: WtInstallCandidate,
    discovered: &[WtInstallCandidate],
) -> GuardChoice {
    loop {
        let rep = detect_running_wt_processes();
        let conflict = (cand.kind == WtClientKind::Retail && rep.retail_running())
            || rep.is_dir_in_use(&cand.path);
        if !conflict {
            return GuardChoice::UseCandidate(cand, rep);
        }

        let offline_alt = discovered
            .iter()
            .find(|c| c.kind == WtClientKind::Offline && !rep.is_dir_in_use(&c.path));

        if let Some(off) = offline_alt {
            let msg = format!(
                "检测到正式版《战争雷霆》正在运行中！\n\
                 运行进程：{}\n\n\
                 为避免与反作弊程序冲突或触发文件占用，不建议在正式版战雷运行时读取其客户端文件。\n\n\
                 已自动发现本机离线版战雷：\n{}\n\n\
                 - 点击「是(Y)」：改用离线版战雷作为安全来源\n\
                 - 点击「否(N)」：本次使用内置默认模型游玩\n\
                 - 点击「取消」：取消（关闭正式版战雷后再试）",
                rep.summary(),
                off.path.display()
            );
            match native_msgbox_yes_no_cancel("肉鸽雷霆 · 检测到正式版战雷正在运行", &msg, true) {
                DialogChoice::Yes => return GuardChoice::UseCandidate(off.clone(), rep),
                DialogChoice::No => return GuardChoice::UseDefaultModels(rep),
                DialogChoice::Cancel => return GuardChoice::Exit,
            }
        } else {
            let msg = format!(
                "检测到正式版《战争雷霆》正在运行中！\n\
                 运行进程：{}\n\n\
                 为避免与反作弊程序（BattlEye/EAC）冲突或文件占用，请先关闭《战争雷霆》客户端后再读取或提取正式版资源。\n\n\
                 - 点击「是(Y)」：我已关闭战雷，立即重新检测\n\
                 - 点击「否(N)」：本次改用内置默认模型游玩\n\
                 - 点击「取消」：取消操作",
                rep.summary()
            );
            match native_msgbox_yes_no_cancel("肉鸽雷霆 · 检测到正式版战雷正在运行", &msg, true) {
                DialogChoice::Yes => continue,
                DialogChoice::No => return GuardChoice::UseDefaultModels(rep),
                DialogChoice::Cancel => return GuardChoice::Exit,
            }
        }
    }
}

/// Guards against extracting from a Retail WT install while Official Retail WT is running, then
/// runs the real-time progress bar extraction into `raw_dest`.
fn extract_from_source_to_dest(
    source: WtInstallCandidate,
    raw_dest: &Path,
    discovered: &[WtInstallCandidate],
) -> Option<(WtInstallCandidate, RunningWtReport)> {
    // 1. Check Official Retail WT running BEFORE touching any source file!
    let safe_source = match guard_running_retail_at_startup(source, discovered) {
        GuardChoice::UseCandidate(c, _) => c,
        GuardChoice::UseDefaultModels(_) | GuardChoice::Exit => return None,
    };

    // 2. Run native Windows real-time progress bar extraction!
    match crate::wt_extractor::extract_with_progress_window(&safe_source.path, raw_dest) {
        Ok(summary) => {
            let avg_mbs = if summary.elapsed_secs > 0.05 && summary.copied_bytes > 0 {
                format!(
                    "（本次复制 {} · 均速 {:.0} MB/s）",
                    crate::wt_extractor::format_bytes(summary.copied_bytes),
                    (summary.copied_bytes as f64 / 1_048_576.0) / (summary.elapsed_secs as f64),
                )
            } else {
                String::new()
            };
            let done_msg = format!(
                "《战争雷霆》独立资源库提取完成！\n\n\
                 提取目录：{}\n\
                 已提取文件：{} 个（新复制 {} / 已存在跳过 {}）\n\
                 总大小：{} · 耗时 {:.1} 秒{}\n\
                 覆盖内容：{} 架全五系战机高清模型与涂装 + {} 张空战地图 + 260 条原声音效\n\n\
                 今后游玩将完全从该独立目录加载，绝不再访问或影响正式版《战争雷霆》！",
                summary.dest_dir.display(),
                summary.total_files,
                summary.copied_files,
                summary.skipped_files,
                crate::wt_extractor::format_bytes(summary.total_bytes),
                summary.elapsed_secs,
                avg_mbs,
                summary.aircraft_count,
                summary.map_count,
            );
            native_msgbox_ok("肉鸽雷霆 · 资源提取完成", &done_msg, false);
            let cand = validate_wt_dir(&summary.dest_dir).ok()?;
            Some((cand, detect_running_wt_processes()))
        }
        Err(crate::wt_extractor::ExtractError::Cancelled) => {
            native_msgbox_ok(
                "肉鸽雷霆 · 已取消提取",
                "已安全取消本次资源提取（所有未完成的临时文件均已自动清理，支持随时重新提取并自动续传）。",
                false,
            );
            None
        }
        Err(err) => {
            native_msgbox_ok("肉鸽雷霆 · 资源提取失败", &err.to_string(), true);
            None
        }
    }
}

/// Interactive helper: prompts user for target folder (and source folder if `source_opt` is `None`)
/// and extracts into an isolated standalone directory with a real-time progress bar.
/// If the user picks an ALREADY extracted directory as source, binds it directly with zero copy!
fn prompt_and_extract_interactive(
    source_opt: Option<WtInstallCandidate>,
    discovered: &[WtInstallCandidate],
) -> Option<(WtInstallCandidate, RunningWtReport)> {
    let source = match source_opt {
        Some(c) => c,
        None => loop {
            let picked_src = native_pick_folder_dialog(
                "第 1 步：请选择《战争雷霆》游戏源目录（或已提取好的 wt_extracted 独立目录）",
            )?;
            match validate_wt_dir(&picked_src) {
                Ok(cand) => {
                    if cand.kind == WtClientKind::Extracted {
                        return Some((cand, detect_running_wt_processes()));
                    }
                    break cand;
                }
                Err(e) => {
                    native_msgbox_ok("肉鸽雷霆 · 源目录校验失败", &e, true);
                }
            }
        },
    };

    loop {
        let picked_dest = native_pick_folder_dialog(
            "请选择资源提取的目标目录（将创建独立的 wt_extracted 资源库，需要约 8-9 GB 空间，绝不修改正式版）",
        )?;
        match crate::wt_extractor::resolve_extraction_target(&source.path, &picked_dest) {
            Ok(resolved_dest) => {
                if let Some(res) = extract_from_source_to_dest(source.clone(), &resolved_dest, discovered) {
                    return Some(res);
                }
                return None;
            }
            Err(e) => {
                native_msgbox_ok("肉鸽雷霆 · 目标目录不可用", &e.to_string(), true);
            }
        }
    }
}

/// First-launch (or forced) interactive wizard: extracts War Thunder resources into a dedicated
/// isolated directory with real-time progress bar, or launches with built-in default models.
fn run_first_launch_extract_wizard(
    settings: &mut Settings,
    discovered: &[WtInstallCandidate],
    not_found_automatically: bool,
) -> StartupFlow {
    let auto_source = pick_best_source_for_extraction(discovered);

    loop {
        let prompt = if let Some(ref src) = auto_source {
            let live = detect_running_wt_processes();
            let running_tip = if live.retail_running() {
                format!("\n[!] 当前检测到正式版战雷正在运行（{}），建议先关闭战雷再提取。\n", live.summary())
            } else {
                String::new()
            };
            format!(
                "已自动探测到本机《战争雷霆》客户端：\n\
                 [{}] {}\n{running_tip}\n\
                 为保证完全不影响正式版游戏与反作弊程序，本游戏会将所需的空战资源（602 架全五系战机高清模型与涂装、61 张空战地图、260 条原声音效及特效云层，仅约 8-9 GB，不复制坦克/海战/步兵）提取到你指定的独立目录中；提取完成后游玩将不再访问正式版目录！\n\n\
                 - 点击「是(Y)」：选择提取目标目录并立即提取（显示实时进度条）\n\
                 - 点击「否(N)」：暂不提取，使用内置默认模型直接开始游玩\n\
                 - 点击「取消」：退出游戏\n\n\
                 （随时可在游戏内按 Esc 暂停菜单重新提取或切换资源库）",
                src.short_label(true),
                src.path.display(),
            )
        } else if not_found_automatically {
            "首次启动未在常见位置自动找到《战争雷霆》游戏目录。\n\n\
             为保证不影响正式版游戏，本游戏支持从本地《战争雷霆》客户端将所需的 602 架战机高清模型与涂装、61 张空战地图及 260 条原声音效提取到独立目录中游玩（只读提取，不修改原游戏）。\n\n\
             - 点击「是(Y)」：手动选择战雷目录并提取到指定目标目录（或直接绑定已提取目录）\n\
             - 点击「否(N)」：使用内置默认模型直接开始游玩\n\
             - 点击「取消」：退出游戏\n\n\
             （随时可在游戏内按 Esc 暂停菜单重新提取或切换资源库）"
                .to_string()
        } else {
            "肉鸽雷霆 · 战争雷霆独立资源提取向导\n\n\
             - 点击「是(Y)」：选择战雷源目录与提取目标目录并开始提取（显示实时进度条）\n\
             - 点击「否(N)」：使用内置默认模型游玩\n\
             - 点击「取消」：退出"
                .to_string()
        };

        match native_msgbox_yes_no_cancel("肉鸽雷霆 · 游戏资源提取设置", &prompt, false) {
            DialogChoice::Yes => {
                if let Some((cand, rep)) = prompt_and_extract_interactive(auto_source.clone(), discovered) {
                    settings.wt_resource_mode = WtResourceMode::Extracted;
                    settings.wt_game_dir = cand.path.to_string_lossy().into_owned();
                    let _ = settings.save();
                    RETAIL_WT_LIVE_RUNNING.store(rep.retail_running(), Ordering::Relaxed);
                    if let Ok(mut guard) = state_lock().write() {
                        guard.active = Some(cand);
                        guard.discovered = discovered.to_vec();
                        guard.retail_running_at_boot = rep.retail_running();
                        guard.initial_process_summary = rep.summary();
                    }
                    return StartupFlow::Continue;
                }
                // Cancelled or error -> return to prompt so user can retry or choose default models
                continue;
            }
            DialogChoice::No => {
                settings.wt_resource_mode = WtResourceMode::DefaultModels;
                settings.wt_game_dir.clear();
                let _ = settings.save();
                let rep = detect_running_wt_processes();
                RETAIL_WT_LIVE_RUNNING.store(rep.retail_running(), Ordering::Relaxed);
                if let Ok(mut guard) = state_lock().write() {
                    guard.active = None;
                    guard.discovered = discovered.to_vec();
                    guard.retail_running_at_boot = rep.retail_running();
                    guard.initial_process_summary = rep.summary();
                }
                return StartupFlow::Continue;
            }
            DialogChoice::Cancel => return StartupFlow::ExitRequested,
        }
    }
}

/// Called from the in-game `Esc` Pause Menu button: lets the player extract War Thunder assets
/// into an isolated target folder (with real-time progress bar), bind an existing extracted folder,
/// or switch to Built-in Default Models. Returns `true` if the user chose to relaunch immediately.
pub fn open_in_game_resource_switcher() -> bool {
    let mut settings = Settings::load_or_create();
    let discovered = discover_all_wt_installations();
    let cur_state = active_wt_state();
    let cur_desc = match &cur_state.active {
        Some(c) => format!("[{}] {}", c.short_label(true), c.path.display()),
        None => "内置默认模型".to_string(),
    };
    let live = detect_running_wt_processes();
    let running_note = if live.retail_running() {
        format!("\n[!] 检测到正式版战雷正在运行：{}", live.summary())
    } else if live.any_running() {
        format!("\n检测到离线版战雷正在运行：{}（仅只读不影响）", live.summary())
    } else {
        "\n正式版战雷运行状态：未运行（可安全提取）".to_string()
    };

    let auto_source = pick_best_source_for_extraction(&discovered);
    let extract_hint = match &auto_source {
        Some(s) => format!(
            "从 [{}] 提取独立资源库到指定目录（带实时进度条）",
            s.short_label(true)
        ),
        None => "手动选择战雷源目录并提取到指定目录（带实时进度条）".to_string(),
    };
    let toggle_label = if cur_state.active.is_some() {
        "切换为「内置默认模型游玩」（或选择其它已提取目录）"
    } else {
        "手动选择已提取好的独立资源目录"
    };

    let msg = format!(
        "当前资源来源：{cur_desc}{running_note}\n\n\
         - 点击「是(Y)」：{extract_hint}\n\
         - 点击「否(N)」：{toggle_label}\n\
         - 点击「取消」：保持当前设置返回游戏"
    );

    let changed = match native_msgbox_yes_no_cancel("肉鸽雷霆 · 管理游戏资源库", &msg, false) {
        DialogChoice::Yes => {
            if let Some((cand, _)) = prompt_and_extract_interactive(auto_source, &discovered) {
                settings.wt_resource_mode = WtResourceMode::Extracted;
                settings.wt_game_dir = cand.path.to_string_lossy().into_owned();
                let _ = settings.save();
                true
            } else {
                false
            }
        }
        DialogChoice::No => {
            if cur_state.active.is_some() {
                settings.wt_resource_mode = WtResourceMode::DefaultModels;
                settings.wt_game_dir.clear();
                let _ = settings.save();
                true
            } else if let Some(picked) = native_pick_folder_dialog(
                "请选择已提取好的 wt_extracted 独立资源目录（包含 aces.vromfs.bin 和 content）",
            ) {
                match validate_wt_dir(&picked) {
                    Ok(cand) => {
                        settings.wt_resource_mode = if cand.kind == WtClientKind::Extracted {
                            WtResourceMode::Extracted
                        } else {
                            WtResourceMode::Custom
                        };
                        settings.wt_game_dir = cand.path.to_string_lossy().into_owned();
                        let _ = settings.save();
                        true
                    }
                    Err(e) => {
                        native_msgbox_ok("肉鸽雷霆 · 目录校验失败", &e, true);
                        false
                    }
                }
            } else {
                false
            }
        }
        DialogChoice::Cancel => false,
    };

    if !changed {
        return false;
    }

    let relaunch_msg = format!(
        "新资源配置已保存到 settings.conf！\n模式：{}\n路径：{}\n\n是否立即重启游戏以加载新资源？",
        settings.wt_resource_mode.as_str(),
        if settings.wt_game_dir.is_empty() {
            "内置默认模型"
        } else {
            &settings.wt_game_dir
        }
    );
    if native_msgbox_yes_no("肉鸽雷霆 · 资源库设置已保存", &relaunch_msg) {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).spawn();
            return true;
        }
    }
    false
}

/// Concise status string for the `Esc` Pause Menu resource button.
pub fn pause_menu_resource_label(cjk: bool) -> (String, Color) {
    let st = active_wt_state();
    let live_retail = retail_wt_live_running();
    match &st.active {
        Some(cand) => {
            if cand.kind == WtClientKind::Extracted {
                let tag = cand.short_label(cjk);
                let s = if cjk {
                    format!("资源库     /     {tag}     点击管理")
                } else {
                    format!("Assets: {tag} (Click to manage)")
                };
                (s, ACCENT_CYAN)
            } else if cand.kind == WtClientKind::Retail && live_retail {
                let s = if cjk {
                    "资源库  /  [!] 正式版运行中·请提取独立库  点击提取".to_string()
                } else {
                    "Assets: [!] Retail Running - Click to Extract".to_string()
                };
                (s, ACCENT_GOLD)
            } else {
                let tag = cand.short_label(cjk);
                let s = if cjk {
                    format!("资源库     /     战雷{tag}     点击提取独立库")
                } else {
                    format!("Assets: WT {tag} (Click to extract)")
                };
                (s, ACCENT_CYAN)
            }
        }
        None => {
            let s = if cjk {
                "资源库     /     内置默认模型     点击提取战雷资源".to_string()
            } else {
                "Assets: Built-in Default (Click to extract WT)".to_string()
            };
            (s, TEXT_SECONDARY)
        }
    }
}

// ============================================================================
// Bevy Plugin: Periodic Live Retail WT Monitor & Non-Intrusive Top Warning Strip
// ============================================================================

#[derive(Resource)]
struct LiveGuardTimer {
    timer: Timer,
    last_summary: String,
}

#[derive(Component)]
struct RetailGuardBanner;

#[derive(Component)]
struct RetailGuardText;

pub struct WtResourceGuardPlugin;

impl Plugin for WtResourceGuardPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(LiveGuardTimer {
            timer: Timer::from_seconds(3.0, TimerMode::Repeating),
            last_summary: String::new(),
        })
        .add_systems(PostStartup, spawn_retail_guard_banner)
        .add_systems(Update, poll_live_retail_wt_guard);
    }
}

fn spawn_retail_guard_banner(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(8.0),
                left: Val::Percent(18.0),
                width: Val::Percent(64.0),
                padding: UiRect::axes(Val::Px(14.0), Val::Px(7.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(1.5)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgba(0.18, 0.04, 0.04, 0.92)),
            BorderColor::all(ACCENT_GOLD),
            GlobalZIndex(45),
            RetailGuardBanner,
        ))
        .with_children(|p| {
            p.spawn((
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(ACCENT_GOLD),
                RetailGuardText,
            ));
        });
}

fn poll_live_retail_wt_guard(
    time: Res<Time<Real>>,
    mut guard: ResMut<LiveGuardTimer>,
    font: Option<Res<crate::ai::NameplateFont>>,
    mut banner: Query<&mut Node, With<RetailGuardBanner>>,
    mut label: Query<(&mut Text, &mut TextFont), With<RetailGuardText>>,
) {
    if !guard.timer.tick(time.delta()).just_finished() {
        return;
    }
    let state = active_wt_state();
    let using_retail = state
        .active
        .as_ref()
        .is_some_and(|c| c.kind == WtClientKind::Retail);
    if !using_retail {
        RETAIL_WT_LIVE_RUNNING.store(false, Ordering::Relaxed);
        if let Ok(mut node) = banner.single_mut() {
            node.display = Display::None;
        }
        return;
    }

    let rep = detect_running_wt_processes();
    let active_conflict = rep.retail_running()
        || state
            .active
            .as_ref()
            .is_some_and(|c| rep.is_dir_in_use(&c.path));
    RETAIL_WT_LIVE_RUNNING.store(active_conflict, Ordering::Relaxed);

    if let Ok(mut node) = banner.single_mut() {
        node.display = if active_conflict {
            Display::Flex
        } else {
            Display::None
        };
    }
    if active_conflict {
        let sum = rep.summary();
        if sum != guard.last_summary {
            warn!("Official War Thunder detected running mid-game ({sum}); pausing new retail asset reads.");
            guard.last_summary = sum.clone();
        }
        if let Ok((mut text, mut tf)) = label.single_mut() {
            let cjk = font.as_ref().is_some_and(|f| f.supports_cjk);
            if let Some(ref f) = font {
                if tf.font != f.source {
                    tf.font = f.source.clone();
                }
            }
            **text = if cjk {
                format!(
                    "[!] 检测到正式版《战争雷霆》正在运行 ({sum}) — 已暂停读取正式版文件，请关闭战雷或按 Esc 切换资源路径"
                )
            } else {
                format!(
                    "[!] Official War Thunder is running ({sum}) - Retail disk reads paused; close WT or press Esc to switch"
                )
            };
        }
    }
}

// ============================================================================
// Native Win32 FFI (Zero External Crates, Zero Console Window Flash)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DialogChoice {
    Yes,
    No,
    Cancel,
}

#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn from_wide_nul(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

#[cfg(windows)]
fn native_msgbox_yes_no_cancel(title: &str, text: &str, warning: bool) -> DialogChoice {
    use std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(hwnd: *mut c_void, text: *const u16, caption: *const u16, flags: u32) -> i32;
    }
    const MB_YESNOCANCEL: u32 = 0x0000_0003;
    const MB_ICONWARNING: u32 = 0x0000_0030;
    const MB_ICONINFORMATION: u32 = 0x0000_0040;
    const MB_SETFOREGROUND: u32 = 0x0001_0000;
    const MB_TOPMOST: u32 = 0x0004_0000;
    const IDYES: i32 = 6;
    const IDNO: i32 = 7;

    let t = to_wide(title);
    let b = to_wide(text);
    let icon = if warning { MB_ICONWARNING } else { MB_ICONINFORMATION };
    let res = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            b.as_ptr(),
            t.as_ptr(),
            MB_YESNOCANCEL | icon | MB_SETFOREGROUND | MB_TOPMOST,
        )
    };
    match res {
        IDYES => DialogChoice::Yes,
        IDNO => DialogChoice::No,
        _ => DialogChoice::Cancel,
    }
}

#[cfg(not(windows))]
fn native_msgbox_yes_no_cancel(_title: &str, _text: &str, _warning: bool) -> DialogChoice {
    DialogChoice::No
}

#[cfg(windows)]
fn native_msgbox_yes_no(title: &str, text: &str) -> bool {
    use std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(hwnd: *mut c_void, text: *const u16, caption: *const u16, flags: u32) -> i32;
    }
    const MB_YESNO: u32 = 0x0000_0004;
    const MB_ICONINFORMATION: u32 = 0x0000_0040;
    const MB_SETFOREGROUND: u32 = 0x0001_0000;
    const MB_TOPMOST: u32 = 0x0004_0000;
    const IDYES: i32 = 6;

    let t = to_wide(title);
    let b = to_wide(text);
    let res = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            b.as_ptr(),
            t.as_ptr(),
            MB_YESNO | MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST,
        )
    };
    res == IDYES
}

#[cfg(not(windows))]
fn native_msgbox_yes_no(_title: &str, _text: &str) -> bool {
    false
}

#[cfg(windows)]
fn native_msgbox_ok(title: &str, text: &str, warning: bool) {
    use std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(hwnd: *mut c_void, text: *const u16, caption: *const u16, flags: u32) -> i32;
    }
    const MB_OK: u32 = 0x0000_0000;
    const MB_ICONWARNING: u32 = 0x0000_0030;
    const MB_ICONINFORMATION: u32 = 0x0000_0040;
    const MB_SETFOREGROUND: u32 = 0x0001_0000;
    const MB_TOPMOST: u32 = 0x0004_0000;

    let t = to_wide(title);
    let b = to_wide(text);
    let icon = if warning { MB_ICONWARNING } else { MB_ICONINFORMATION };
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            b.as_ptr(),
            t.as_ptr(),
            MB_OK | icon | MB_SETFOREGROUND | MB_TOPMOST,
        );
    }
}

#[cfg(not(windows))]
fn native_msgbox_ok(_title: &str, _text: &str, _warning: bool) {}

#[cfg(windows)]
fn native_pick_folder_dialog(title: &str) -> Option<PathBuf> {
    use std::ffi::c_void;

    #[repr(C)]
    struct BrowseInfoW {
        hwnd_owner: *mut c_void,
        pidl_root: *const c_void,
        psz_display_name: *mut u16,
        lpsz_title: *const u16,
        ul_flags: u32,
        lpfn: *const c_void,
        lparam: isize,
        i_image: i32,
    }

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> i32;
        fn CoTaskMemFree(pv: *mut c_void);
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHBrowseForFolderW(bi: *mut BrowseInfoW) -> *mut c_void;
        fn SHGetPathFromIDListW(pidl: *const c_void, psz_path: *mut u16) -> i32;
    }

    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const BIF_RETURNONLYFSDIRS: u32 = 0x0001;
    const BIF_EDITBOX: u32 = 0x0010;
    const BIF_NEWDIALOGSTYLE: u32 = 0x0040;

    unsafe {
        let _ = CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED);
    }
    let title_w = to_wide(title);
    let mut display_buf = [0u16; 260];
    let mut bi = BrowseInfoW {
        hwnd_owner: std::ptr::null_mut(),
        pidl_root: std::ptr::null(),
        psz_display_name: display_buf.as_mut_ptr(),
        lpsz_title: title_w.as_ptr(),
        ul_flags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX,
        lpfn: std::ptr::null(),
        lparam: 0,
        i_image: 0,
    };

    let pidl = unsafe { SHBrowseForFolderW(&mut bi) };
    if pidl.is_null() {
        return None;
    }
    let mut path_buf = [0u16; 1024];
    let ok = unsafe { SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr()) };
    unsafe { CoTaskMemFree(pidl) };
    if ok == 0 {
        return None;
    }
    let path_str = from_wide_nul(&path_buf);
    if path_str.is_empty() {
        None
    } else {
        Some(PathBuf::from(path_str))
    }
}

#[cfg(not(windows))]
fn native_pick_folder_dialog(_title: &str) -> Option<PathBuf> {
    None
}

#[cfg(windows)]
fn win_read_reg_sz(hkey_root: usize, subkey: &str, value_name: &str) -> Option<String> {
    use std::ffi::c_void;
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            hkey: usize,
            subkey: *const u16,
            options: u32,
            sam_desired: u32,
            phk_result: *mut usize,
        ) -> i32;
        fn RegQueryValueExW(
            hkey: usize,
            value_name: *const u16,
            reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegCloseKey(hkey: usize) -> i32;
    }
    const KEY_READ: u32 = 0x20019;
    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;

    let sub_w = to_wide(subkey);
    let val_w = to_wide(value_name);
    let mut hkey: usize = 0;
    let status = unsafe { RegOpenKeyExW(hkey_root, sub_w.as_ptr(), 0, KEY_READ, &mut hkey) };
    if status != 0 {
        return None;
    }

    let mut reg_type: u32 = 0;
    let mut byte_len: u32 = 0;
    let q1 = unsafe {
        RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            std::ptr::null_mut(),
            &mut byte_len,
        )
    };
    if q1 != 0 || byte_len < 2 || (reg_type != REG_SZ && reg_type != REG_EXPAND_SZ) {
        unsafe { RegCloseKey(hkey) };
        return None;
    }

    let mut buf = vec![0u16; (byte_len as usize / 2) + 2];
    let mut out_len = (buf.len() * 2) as u32;
    let q2 = unsafe {
        RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            buf.as_mut_ptr() as *mut u8,
            &mut out_len,
        )
    };
    unsafe { RegCloseKey(hkey) };
    if q2 != 0 {
        return None;
    }
    let _ = std::ptr::null::<c_void>();
    let s = from_wide_nul(&buf);
    if s.is_empty() { None } else { Some(s) }
}

#[cfg(windows)]
fn win_detect_steam_roots() -> Vec<PathBuf> {
    const HKEY_CURRENT_USER: usize = 0x8000_0001;
    const HKEY_LOCAL_MACHINE: usize = 0x8000_0002;
    let mut roots = Vec::new();
    for (root, sub, val) in [
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamExe"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ] {
        if let Some(s) = win_read_reg_sz(root, sub, val) {
            let p = PathBuf::from(s.replace('/', "\\"));
            let dir = if p.is_file() {
                p.parent().map(Path::to_path_buf)
            } else {
                Some(p)
            };
            if let Some(d) = dir {
                if d.is_dir() {
                    roots.push(d);
                }
            }
        }
    }
    roots
}

#[cfg(windows)]
fn win_detect_gaijin_wt_roots() -> Vec<PathBuf> {
    const HKEY_CURRENT_USER: usize = 0x8000_0001;
    const HKEY_LOCAL_MACHINE: usize = 0x8000_0002;
    let mut roots = Vec::new();
    for (root, sub, val) in [
        (HKEY_CURRENT_USER, r"Software\Gaijin\WarThunder", "InstallLocation"),
        (HKEY_CURRENT_USER, r"Software\Gaijin\WarThunder", "Path"),
        (
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{ed2601e0-839c-4918-b2b0-9a912a988b80}_is1",
            "InstallLocation",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Steam App 236390",
            "InstallLocation",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Steam App 236390",
            "InstallLocation",
        ),
    ] {
        if let Some(s) = win_read_reg_sz(root, sub, val) {
            let p = PathBuf::from(s.trim().trim_matches('"'));
            if p.is_dir() {
                roots.push(p);
            }
        }
    }
    roots
}

#[cfg(windows)]
fn win_scan_wt_processes() -> RunningWtReport {
    use std::ffi::c_void;

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> *mut c_void;
        fn Process32FirstW(h_snapshot: *mut c_void, lppe: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(h_snapshot: *mut c_void, lppe: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> *mut c_void;
        fn QueryFullProcessImageNameW(
            h_process: *mut c_void,
            dw_flags: u32,
            lp_exe_name: *mut u16,
            lpdw_size: *mut u32,
        ) -> i32;
        fn CloseHandle(h_object: *mut c_void) -> i32;
    }

    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const INVALID_HANDLE_VALUE: isize = -1;

    let mut report = RunningWtReport::default();
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap.is_null() || snap as isize == INVALID_HANDLE_VALUE {
        return report;
    }

    let mut entry = ProcessEntry32W {
        dw_size: std::mem::size_of::<ProcessEntry32W>() as u32,
        cnt_usage: 0,
        th32_process_id: 0,
        th32_default_heap_id: 0,
        th32_module_id: 0,
        cnt_threads: 0,
        th32_parent_process_id: 0,
        pc_pri_class_base: 0,
        dw_flags: 0,
        sz_exe_file: [0u16; 260],
    };

    let mut ok = unsafe { Process32FirstW(snap, &mut entry) };
    while ok != 0 {
        let exe_name = from_wide_nul(&entry.sz_exe_file);
        let low = exe_name.to_ascii_lowercase();
        let interesting = matches!(
            low.as_str(),
            "aces.exe"
                | "aces-min-cpu.exe"
                | "aces_be.exe"
                | "beac_wt_mlauncher.exe"
                | "eac_wt_mlauncher.exe"
                | "gaijin_downloader.exe"
                | "launcher.exe"
        );
        if interesting {
            let exe_path = unsafe {
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32_process_id);
                if h.is_null() {
                    None
                } else {
                    let mut buf = [0u16; 1024];
                    let mut len = buf.len() as u32;
                    let q = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
                    CloseHandle(h);
                    if q != 0 && len > 0 {
                        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
                    } else {
                        None
                    }
                }
            };
            if let Some(is_retail) = classify_process_entry(&exe_name, exe_path.as_deref()) {
                report.processes.push(RunningWtProcess {
                    pid: entry.th32_process_id,
                    exe_name,
                    exe_path,
                    is_retail,
                });
            }
        }
        ok = unsafe { Process32NextW(snap, &mut entry) };
    }
    unsafe { CloseHandle(snap) };
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_library_vdf_parser_extracts_all_drives() {
        let sample = r#"
"libraryfolders"
{
    "0"
    {
        "path"      "C:\\Program Files (x86)\\Steam"
        "label"     ""
    }
    "1"
    {
        "path"      "D:\\SteamLibrary"
    }
    "2"
    {
        "path"      "E:\\Games\\Steam"
    }
}
"#;
        let libs = parse_steam_library_vdf(sample);
        assert_eq!(libs.len(), 3);
        assert_eq!(libs[0], PathBuf::from(r"C:\Program Files (x86)\Steam"));
        assert_eq!(libs[1], PathBuf::from(r"D:\SteamLibrary"));
        assert_eq!(libs[2], PathBuf::from(r"E:\Games\Steam"));
    }

    #[test]
    fn process_classifier_distinguishes_retail_offline_and_unrelated() {
        assert_eq!(
            classify_process_entry(
                "aces_BE.exe",
                Some(Path::new(r"C:\Program Files (x86)\Steam\steamapps\common\War Thunder\aces_BE.exe"))
            ),
            Some(true)
        );
        assert_eq!(
            classify_process_entry("beac_wt_mlauncher.exe", None),
            Some(true)
        );
        assert_eq!(
            classify_process_entry(
                "aces.exe",
                Some(Path::new(r"C:\Program Files (x86)\Steam\steamapps\common\War Thunder\win64\aces.exe"))
            ),
            Some(true)
        );
        assert_eq!(
            classify_process_entry(
                "aces.exe",
                Some(Path::new(r"D:\WarThunderOffline\0.9.5+\client\win64\aces.exe"))
            ),
            Some(false)
        );
        assert_eq!(
            classify_process_entry(
                "launcher.exe",
                Some(Path::new(r"C:\Program Files (x86)\Steam\steamapps\common\War Thunder\launcher.exe"))
            ),
            Some(true)
        );
        // Unrelated game's launcher.exe must NOT trigger a false positive!
        assert_eq!(
            classify_process_entry(
                "launcher.exe",
                Some(Path::new(r"C:\Games\SomeOtherGame\launcher.exe"))
            ),
            None
        );
        assert_eq!(classify_process_entry("notepad.exe", None), None);
    }

    #[test]
    fn live_process_scanner_runs_cleanly_without_panicking() {
        let rep = detect_running_wt_processes();
        // Smoke-check summary formatting and dir query
        let _ = rep.summary();
        let _ = rep.is_dir_in_use(Path::new(r"C:\NonExistentDir"));
    }

    #[test]
    #[ignore]
    fn verify_local_steam_retail_discovery_and_subfolder_auto_resolve() {
        let found = discover_all_wt_installations();
        println!("DISCOVERED WT INSTALLATIONS ({}):", found.len());
        for c in &found {
            println!("  - [{:?} uhq={}] {}", c.kind, c.is_uhq, c.path.display());
        }
        let steam_root = Path::new(r"C:\Program Files (x86)\Steam\steamapps\common\War Thunder");
        let cand = validate_wt_dir(steam_root).expect("validate Steam retail War Thunder");
        assert_eq!(cand.kind, WtClientKind::Retail);
        assert!(cand.is_uhq);

        // Selecting win64/ or content/ subfolder must auto-resolve cleanly to the real root!
        let from_sub = validate_wt_dir(&steam_root.join("win64")).expect("auto-resolve win64 subfolder");
        assert_eq!(normalize_path_key(&from_sub.path), normalize_path_key(steam_root));
        assert_eq!(from_sub.kind, WtClientKind::Retail);

        // Verify Offline install is classified distinctly as Offline (not Retail) if present.
        let offline_root = Path::new(r"D:\WarThunderOffline\0.9.5+\client");
        if offline_root.is_dir() {
            let off_cand = validate_wt_dir(offline_root).expect("validate offline WT");
            assert_eq!(off_cand.kind, WtClientKind::Offline);
        }

        let running = detect_running_wt_processes();
        println!(
            "LIVE RETAIL WT RUNNING CHECK: retail_running={}, any_running={}, procs='{}'",
            running.retail_running(),
            running.any_running(),
            running.summary()
        );
    }
}
