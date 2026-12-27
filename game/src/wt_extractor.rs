//! Isolated War Thunder aviation asset extractor with real-time native Windows progress bar.
//!
//! Instead of keeping runtime file handles inside the user's Official Retail War Thunder folder
//! (which could conflict with BattlEye/EAC or Steam updates), this module traces and copies ONLY
//! the exact subset of War Thunder files required by Rogue Thunder into a user-selected standalone
//! directory (`wt_extracted`):
//! - Core VROMs & descriptors (`aces.vromfs.bin`, `ui/atlases.vromfs.bin`, `dynModelDesc.bin`, `riDesc.bin`)
//! - VFX & volumetric cloud sprite packs (`fx.dxp.bin`, `fx-hq.dxp.bin`)
//! - All 7 aviation & UI sound banks (260 authentic War Thunder sound clips, ~224 MB)
//! - All 602 aircraft 3D `.grp` packs (base + patch) + crisp HD 2K (`$hq`) & base `.dxp.bin` skins
//! - All 61 propeller air combat maps (`levels/*.bin`) + exact `LAND_CLASS` / `REND_INST` `.grp`
//!   packs and terrain/building `.dxp.bin` textures
//!
//! Safety guarantees:
//! - Pure read-only reads from the source War Thunder folder; refuses to write inside the source.
//! - Atomic copy via `<file>.part` + rename (cancelling mid-transfer never leaves corrupt files).
//! - Incremental / resumable: files already extracted with matching byte length are skipped cleanly.
//! - Pre-flight free disk space check via Win32 `GetDiskFreeSpaceExW`.
//! - Writes `.flight_roguelike_extracted.txt` manifest so gameplay recognizes the isolated library
//!   and NEVER touches Official Retail War Thunder again.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use wt_unpack::blk::{self, Block, Value};
use wt_unpack::landclass::GroundMaterial;
use wt_unpack::level::Level;
use wt_unpack::rendinst::{LAND_CLASS, REND_INST, ResourceIndex, model_descs_where};
use wt_unpack::texlib::texture_key;
use wt_unpack::vehicle;

use crate::wt_assets::all_wt_aircraft_sources;
use crate::wt_maps::WT_PROP_AIR_MAPS;

/// Marker manifest written into a completed standalone extraction folder.
pub const EXTRACTED_MANIFEST_FILE: &str = ".flight_roguelike_extracted.txt";
/// Default subfolder name created when extracting into a non-empty user directory.
pub const DEFAULT_EXTRACTED_SUBDIR: &str = "wt_extracted";

const SOUND_BANKS: &[&str] = &[
    "sound/aircraft_engines.assets.bank",
    "sound/aircraft_guns.assets.bank",
    "sound/aircraft_effects.assets.bank",
    "sound/aircraft_common.assets.bank",
    "sound/aircraft_ambient.assets.bank",
    "sound/aircraft_gui.assets.bank",
    "sound/_dialogs_zh.assets.bank",
];

/// Failure modes of extraction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtractError {
    Cancelled,
    InvalidTarget(String),
    InsufficientDiskSpace { needed: u64, available: u64 },
    Io(String),
}

impl std::fmt::Display for ExtractError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(f, "用户取消了资源提取"),
            Self::InvalidTarget(msg) => write!(f, "{msg}"),
            Self::InsufficientDiskSpace { needed, available } => write!(
                f,
                "目标磁盘剩余空间不足！\n\n本次提取需要约 {}（含安全余量），但目标磁盘当前仅剩 {}。\n请选择空间更充足的磁盘目录。",
                format_bytes(*needed),
                format_bytes(*available),
            ),
            Self::Io(msg) => write!(f, "资源提取过程中发生读写错误：\n{msg}"),
        }
    }
}

/// Planned single file entry to extract.
#[derive(Clone, Debug)]
pub struct PlannedFile {
    pub rel_path: PathBuf,
    pub size: u64,
}

/// Complete traced extraction plan.
#[derive(Clone, Debug)]
pub struct ExtractionPlan {
    pub files: Vec<PlannedFile>,
    pub total_bytes: u64,
    pub aircraft_count: usize,
    pub map_count: usize,
    pub missing_aircraft_textures: usize,
    pub missing_map_textures: usize,
}

/// Summary returned after a successful extraction.
#[derive(Clone, Debug)]
pub struct ExtractSummary {
    pub dest_dir: PathBuf,
    pub total_files: usize,
    pub copied_files: usize,
    pub skipped_files: usize,
    pub total_bytes: u64,
    pub copied_bytes: u64,
    pub elapsed_secs: f32,
    pub aircraft_count: usize,
    pub map_count: usize,
}

/// Live extraction progress snapshot shared with the UI progress bar window.
#[derive(Clone, Debug)]
pub struct ExtractProgress {
    /// Progress bar value in `0..=10000` (representing `0.00% .. 100.00%`).
    pub permille: u32,
    pub stage_line: String,
    pub current_file: String,
    pub done: bool,
}

impl Default for ExtractProgress {
    fn default() -> Self {
        Self {
            permille: 0,
            stage_line: "正在初始化提取任务...".to_string(),
            current_file: "准备扫描《战争雷霆》客户端文件...".to_string(),
            done: false,
        }
    }
}

/// True if `dir` is a valid standalone directory previously extracted by Rogue Thunder.
pub fn is_extracted_wt_dir(dir: &Path) -> bool {
    dir.join(EXTRACTED_MANIFEST_FILE).is_file()
        && crate::wt_resource_selector::is_valid_wt_root(dir)
}

/// Normalizes a path for overlap comparison on Windows.
fn norm_key(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\");
    let t = s.trim_end_matches('\\').to_ascii_lowercase();
    t.strip_prefix(r"\\?\").unwrap_or(&t).to_string()
}

/// Resolves the final extraction target directory from a user-selected directory and guards
/// against writing inside the source War Thunder installation (or vice versa).
///
/// - If the user picks an empty directory, a non-existent directory, a directory already named
///   `wt_extracted`, or an already-extracted directory, uses it directly.
/// - Otherwise (e.g. `D:\Games` or `D:\`), safely appends `wt_extracted` so we never mix
///   War Thunder files into an existing user folder.
pub fn resolve_extraction_target(source_dir: &Path, picked_dest: &Path) -> Result<PathBuf, ExtractError> {
    let src_key = norm_key(source_dir);
    let raw_key = norm_key(picked_dest);
    if raw_key.is_empty() {
        return Err(ExtractError::InvalidTarget("提取目标目录不能为空。".to_string()));
    }
    if raw_key == src_key || raw_key.starts_with(&format!("{src_key}\\")) {
        return Err(ExtractError::InvalidTarget(
            "不能将资源提取到《战争雷霆》源目录内部！\n\n请选择一个独立的文件夹（例如 D:\\FlightRoguelikeAssets）。"
                .to_string(),
        ));
    }
    if src_key.starts_with(&format!("{raw_key}\\")) {
        return Err(ExtractError::InvalidTarget(
            "所选目标目录是《战争雷霆》源目录的上级目录，请另选一个独立的子文件夹。".to_string(),
        ));
    }

    let final_dir = if !picked_dest.exists()
        || is_extracted_wt_dir(picked_dest)
        || picked_dest
            .file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(DEFAULT_EXTRACTED_SUBDIR))
        || fs::read_dir(picked_dest)
            .map(|mut rd| rd.next().is_none())
            .unwrap_or(false)
    {
        picked_dest.to_path_buf()
    } else {
        picked_dest.join(DEFAULT_EXTRACTED_SUBDIR)
    };

    let fin_key = norm_key(&final_dir);
    if fin_key == src_key || fin_key.starts_with(&format!("{src_key}\\")) {
        return Err(ExtractError::InvalidTarget(
            "提取目标目录不能与《战争雷霆》源目录重叠。".to_string(),
        ));
    }
    Ok(final_dir)
}

/// Human-readable byte size formatting (`MB` / `GB`).
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Human-readable remaining time string in Chinese.
pub fn format_eta_secs(secs: f64) -> String {
    if !secs.is_finite() || secs < 1.0 {
        return "即将完成".to_string();
    }
    let total = secs.round() as u64;
    let m = total / 60;
    let s = total % 60;
    if m > 0 {
        format!("剩余约 {m} 分 {s:02} 秒")
    } else {
        format!("剩余约 {s} 秒")
    }
}

/// Queries available free disk bytes on the volume containing `dir`.
#[cfg(windows)]
pub fn free_disk_space_bytes(dir: &Path) -> Option<u64> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            directory_name: *const u16,
            free_bytes_available_to_caller: *mut u64,
            total_number_of_bytes: *mut u64,
            total_number_of_free_bytes: *mut u64,
        ) -> i32;
    }

    let mut probe = Some(dir);
    let existing = loop {
        match probe {
            Some(p) if p.exists() => break p.to_path_buf(),
            Some(p) => probe = p.parent(),
            None => return None,
        }
    };
    let wide: Vec<u16> = existing
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut avail: u64 = 0;
    let mut total: u64 = 0;
    let mut total_free: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut total_free)
    };
    if ok != 0 { Some(avail) } else { None }
}

#[cfg(not(windows))]
pub fn free_disk_space_bytes(_dir: &Path) -> Option<u64> {
    None
}

// ============================================================================
// Dependency Tracing (602 Aircraft + 61 Maps + 260 Sounds + VFX + Portraits)
// ============================================================================

fn collect_dxp_files(dir: &Path, skip_dirs: &[&str], recursive: bool, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if !recursive {
                continue;
            }
            if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                if skip_dirs.iter().any(|&s| s.eq_ignore_ascii_case(name)) {
                    continue;
                }
            }
            collect_dxp_files(&p, skip_dirs, true, out);
        } else if p.to_string_lossy().ends_with(".dxp.bin") {
            out.push(p);
        }
    }
}

fn index_dxp_packs(
    wt: &Path,
    mut packs: Vec<PathBuf>,
    cancel: &AtomicBool,
    on_pack: &mut dyn FnMut(usize, usize),
) -> Result<HashMap<String, PathBuf>, ExtractError> {
    // Base packs first, `-hq` overrides base, `patch/` overrides everything.
    packs.sort_by_key(|p| {
        let rel = p.strip_prefix(wt).unwrap_or(p);
        let is_patch = rel.components().any(|c| c.as_os_str() == "patch");
        let is_hq = p
            .file_name()
            .is_some_and(|n| n.to_string_lossy().contains("-hq.dxp.bin"));
        (is_patch, is_hq, p.clone())
    });

    let total = packs.len();
    let mut index = HashMap::new();
    for (idx, path) in packs.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExtractError::Cancelled);
        }
        if idx % 32 == 0 || idx + 1 == total {
            on_pack(idx + 1, total);
        }
        let Ok(mut f) = File::open(&path) else {
            continue;
        };
        let mut head = [0u8; 16];
        if f.read_exact(&mut head).is_err() || &head[..4] != b"DxP2" {
            continue;
        }
        let dump_size = u32::from_le_bytes(head[12..16].try_into().unwrap()) as usize;
        let file_len = f.metadata().map(|m| m.len()).unwrap_or(0);
        if dump_size as u64 > file_len.saturating_sub(16) {
            continue;
        }
        let mut dump = vec![0u8; dump_size];
        if f.read_exact(&mut dump).is_err() {
            continue;
        }
        let Ok(ofs) = wt_unpack::bytes::Reader::new(&dump)
            .u32()
            .map(|v| v as usize)
        else {
            continue;
        };
        let Ok(count) = wt_unpack::bytes::Reader::at(&dump, 4).and_then(|mut x| x.u32()) else {
            continue;
        };
        let Ok(headers) = wt_unpack::bytes::Reader::at(&dump, 16).and_then(|mut x| x.u32()) else {
            continue;
        };
        let count = count as usize;
        let headers = headers as usize;
        for i in 0..count {
            let Ok(mut h) = wt_unpack::bytes::Reader::at(&dump, headers + i * 32 + 4) else {
                break;
            };
            let (a, b, c) = (
                h.u32().unwrap_or(0),
                h.u32().unwrap_or(0),
                h.u32().unwrap_or(0),
            );
            if a == 0 && b == 0 && c == 0 {
                continue;
            }
            let Ok(name_ofs) = wt_unpack::bytes::Reader::at(&dump, ofs + i * 8)
                .and_then(|mut x| x.u64())
            else {
                continue;
            };
            let Ok(name) = wt_unpack::bytes::Reader::at(&dump, name_ofs as usize)
                .and_then(|mut x| x.cstr())
            else {
                continue;
            };
            let key = name.split('*').next().unwrap_or(&name).to_string();
            index.insert(key, path.clone());
        }
    }
    Ok(index)
}

fn load_dyn_model_descs(wt: &Path) -> Result<HashMap<String, Block>, ExtractError> {
    let mut descs = HashMap::new();
    for rel in [
        "patch/content/base/res/dynModelDesc.bin",
        "content/base/res/dynModelDesc.bin",
    ] {
        let Ok(raw) = fs::read(wt.join(rel)) else { continue };
        let root = blk::parse(&raw, None)
            .map_err(|e| ExtractError::Io(format!("解析 {rel} 失败: {e:#}")))?;
        for b in root.blocks {
            descs.entry(b.name.clone()).or_insert(b);
        }
    }
    Ok(descs)
}

fn tex_names_from_desc(desc: &Block) -> Vec<String> {
    desc.blocks
        .iter()
        .find(|b| b.name == "tex")
        .map(|b| {
            b.params
                .iter()
                .filter_map(|(_, v)| match v {
                    Value::Str(s) => Some(texture_key(s).to_string()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn add_rel_file(wt: &Path, rel: &str, files: &mut BTreeMap<PathBuf, u64>) {
    let abs = wt.join(rel);
    if let Ok(meta) = fs::metadata(&abs) {
        if meta.is_file() {
            files.insert(PathBuf::from(rel), meta.len());
        }
    }
}

fn add_abs_file(wt: &Path, abs: &Path, files: &mut BTreeMap<PathBuf, u64>) {
    if let Ok(meta) = fs::metadata(abs) {
        if meta.is_file() {
            if let Ok(rel) = abs.strip_prefix(wt) {
                files.insert(rel.to_path_buf(), meta.len());
            }
        }
    }
}

fn report_progress(
    sink: &Arc<Mutex<ExtractProgress>>,
    permille: u32,
    stage: impl Into<String>,
    file: impl Into<String>,
) {
    if let Ok(mut p) = sink.lock() {
        p.permille = permille.min(10000);
        p.stage_line = stage.into();
        p.current_file = file.into();
    }
}

/// Traces all exact War Thunder files required by Rogue Thunder (602 aircraft + HD 2K skins +
/// 61 propeller air combat maps + 260 authentic sounds + VFX + clouds + portraits).
pub fn plan_extraction(
    wt_dir: &Path,
    progress: &Arc<Mutex<ExtractProgress>>,
    cancel: &AtomicBool,
) -> Result<ExtractionPlan, ExtractError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(ExtractError::Cancelled);
    }

    // Phase 1a (0% -> 3.5%): Index base SD/HQ texture packs (excluding tanks & ships!)
    let mut base_packs = Vec::new();
    for sub in ["content/base/res", "patch/content/base/res", "content/hc_pacific"] {
        let dir = wt_dir.join(sub);
        if dir.is_dir() {
            collect_dxp_files(&dir, &["tanks", "ships"], true, &mut base_packs);
        }
    }
    let base_tex = index_dxp_packs(wt_dir, base_packs, cancel, &mut |done, tot| {
        let pct = if tot > 0 { (done * 350) / tot } else { 350 } as u32;
        report_progress(
            progress,
            pct,
            format!("步骤 1/2：正在扫描基础纹理包 ({done} / {tot})..."),
            "读取 content/base/res/*.dxp.bin 索引头",
        );
    })?;

    // Phase 1b (3.5% -> 6.5%): Index HD 2K aircraft skin packs (`hq_tex_aircrafts`) if installed!
    let mut hq_ac_packs = Vec::new();
    for sub in [
        "content.hq/hq_tex/res/hq_tex_aircrafts",
        "patch/content.hq/hq_tex/res/hq_tex_aircrafts",
    ] {
        let dir = wt_dir.join(sub);
        if dir.is_dir() {
            collect_dxp_files(&dir, &[], true, &mut hq_ac_packs);
        }
    }
    for rel in [
        "content.hq/hq_tex/res/hq_tex_aircrafts.dxp.bin",
        "patch/content.hq/hq_tex/res/hq_tex_aircrafts.dxp.bin",
    ] {
        let p = wt_dir.join(rel);
        if p.is_file() {
            hq_ac_packs.push(p);
        }
    }
    let hq_ac_tex = index_dxp_packs(wt_dir, hq_ac_packs, cancel, &mut |done, tot| {
        let pct = 350 + if tot > 0 { (done * 300) / tot } else { 300 } as u32;
        report_progress(
            progress,
            pct,
            format!("步骤 1/2：正在扫描高清战机涂装包 ({done} / {tot})..."),
            "读取 content.hq/hq_tex/res/hq_tex_aircrafts 索引头",
        );
    })?;

    if cancel.load(Ordering::Relaxed) {
        return Err(ExtractError::Cancelled);
    }

    let mut files: BTreeMap<PathBuf, u64> = BTreeMap::new();

    // Core VROMs, descriptors, VFX, shared aircraft packs, and 7 sound banks
    for rel in [
        "aces.vromfs.bin",
        "ui/atlases.vromfs.bin",
        "content/base/res/dynModelDesc.bin",
        "patch/content/base/res/dynModelDesc.bin",
        "content/base/res/riDesc.bin",
        "patch/content/base/res/riDesc.bin",
        "content/base/res/fx.dxp.bin",
        "content/base/res/fx-hq.dxp.bin",
        "patch/content/base/res/fx.dxp.bin",
        "patch/content/base/res/fx-hq.dxp.bin",
        "content/base/res/aces.dxp.bin",
        "content/base/res/aircrafts.dxp.bin",
        "content/base/res/aircrafts.grp",
        "content/base/res/aircrafts/aircrafts.dxp.bin",
        "content/base/res/aircrafts/aircrafts-hq.dxp.bin",
        "content/base/res/aircrafts/weaponry.dxp.bin",
        "content/base/res/aircrafts/weaponry-hq.dxp.bin",
        "content.hq/hq_tex/res/hq_tex_aircrafts.dxp.bin",
        "patch/content.hq/hq_tex/res/hq_tex_aircrafts.dxp.bin",
    ] {
        add_rel_file(wt_dir, rel, &mut files);
    }
    for s in SOUND_BANKS {
        add_rel_file(wt_dir, s, &mut files);
    }

    // Phase 1c (6.5% -> 8.5%): Trace all 602 aircraft models + HD 2K (`$hq`) + base textures
    report_progress(
        progress,
        680,
        "步骤 1/2：正在解析 602 架战机模型与高清涂装依赖...",
        "读取 dynModelDesc.bin",
    );
    let dyn_descs = load_dyn_model_descs(wt_dir)?;
    let all_planes: Vec<(&'static str, &'static str, &'static str)> =
        all_wt_aircraft_sources().collect();
    let mut unresolved_ac_tex: HashSet<String> = HashSet::new();

    for (idx, &(_id, pack_rel, model_name)) in all_planes.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExtractError::Cancelled);
        }
        if idx % 100 == 0 {
            report_progress(
                progress,
                700 + ((idx * 150) / all_planes.len().max(1)) as u32,
                format!("步骤 1/2：正在解析 602 架战机依赖 ({}/{})...", idx + 1, all_planes.len()),
                format!("战机模型：{model_name} ({pack_rel})"),
            );
        }
        for root in ["content/base/res", "patch/content/base/res"] {
            add_rel_file(wt_dir, &format!("{root}/{pack_rel}"), &mut files);
        }
        if let Some(desc) = dyn_descs.get(model_name) {
            for tex in tex_names_from_desc(desc) {
                let hq_key = format!("{tex}$hq");
                let mut found_any = false;
                // Prefer crisp 2K `$hq` texture pack for aircraft!
                if let Some(p) = hq_ac_tex.get(&hq_key).or_else(|| base_tex.get(&hq_key)) {
                    add_abs_file(wt_dir, p, &mut files);
                    found_any = true;
                }
                // Always include base fallback if `$hq` wasn't found.
                if !found_any {
                    if let Some(p) = base_tex.get(&tex).or_else(|| hq_ac_tex.get(&tex)) {
                        add_abs_file(wt_dir, p, &mut files);
                        found_any = true;
                    }
                }
                if !found_any {
                    unresolved_ac_tex.insert(tex);
                }
            }
        }
    }

    // Phase 1d (8.5% -> 13.5%): Trace all 61 propeller air combat maps
    report_progress(
        progress,
        860,
        "步骤 1/2：正在索引 61 张空战地图地形与建筑资源...",
        "构建 LAND_CLASS / REND_INST 资源索引",
    );
    let res_index = ResourceIndex::build(wt_dir, &[REND_INST, LAND_CLASS])
        .map_err(|e| ExtractError::Io(format!("索引地图资源失败: {e:#}")))?;

    let mut wanted_ri: HashSet<String> = HashSet::new();
    let mut wanted_map_tex: HashSet<String> = HashSet::new();
    let mut map_count = 0usize;

    for (mi, info) in WT_PROP_AIR_MAPS.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExtractError::Cancelled);
        }
        let rel = format!("levels/{}.bin", info.stem);
        let abs = wt_dir.join(&rel);
        if !abs.is_file() {
            continue;
        }
        map_count += 1;
        report_progress(
            progress,
            880 + ((mi * 420) / WT_PROP_AIR_MAPS.len().max(1)) as u32,
            format!(
                "步骤 1/2：正在解析 61 张空战地图依赖 ({}/{})...",
                mi + 1,
                WT_PROP_AIR_MAPS.len()
            ),
            format!("地图：{} ({rel})", info.name_zh),
        );
        add_rel_file(wt_dir, &rel, &mut files);

        let Ok(mmap) = vehicle::map(&abs) else { continue };
        let Ok(level) = Level::parse(&mmap) else { continue };

        if let Ok(Some(lm)) = level.landmesh() {
            if let Ok(dm) = lm.detail_map() {
                for lc in &dm.land_classes {
                    if let Some(p) = res_index.find(LAND_CLASS, &lc.name) {
                        add_abs_file(wt_dir, p, &mut files);
                    }
                }
            }
        }
        if let Ok(Some(gm)) = GroundMaterial::load(&level, &res_index) {
            for lc in gm.classes.iter().flatten() {
                if let Some(cm) = &lc.colormap {
                    wanted_map_tex.insert(texture_key(cm).to_string());
                }
            }
        }
        if let Ok(layers) = level.rendinst_layers() {
            for layer in &layers {
                for (pool, n) in layer.pools.iter().zip(layer.counts()) {
                    if n > 0 {
                        wanted_ri.insert(pool.name.clone());
                        if let Some(p) = res_index.find(REND_INST, &pool.name) {
                            add_abs_file(wt_dir, p, &mut files);
                        }
                    }
                }
            }
        }
    }

    report_progress(
        progress,
        1320,
        "步骤 1/2：正在匹配地图建筑与植被纹理...",
        "读取 riDesc.bin",
    );
    let ri_descs = model_descs_where(wt_dir, |n| wanted_ri.contains(n))
        .map_err(|e| ExtractError::Io(format!("解析 riDesc.bin 失败: {e:#}")))?;
    for desc in ri_descs.values() {
        for tex in tex_names_from_desc(desc) {
            wanted_map_tex.insert(tex);
        }
    }

    let mut unresolved_map_tex: HashSet<String> = HashSet::new();
    for tex in &wanted_map_tex {
        if let Some(p) = base_tex
            .get(tex)
            .or_else(|| base_tex.get(&format!("{tex}$hq")))
        {
            add_abs_file(wt_dir, p, &mut files);
        } else {
            unresolved_map_tex.insert(tex.clone());
        }
    }

    // Phase 1e (13.5% -> 15%): Optional lazy fallback scan of top-level `hq_tex` ONLY if any texture missed!
    let mut missing_ac = unresolved_ac_tex.len();
    let mut missing_map = unresolved_map_tex.len();
    if missing_ac > 0 || missing_map > 0 {
        let mut fallback_packs = Vec::new();
        for sub in ["content.hq/hq_tex/res", "patch/content.hq/hq_tex/res"] {
            let dir = wt_dir.join(sub);
            if dir.is_dir() {
                collect_dxp_files(&dir, &[], false, &mut fallback_packs);
            }
        }
        if !fallback_packs.is_empty() {
            let fb_tex = index_dxp_packs(wt_dir, fallback_packs, cancel, &mut |done, tot| {
                let pct = 1350 + if tot > 0 { (done * 150) / tot } else { 150 } as u32;
                report_progress(
                    progress,
                    pct,
                    format!("步骤 1/2：补充检索共享纹理 ({done} / {tot})..."),
                    "检查剩余共享材质包",
                );
            })?;
            missing_ac = 0;
            for tex in &unresolved_ac_tex {
                if let Some(p) = fb_tex
                    .get(&format!("{tex}$hq"))
                    .or_else(|| fb_tex.get(tex))
                {
                    add_abs_file(wt_dir, p, &mut files);
                } else {
                    missing_ac += 1;
                }
            }
            missing_map = 0;
            for tex in &unresolved_map_tex {
                if let Some(p) = fb_tex
                    .get(tex)
                    .or_else(|| fb_tex.get(&format!("{tex}$hq")))
                {
                    add_abs_file(wt_dir, p, &mut files);
                } else {
                    missing_map += 1;
                }
            }
        }
    }

    let planned: Vec<PlannedFile> = files
        .into_iter()
        .map(|(rel_path, size)| PlannedFile { rel_path, size })
        .collect();
    let total_bytes: u64 = planned.iter().map(|f| f.size).sum();

    Ok(ExtractionPlan {
        files: planned,
        total_bytes,
        aircraft_count: all_planes.len(),
        map_count,
        missing_aircraft_textures: missing_ac,
        missing_map_textures: missing_map,
    })
}

/// Executes a traced extraction plan with atomic `.part` chunked copying, incremental skip,
/// pre-flight disk space validation, live speed/ETA reporting, and cancellation safety.
pub fn execute_extraction(
    source_dir: &Path,
    dest_dir: &Path,
    plan: &ExtractionPlan,
    progress: &Arc<Mutex<ExtractProgress>>,
    cancel: &AtomicBool,
) -> Result<ExtractSummary, ExtractError> {
    fs::create_dir_all(dest_dir).map_err(|e| {
        ExtractError::Io(format!("无法创建目标目录 {}：{e}", dest_dir.display()))
    })?;

    // Compute exact bytes remaining to copy (supporting instant resume of already-extracted files)
    let mut bytes_needed_on_disk: u64 = 0;
    for entry in &plan.files {
        let dst = dest_dir.join(&entry.rel_path);
        let up_to_date = fs::metadata(&dst).is_ok_and(|m| m.is_file() && m.len() == entry.size);
        if !up_to_date {
            bytes_needed_on_disk = bytes_needed_on_disk.saturating_add(entry.size);
        }
    }

    // Free disk space check (+256 MB safety headroom)
    const SAFETY_MARGIN: u64 = 256 * 1024 * 1024;
    if let Some(avail) = free_disk_space_bytes(dest_dir) {
        let needed = bytes_needed_on_disk.saturating_add(SAFETY_MARGIN);
        if avail < needed {
            return Err(ExtractError::InsufficientDiskSpace {
                needed,
                available: avail,
            });
        }
    }

    let start = Instant::now();
    let total_files = plan.files.len();
    let total_bytes = plan.total_bytes.max(1);
    let mut bytes_done: u64 = 0;
    let mut copied_bytes: u64 = 0;
    let mut copied_files: usize = 0;
    let mut skipped_files: usize = 0;

    // 2 MB streaming buffer -> silky smooth progress updates + peak SSD throughput
    let mut buf = vec![0u8; 2 * 1024 * 1024];

    for (idx, entry) in plan.files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExtractError::Cancelled);
        }

        let src = source_dir.join(&entry.rel_path);
        let dst = dest_dir.join(&entry.rel_path);
        let rel_display = entry.rel_path.to_string_lossy().replace('\\', "/");

        if fs::metadata(&dst).is_ok_and(|m| m.is_file() && m.len() == entry.size) {
            skipped_files += 1;
            bytes_done = bytes_done.saturating_add(entry.size);
            let frac = (bytes_done as f64 / total_bytes as f64).clamp(0.0, 1.0);
            let permille = 1500 + (frac * 8500.0) as u32;
            report_progress(
                progress,
                permille,
                format!(
                    "步骤 2/2：校验已提取文件 ({} / {}) — {} / {} ({:.1}%)",
                    idx + 1,
                    total_files,
                    format_bytes(bytes_done),
                    format_bytes(plan.total_bytes),
                    frac * 100.0,
                ),
                format!("已存在（跳过）：{rel_display}"),
            );
            continue;
        }

        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                ExtractError::Io(format!("创建子目录 {} 失败：{e}", parent.display()))
            })?;
        }

        let mut part_name = dst.file_name().unwrap_or_default().to_os_string();
        part_name.push(".part");
        let part_path = dst.with_file_name(part_name);

        let mut reader = File::open(&src).map_err(|e| {
            ExtractError::Io(format!("打开源文件 {} 失败：{e}", src.display()))
        })?;
        let mut writer = File::create(&part_path).map_err(|e| {
            ExtractError::Io(format!("创建临时文件 {} 失败：{e}", part_path.display()))
        })?;

        loop {
            if cancel.load(Ordering::Relaxed) {
                drop(writer);
                let _ = fs::remove_file(&part_path);
                return Err(ExtractError::Cancelled);
            }
            let n = reader.read(&mut buf).map_err(|e| {
                let _ = fs::remove_file(&part_path);
                ExtractError::Io(format!("读取 {} 失败：{e}", src.display()))
            })?;
            if n == 0 {
                break;
            }
            if let Err(e) = writer.write_all(&buf[..n]) {
                drop(writer);
                let _ = fs::remove_file(&part_path);
                return Err(ExtractError::Io(format!(
                    "写入 {} 失败：{e}",
                    part_path.display()
                )));
            }
            bytes_done = bytes_done.saturating_add(n as u64);
            copied_bytes = copied_bytes.saturating_add(n as u64);

            let elapsed = start.elapsed().as_secs_f64().max(0.05);
            let speed_bps = copied_bytes as f64 / elapsed;
            let speed_mbs = speed_bps / (1024.0 * 1024.0);
            let remain_bytes = plan.total_bytes.saturating_sub(bytes_done) as f64;
            let eta_str = if speed_bps > 1024.0 {
                format_eta_secs(remain_bytes / speed_bps)
            } else {
                "正在计算速度...".to_string()
            };
            let frac = (bytes_done as f64 / total_bytes as f64).clamp(0.0, 1.0);
            let permille = 1500 + (frac * 8500.0) as u32;
            report_progress(
                progress,
                permille,
                format!(
                    "步骤 2/2：正在提取 ({} / {} 文件) — {} / {} ({:.1}%) · {:.0} MB/s · {}",
                    idx + 1,
                    total_files,
                    format_bytes(bytes_done),
                    format_bytes(plan.total_bytes),
                    frac * 100.0,
                    speed_mbs,
                    eta_str,
                ),
                format!("当前文件：{rel_display}"),
            );
        }

        writer.flush().map_err(|e| {
            let _ = fs::remove_file(&part_path);
            ExtractError::Io(format!("刷新文件缓冲 {} 失败：{e}", part_path.display()))
        })?;
        drop(writer);

        if dst.exists() {
            let _ = fs::remove_file(&dst);
        }
        fs::rename(&part_path, &dst).map_err(|e| {
            let _ = fs::remove_file(&part_path);
            ExtractError::Io(format!("完成文件落盘 {} 失败：{e}", dst.display()))
        })?;
        copied_files += 1;
    }

    // Write manifest marker so the game recognizes this folder as an isolated extracted library!
    let manifest = format!(
        "# Rogue Thunder standalone extracted War Thunder asset library\n\
         schema = 1\n\
         quality = hd\n\
         source_dir = {}\n\
         files = {}\n\
         bytes = {}\n\
         aircraft_count = {}\n\
         map_count = {}\n\
         missing_aircraft_textures = {}\n\
         missing_map_textures = {}\n",
        source_dir.display(),
        total_files,
        plan.total_bytes,
        plan.aircraft_count,
        plan.map_count,
        plan.missing_aircraft_textures,
        plan.missing_map_textures,
    );
    fs::write(dest_dir.join(EXTRACTED_MANIFEST_FILE), manifest).map_err(|e| {
        ExtractError::Io(format!("写入提取清单文件失败：{e}"))
    })?;

    report_progress(
        progress,
        10000,
        format!(
            "提取完成！共 {} 个文件（{}），耗时 {:.1} 秒",
            total_files,
            format_bytes(plan.total_bytes),
            start.elapsed().as_secs_f32()
        ),
        "正在启动游戏...",
    );

    Ok(ExtractSummary {
        dest_dir: dest_dir.to_path_buf(),
        total_files,
        copied_files,
        skipped_files,
        total_bytes: plan.total_bytes,
        copied_bytes,
        elapsed_secs: start.elapsed().as_secs_f32(),
        aircraft_count: plan.aircraft_count,
        map_count: plan.map_count,
    })
}

/// Runs headless extraction (used by `--headless-extract` CLI and integration tests).
pub fn extract_headless(
    source_dir: &Path,
    raw_dest: &Path,
) -> Result<ExtractSummary, ExtractError> {
    let dest = resolve_extraction_target(source_dir, raw_dest)?;
    let progress = Arc::new(Mutex::new(ExtractProgress::default()));
    let cancel = Arc::new(AtomicBool::new(false));
    let plan = plan_extraction(source_dir, &progress, &cancel)?;
    execute_extraction(source_dir, &dest, &plan, &progress, &cancel)
}

// ============================================================================
// Native Win32 Real-Time Extraction Progress Bar Window
// ============================================================================

/// Runs the full dependency trace + atomic file extraction on a worker thread while displaying
/// a real-time native Windows progress bar dialog (`msctls_progress32` + `Microsoft YaHei UI`)
/// with live percentage, MB/s speed, ETA, current file path, and a working Cancel button.
#[cfg(windows)]
pub fn extract_with_progress_window(
    source_dir: &Path,
    raw_dest: &Path,
) -> Result<ExtractSummary, ExtractError> {
    let dest_dir = resolve_extraction_target(source_dir, raw_dest)?;
    let progress = Arc::new(Mutex::new(ExtractProgress::default()));
    let cancel = Arc::new(AtomicBool::new(false));
    let result_slot: Arc<Mutex<Option<Result<ExtractSummary, ExtractError>>>> =
        Arc::new(Mutex::new(None));

    let src_bg = source_dir.to_path_buf();
    let dst_bg = dest_dir.clone();
    let prog_bg = Arc::clone(&progress);
    let cancel_bg = Arc::clone(&cancel);
    let res_bg = Arc::clone(&result_slot);

    let worker = std::thread::Builder::new()
        .name("wt-asset-extractor".to_string())
        .spawn(move || {
            let outcome = plan_extraction(&src_bg, &prog_bg, &cancel_bg)
                .and_then(|plan| execute_extraction(&src_bg, &dst_bg, &plan, &prog_bg, &cancel_bg));
            if let Ok(mut r) = res_bg.lock() {
                *r = Some(outcome);
            }
            if let Ok(mut p) = prog_bg.lock() {
                p.done = true;
            }
        })
        .map_err(|e| ExtractError::Io(format!("启动提取后台线程失败：{e}")))?;

    win_ui::run_progress_dialog(&source_dir, &dest_dir, &progress, &cancel);

    let _ = worker.join();
    let final_res = result_slot
        .lock()
        .ok()
        .and_then(|mut g| g.take())
        .unwrap_or(Err(ExtractError::Cancelled));
    final_res
}

#[cfg(not(windows))]
pub fn extract_with_progress_window(
    source_dir: &Path,
    raw_dest: &Path,
) -> Result<ExtractSummary, ExtractError> {
    extract_headless(source_dir, raw_dest)
}

#[cfg(windows)]
mod win_ui {
    use std::ffi::c_void;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    use super::ExtractProgress;

    type Hwnd = *mut c_void;
    type Hinstance = *mut c_void;
    type Hfont = *mut c_void;
    type Hbrush = *mut c_void;
    type Hcursor = *mut c_void;
    type Hmenu = *mut c_void;

    #[repr(C)]
    struct InitCommonControlsExStruct {
        dw_size: u32,
        dw_icc: u32,
    }

    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: Hinstance,
        h_icon: *mut c_void,
        h_cursor: Hcursor,
        hbr_background: Hbrush,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: *mut c_void,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: Point,
        l_private: u32,
    }

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "comctl32")]
    unsafe extern "system" {
        fn InitCommonControlsEx(picce: *const InitCommonControlsExStruct) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> Hinstance;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateFontW(
            c_height: i32,
            c_width: i32,
            c_escapement: i32,
            c_orientation: i32,
            c_weight: i32,
            b_italic: u32,
            b_underline: u32,
            b_strike_out: u32,
            i_char_set: u32,
            i_out_precision: u32,
            i_clip_precision: u32,
            i_quality: u32,
            i_pitch_and_family: u32,
            psz_face_name: *const u16,
        ) -> Hfont;
        fn DeleteObject(ho: *mut c_void) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassExW(lpwcx: *const WndClassExW) -> u16;
        fn UnregisterClassW(lp_class_name: *const u16, h_instance: Hinstance) -> i32;
        fn LoadCursorW(h_instance: Hinstance, lp_cursor_name: *const u16) -> Hcursor;
        fn GetSystemMetrics(n_index: i32) -> i32;
        fn AdjustWindowRectEx(lp_rect: *mut Rect, dw_style: u32, b_menu: i32, dw_ex_style: u32) -> i32;
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            h_wnd_parent: Hwnd,
            h_menu: Hmenu,
            h_instance: Hinstance,
            lp_param: *mut c_void,
        ) -> Hwnd;
        fn ShowWindow(h_wnd: Hwnd, n_cmd_show: i32) -> i32;
        fn UpdateWindow(h_wnd: Hwnd) -> i32;
        fn SetForegroundWindow(h_wnd: Hwnd) -> i32;
        fn DestroyWindow(h_wnd: Hwnd) -> i32;
        fn DefWindowProcW(h_wnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn GetMessageW(lp_msg: *mut Msg, h_wnd: Hwnd, w_msg_filter_min: u32, w_msg_filter_max: u32) -> i32;
        fn TranslateMessage(lp_msg: *const Msg) -> i32;
        fn DispatchMessageW(lp_msg: *const Msg) -> isize;
        fn PostQuitMessage(n_exit_code: i32);
        fn SendMessageW(h_wnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn SetWindowTextW(h_wnd: Hwnd, lp_string: *const u16) -> i32;
        fn EnableWindow(h_wnd: Hwnd, b_enable: i32) -> i32;
        fn SetTimer(h_wnd: Hwnd, n_id_event: usize, u_elapse: u32, lp_timer_func: *const c_void) -> usize;
        fn KillTimer(h_wnd: Hwnd, u_id_event: usize) -> i32;
        fn SetWindowLongPtrW(h_wnd: Hwnd, n_index: i32, dw_new_long: isize) -> isize;
        fn GetWindowLongPtrW(h_wnd: Hwnd, n_index: i32) -> isize;
    }

    const ICC_PROGRESS_CLASS: u32 = 0x0000_0020;
    const WS_OVERLAPPED: u32 = 0x0000_0000;
    const WS_CAPTION: u32 = 0x00C0_0000;
    const WS_SYSMENU: u32 = 0x0008_0000;
    const WS_MINIMIZEBOX: u32 = 0x0002_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const SS_LEFT: u32 = 0x0000_0000;
    const SS_PATHELLIPSIS: u32 = 0x0000_8000;
    const SS_ENDELLIPSIS: u32 = 0x0000_4000;
    const BS_PUSHBUTTON: u32 = 0x0000_0000;
    const PBS_SMOOTH: u32 = 0x0000_0001;

    const WM_DESTROY: u32 = 0x0002;
    const WM_CLOSE: u32 = 0x0010;
    const WM_SETFONT: u32 = 0x0030;
    const WM_COMMAND: u32 = 0x0111;
    const WM_TIMER: u32 = 0x0113;
    const PBM_SETPOS: u32 = 0x0402;
    const PBM_SETRANGE32: u32 = 0x0406;

    const GWLP_USERDATA: i32 = -21;
    const SM_CXSCREEN: i32 = 0;
    const SM_CYSCREEN: i32 = 1;
    const SW_SHOWNORMAL: i32 = 1;
    const COLOR_BTNFACE: usize = 15;
    const IDC_ARROW: usize = 32512;
    const IDC_CANCEL_BTN: usize = 2;
    const TIMER_POLL_ID: usize = 101;
    const CLEARTYPE_QUALITY: u32 = 5;
    const DEFAULT_CHARSET: u32 = 1;

    struct DialogState {
        progress: Arc<Mutex<ExtractProgress>>,
        cancel: Arc<AtomicBool>,
        stage_lbl: Hwnd,
        file_lbl: Hwnd,
        bar: Hwnd,
        cancel_btn: Hwnd,
        last_permille: u32,
        last_stage: String,
        last_file: String,
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: Hwnd,
        msg: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut DialogState;
        match msg {
            WM_TIMER if w_param == TIMER_POLL_ID && !ptr.is_null() => {
                let st = unsafe { &mut *ptr };
                let snap = st.progress.lock().ok().map(|p| p.clone());
                if let Some(snap) = snap {
                    if snap.permille != st.last_permille {
                        unsafe {
                            SendMessageW(st.bar, PBM_SETPOS, snap.permille as usize, 0);
                        }
                        st.last_permille = snap.permille;
                    }
                    if snap.stage_line != st.last_stage {
                        let w = to_wide(&snap.stage_line);
                        unsafe { SetWindowTextW(st.stage_lbl, w.as_ptr()) };
                        st.last_stage = snap.stage_line;
                    }
                    if snap.current_file != st.last_file {
                        let w = to_wide(&snap.current_file);
                        unsafe { SetWindowTextW(st.file_lbl, w.as_ptr()) };
                        st.last_file = snap.current_file;
                    }
                    if snap.done {
                        unsafe {
                            KillTimer(hwnd, TIMER_POLL_ID);
                            DestroyWindow(hwnd);
                        }
                    }
                }
                0
            }
            WM_COMMAND if (w_param & 0xFFFF) == IDC_CANCEL_BTN && !ptr.is_null() => {
                let st = unsafe { &mut *ptr };
                st.cancel.store(true, Ordering::Relaxed);
                let txt = to_wide("正在取消...");
                unsafe {
                    SetWindowTextW(st.cancel_btn, txt.as_ptr());
                    EnableWindow(st.cancel_btn, 0);
                }
                0
            }
            WM_CLOSE => {
                if !ptr.is_null() {
                    let st = unsafe { &mut *ptr };
                    st.cancel.store(true, Ordering::Relaxed);
                    let txt = to_wide("正在取消...");
                    unsafe {
                        SetWindowTextW(st.cancel_btn, txt.as_ptr());
                        EnableWindow(st.cancel_btn, 0);
                    }
                }
                // Wait for worker thread to clean up `.part` file and set `done = true`!
                0
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) },
        }
    }

    pub fn run_progress_dialog(
        source_dir: &Path,
        dest_dir: &Path,
        progress: &Arc<Mutex<ExtractProgress>>,
        cancel: &Arc<AtomicBool>,
    ) {
        let icc = InitCommonControlsExStruct {
            dw_size: std::mem::size_of::<InitCommonControlsExStruct>() as u32,
            dw_icc: ICC_PROGRESS_CLASS,
        };
        unsafe { InitCommonControlsEx(&icc) };

        let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
        let class_name = to_wide("FlightRoguelikeWtExtractProgressClass");

        let wc = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            style: 0,
            lpfn_wnd_proc: wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinst,
            h_icon: std::ptr::null_mut(),
            h_cursor: unsafe { LoadCursorW(std::ptr::null_mut(), IDC_ARROW as *const u16) },
            hbr_background: (COLOR_BTNFACE + 1) as Hbrush,
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
            h_icon_sm: std::ptr::null_mut(),
        };
        unsafe { RegisterClassExW(&wc) };

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let ex_style = WS_EX_TOPMOST;
        let mut rect = Rect {
            left: 0,
            top: 0,
            right: 600,
            bottom: 248,
        };
        unsafe { AdjustWindowRectEx(&mut rect, style, 0, ex_style) };
        let win_w = rect.right - rect.left;
        let win_h = rect.bottom - rect.top;
        let scr_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let scr_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let x = ((scr_w - win_w) / 2).max(40);
        let y = ((scr_h - win_h) / 2).max(40);

        let title = to_wide("肉鸽雷霆 · 正在提取《战争雷霆》独立资源库");
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class_name.as_ptr(),
                title.as_ptr(),
                style | WS_VISIBLE,
                x,
                y,
                win_w,
                win_h,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                std::ptr::null_mut(),
            )
        };
        if hwnd.is_null() {
            // Fallback: wait until worker finishes even if GUI couldn't open.
            while !progress.lock().map(|p| p.done).unwrap_or(true) {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            unsafe { UnregisterClassW(class_name.as_ptr(), hinst) };
            return;
        }

        let font_face = to_wide("Microsoft YaHei UI");
        let font_title = unsafe {
            CreateFontW(
                -17, 0, 0, 0, 700, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0,
                font_face.as_ptr(),
            )
        };
        let font_body = unsafe {
            CreateFontW(
                -13, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0,
                font_face.as_ptr(),
            )
        };

        let cls_static = to_wide("STATIC");
        let cls_progress = to_wide("msctls_progress32");
        let cls_button = to_wide("BUTTON");

        let make_child = |cls: &[u16], text: &str, st: u32, cx: i32, cy: i32, cw: i32, ch: i32, id: usize, font: Hfont| -> Hwnd {
            let t = to_wide(text);
            let h = unsafe {
                CreateWindowExW(
                    0,
                    cls.as_ptr(),
                    t.as_ptr(),
                    WS_CHILD | WS_VISIBLE | st,
                    cx,
                    cy,
                    cw,
                    ch,
                    hwnd,
                    id as Hmenu,
                    hinst,
                    std::ptr::null_mut(),
                )
            };
            if !h.is_null() && !font.is_null() {
                unsafe { SendMessageW(h, WM_SETFONT, font as usize, 1) };
            }
            h
        };

        let _header = make_child(
            &cls_static,
            "正在提取《战争雷霆》空战模型、高清涂装、地图与原声音效...",
            SS_LEFT,
            20, 14, 560, 24, 0, font_title,
        );
        let stage_lbl = make_child(
            &cls_static,
            "步骤 1/2：正在扫描《战争雷霆》资源依赖...",
            SS_LEFT | SS_ENDELLIPSIS,
            20, 46, 560, 22, 0, font_body,
        );
        let bar = make_child(
            &cls_progress,
            "",
            PBS_SMOOTH,
            20, 76, 560, 26, 0, std::ptr::null_mut(),
        );
        unsafe {
            SendMessageW(bar, PBM_SETRANGE32, 0, 10000);
            SendMessageW(bar, PBM_SETPOS, 0, 0);
        }
        let file_lbl = make_child(
            &cls_static,
            "当前文件：准备中...",
            SS_LEFT | SS_PATHELLIPSIS,
            20, 112, 560, 20, 0, font_body,
        );
        let _src_lbl = make_child(
            &cls_static,
            &format!("源目录：{}", source_dir.display()),
            SS_LEFT | SS_PATHELLIPSIS,
            20, 138, 560, 20, 0, font_body,
        );
        let _dst_lbl = make_child(
            &cls_static,
            &format!("提取到：{}（独立副本，游玩时不再访问正式版）", dest_dir.display()),
            SS_LEFT | SS_PATHELLIPSIS,
            20, 162, 560, 20, 0, font_body,
        );
        let cancel_btn = make_child(
            &cls_button,
            "取消提取",
            BS_PUSHBUTTON,
            468, 198, 112, 32, IDC_CANCEL_BTN, font_body,
        );

        let state = Box::new(DialogState {
            progress: Arc::clone(progress),
            cancel: Arc::clone(cancel),
            stage_lbl,
            file_lbl,
            bar,
            cancel_btn,
            last_permille: u32::MAX,
            last_stage: String::new(),
            last_file: String::new(),
        });
        let state_ptr = Box::into_raw(state);
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            ShowWindow(hwnd, SW_SHOWNORMAL);
            UpdateWindow(hwnd);
            SetForegroundWindow(hwnd);
            SetTimer(hwnd, TIMER_POLL_ID, 50, std::ptr::null());
        }

        let mut msg = Msg {
            hwnd: std::ptr::null_mut(),
            message: 0,
            w_param: 0,
            l_param: 0,
            time: 0,
            pt: Point { x: 0, y: 0 },
            l_private: 0,
        };
        while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(state_ptr));
            if !font_title.is_null() {
                DeleteObject(font_title);
            }
            if !font_body.is_null() {
                DeleteObject(font_body);
            }
            UnregisterClassW(class_name.as_ptr(), hinst);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_extraction_target_guards_source_overlap_and_appends_subdir() {
        let src = Path::new(r"C:\Program Files (x86)\Steam\steamapps\common\War Thunder");
        assert!(resolve_extraction_target(src, src).is_err());
        assert!(resolve_extraction_target(src, &src.join("wt_extracted")).is_err());
        assert!(resolve_extraction_target(src, Path::new(r"C:\Program Files (x86)\Steam")).is_err());

        let fresh = std::env::temp_dir().join("flight_roguelike_test_nonexistent_dest");
        let resolved = resolve_extraction_target(src, &fresh).expect("nonexistent dir is valid");
        assert_eq!(resolved, fresh);

        let named = Path::new(r"D:\SomeFolder\wt_extracted");
        let resolved_named = resolve_extraction_target(src, named).expect("wt_extracted suffix kept");
        assert_eq!(resolved_named, named);
    }

    #[test]
    fn format_bytes_and_eta_are_human_readable() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(250 * 1024 * 1024), "250.0 MB");
        assert_eq!(format_bytes(8 * 1024 * 1024 * 1024), "8.00 GB");
        assert_eq!(format_eta_secs(0.3), "即将完成");
        assert_eq!(format_eta_secs(12.4), "剩余约 12 秒");
        assert_eq!(format_eta_secs(75.0), "剩余约 1 分 15 秒");
    }

    #[test]
    #[ignore]
    fn verify_real_steam_extraction_plan_on_local_retail_client() {
        let steam = Path::new(r"C:\Program Files (x86)\Steam\steamapps\common\War Thunder");
        assert!(steam.is_dir(), "Steam War Thunder must exist for this test");
        let prog = Arc::new(Mutex::new(ExtractProgress::default()));
        let cancel = Arc::new(AtomicBool::new(false));
        let plan = plan_extraction(steam, &prog, &cancel).expect("plan Steam extraction");
        println!(
            "STEAM EXTRACTION PLAN: files={} total={} aircraft={} maps={} miss_ac_tex={} miss_map_tex={}",
            plan.files.len(),
            format_bytes(plan.total_bytes),
            plan.aircraft_count,
            plan.map_count,
            plan.missing_aircraft_textures,
            plan.missing_map_textures,
        );
        assert_eq!(plan.aircraft_count, 602);
        assert_eq!(plan.map_count, 61);
        assert!(plan.files.len() > 500);
    }
}
