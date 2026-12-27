//! Traces and exports the exact minimal subset of War Thunder assets (aircraft `.grp`
//! models, `levels/*.bin` maps, terrain/rendinst `.grp` packs, SD `.dxp.bin` textures,
//! `aces.vromfs.bin`, `ui/atlases.vromfs.bin`, `fx.dxp.bin`, and the 7 aviation sound banks)
//! needed for a fully offline, zero-install standalone Release package.
//!
//! Usage:
//!   cargo run --release --offline --bin bundle_wt_assets -- \
//!     --wt-dir "D:\WarThunderOffline\0.9.5+\client" \
//!     --profile full|campaign|core \
//!     [--out <dest_dir>] [--dry-run]

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
use wt_unpack::blk::{self, Block, Value};
use wt_unpack::landclass::GroundMaterial;
use wt_unpack::level::Level;
use wt_unpack::rendinst::{LAND_CLASS, REND_INST, ResourceIndex, model_descs_where};
use wt_unpack::texlib::texture_key;
use wt_unpack::vehicle;

const SOUND_BANKS: &[&str] = &[
    "sound/aircraft_engines.assets.bank",
    "sound/aircraft_guns.assets.bank",
    "sound/aircraft_effects.assets.bank",
    "sound/aircraft_common.assets.bank",
    "sound/aircraft_ambient.assets.bank",
    "sound/aircraft_gui.assets.bank",
    "sound/_dialogs_zh.assets.bank",
];

const EU_CAMPAIGN_MAPS: &[&str] = &[
    "berlin",
    "arcade_ireland",
    "britain",
    "dover_strait",
    "air_normandy",
    "bulge",
    "ruhr",
    "hurtgen",
    "air_denmark",
    "malta",
    "sicily",
    "spain",
    "air_pyrenees",
    "sector_montmedy",
    "tunisia",
    "arcade_mediterranean",
    "arcade_alps",
    "korsun",
];

fn parse_core_aircraft_sources(game_src_dir: &Path) -> Result<Vec<(String, String, String)>> {
    let text = fs::read_to_string(game_src_dir.join("wt_assets.rs"))?;
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("(\"") || !trimmed.contains("aircrafts/") {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('"').collect();
        if parts.len() >= 6 && parts[3].starts_with("aircrafts/") && parts[3].ends_with(".grp") {
            out.push((
                parts[1].to_string(),
                parts[3].to_string(),
                parts[5].to_string(),
            ));
        }
    }
    Ok(out)
}

fn parse_all_prop_map_stems(game_src_dir: &Path) -> Result<Vec<String>> {
    let text = fs::read_to_string(game_src_dir.join("wt_maps.rs"))?;
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(idx) = line.find("stem: \"") {
            let rest = &line[idx + 7..];
            if let Some(end) = rest.find('"') {
                out.push(rest[..end].to_string());
            }
        }
    }
    Ok(out)
}

/// Build an SD-first texture lookup across `content/base` & `patch/content/base` (skipping the 57 GB `content.hq/`),
/// plus an optional fallback scan of `content.hq` ONLY if needed.
fn build_sd_texture_index(wt: &Path) -> Result<HashMap<String, PathBuf>> {
    let mut packs = Vec::new();
    for sub in ["content/base/res", "patch/content/base/res"] {
        let dir = wt.join(sub);
        if dir.is_dir() {
            collect_dxp(&dir, &mut packs);
        }
    }
    // Sort so base SD packs come first, then `-hq` packs inside base, then `patch/` packs override!
    packs.sort_by_key(|p| {
        let rel = p.strip_prefix(wt).unwrap_or(p);
        let is_patch = rel
            .components()
            .any(|c| c.as_os_str() == "patch");
        let is_hq = p
            .file_name()
            .is_some_and(|n| n.to_string_lossy().contains("-hq.dxp.bin"));
        (is_patch, is_hq, p.clone())
    });

    let mut index = HashMap::new();
    for path in packs {
        let Ok(mut f) = fs::File::open(&path) else {
            continue;
        };
        use std::io::Read;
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
        let Ok(ofs) = wt_unpack::bytes::Reader::new(&dump).u32().map(|ofs| ofs as usize) else {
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

fn collect_dxp(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            // Skip tanks, ships, characters, equipment folders!
            if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                if matches!(name, "tanks" | "ships" | "characters" | "equipment") {
                    continue;
                }
            }
            collect_dxp(&p, out);
        } else if p.to_string_lossy().ends_with(".dxp.bin") {
            out.push(p);
        }
    }
}

fn load_dyn_model_descs(wt: &Path) -> Result<HashMap<String, Block>> {
    let mut descs = HashMap::new();
    for rel in [
        "patch/content/base/res/dynModelDesc.bin",
        "content/base/res/dynModelDesc.bin",
    ] {
        let Ok(raw) = fs::read(wt.join(rel)) else { continue };
        let root = blk::parse(&raw, None).map_err(|e| format!("parsing {rel}: {e:#}"))?;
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

fn add_rel(wt: &Path, rel: &str, set: &mut BTreeSet<PathBuf>) {
    let p = wt.join(rel);
    if p.is_file() {
        set.insert(PathBuf::from(rel));
    }
}

fn add_abs(wt: &Path, abs: &Path, set: &mut BTreeSet<PathBuf>) {
    if abs.is_file() {
        if let Ok(rel) = abs.strip_prefix(wt) {
            set.insert(rel.to_path_buf());
        }
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let arg_val = |flag: &str| -> Option<String> {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1).cloned())
    };
    let wt_dir = PathBuf::from(
        arg_val("--wt-dir").unwrap_or_else(|| r"D:\WarThunderOffline\0.9.5+\client".to_string()),
    );
    let profile = arg_val("--profile").unwrap_or_else(|| "all-report".to_string());
    let out_dir = arg_val("--out").map(PathBuf::from);
    let dry_run = args.iter().any(|a| a == "--dry-run") || out_dir.is_none();

    let game_src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let core_53 = parse_core_aircraft_sources(&game_src)?;
    let mut all_602 = core_53.clone();
    for &(id, pack, model) in openthunder::ussr_tree_data::USSR_EXTRA_WT_SOURCES
        .iter()
        .chain(openthunder::usa_tree_data::USA_EXTRA_WT_SOURCES.iter())
        .chain(openthunder::gbr_tree_data::GBR_EXTRA_WT_SOURCES.iter())
        .chain(openthunder::jpn_tree_data::JPN_EXTRA_WT_SOURCES.iter())
        .chain(openthunder::ger_tree_data::GER_EXTRA_WT_SOURCES.iter())
    {
        all_602.push((id.to_string(), pack.to_string(), model.to_string()));
    }
    let all_61_maps = parse_all_prop_map_stems(&game_src)?;

    // Rank 1..=3 campaign planes + all core 53 (which covers all enemies in roguelike.rs)
    let campaign_planes: Vec<(String, String, String)> = all_602
        .iter()
        .filter(|(id, _, _)| {
            core_53.iter().any(|(c, _, _)| c == id) || openthunder::planes::tech_rank(id) <= 3
        })
        .cloned()
        .collect();

    println!("Indexing SD textures & level resources from {} ...", wt_dir.display());
    let sd_tex = build_sd_texture_index(&wt_dir)?;
    let dyn_descs = load_dyn_model_descs(&wt_dir)?;
    let res_index = ResourceIndex::build(&wt_dir, &[REND_INST, LAND_CLASS])?;
    println!(
        "Indexed {} SD textures, {} dynModels, {} rendinst/landclass resources.",
        sd_tex.len(),
        dyn_descs.len(),
        res_index.len()
    );

    let compute_bundle = |label: &str,
                          planes: &[(String, String, String)],
                          maps: &[String]|
     -> Result<BTreeSet<PathBuf>> {
        let mut files: BTreeSet<PathBuf> = BTreeSet::new();

        // 1. Core metadata, portraits, VFX, audio
        for rel in [
            "aces.vromfs.bin",
            "ui/atlases.vromfs.bin",
            "content/base/res/dynModelDesc.bin",
            "patch/content/base/res/dynModelDesc.bin",
            "content/base/res/riDesc.bin",
            "patch/content/base/res/riDesc.bin",
            "content/base/res/fx.dxp.bin",
            "patch/content/base/res/fx.dxp.bin",
            "content/base/res/aces.dxp.bin",
            "content/base/res/aircrafts.dxp.bin",
            "content/base/res/aircrafts.grp",
            "content/base/res/aircrafts/aircrafts.dxp.bin",
        ] {
            add_rel(&wt_dir, rel, &mut files);
        }
        for s in SOUND_BANKS {
            add_rel(&wt_dir, s, &mut files);
        }

        // 2. Aircraft .grp packs + exact SD texture .dxp.bin packs
        let mut missing_ac_tex = 0usize;
        let mut ac_dxps: BTreeSet<PathBuf> = BTreeSet::new();
        for (_id, pack_rel, model_name) in planes {
            for root in ["content/base/res", "patch/content/base/res"] {
                add_rel(&wt_dir, &format!("{root}/{pack_rel}"), &mut files);
            }
            if let Some(desc) = dyn_descs.get(model_name) {
                for tex in tex_names_from_desc(desc) {
                    if let Some(p) = sd_tex
                        .get(&tex)
                        .or_else(|| sd_tex.get(&format!("{tex}$hq")))
                    {
                        add_abs(&wt_dir, p, &mut ac_dxps);
                    } else {
                        missing_ac_tex += 1;
                    }
                }
            }
        }
        files.extend(ac_dxps.iter().cloned());

        // 3. Maps: levels/<stem>.bin + exact LAND_CLASS/REND_INST .grp + exact SD .dxp.bin
        let mut map_grps: BTreeSet<PathBuf> = BTreeSet::new();
        let mut map_dxps: BTreeSet<PathBuf> = BTreeSet::new();
        let mut wanted_ri: HashSet<String> = HashSet::new();
        let mut wanted_map_tex: HashSet<String> = HashSet::new();

        for stem in maps {
            let rel = format!("levels/{stem}.bin");
            let abs = wt_dir.join(&rel);
            if !abs.is_file() {
                continue;
            }
            files.insert(PathBuf::from(&rel));
            let mmap = vehicle::map(&abs)?;
            let level = Level::parse(&mmap)?;

            if let Ok(Some(lm)) = level.landmesh() {
                if let Ok(dm) = lm.detail_map() {
                    for lc in &dm.land_classes {
                        if let Some(p) = res_index.find(LAND_CLASS, &lc.name) {
                            add_abs(&wt_dir, p, &mut map_grps);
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
                                add_abs(&wt_dir, p, &mut map_grps);
                            }
                        }
                    }
                }
            }
        }

        let ri_descs = model_descs_where(&wt_dir, |n| wanted_ri.contains(n))?;
        for desc in ri_descs.values() {
            for tex in tex_names_from_desc(desc) {
                wanted_map_tex.insert(tex);
            }
        }

        let mut missing_map_tex = 0usize;
        for tex in &wanted_map_tex {
            if let Some(p) = sd_tex
                .get(tex)
                .or_else(|| sd_tex.get(&format!("{tex}$hq")))
            {
                add_abs(&wt_dir, p, &mut map_dxps);
            } else {
                missing_map_tex += 1;
            }
        }
        files.extend(map_grps.iter().cloned());
        files.extend(map_dxps.iter().cloned());

        let sum_bytes = |it: &BTreeSet<PathBuf>| -> u64 {
            it.iter()
                .filter_map(|r| fs::metadata(wt_dir.join(r)).ok().map(|m| m.len()))
                .sum()
        };
        let total_b = sum_bytes(&files);
        let ac_dxp_b = sum_bytes(&ac_dxps);
        let map_grp_b = sum_bytes(&map_grps);
        let map_dxp_b = sum_bytes(&map_dxps);
        println!(
            "[{label}] planes={} maps={} -> TOTAL={} files ({:.1} MB) | ac_dxp={:.1} MB ({} miss), map_grp={:.1} MB ({} files), map_dxp={:.1} MB ({} files, {} miss)",
            planes.len(),
            maps.len(),
            files.len(),
            total_b as f64 / 1_048_576.0,
            ac_dxp_b as f64 / 1_048_576.0,
            missing_ac_tex,
            map_grp_b as f64 / 1_048_576.0,
            map_grps.len(),
            map_dxp_b as f64 / 1_048_576.0,
            map_dxps.len(),
            missing_map_tex,
        );
        Ok(files)
    };

    let eu_maps: Vec<String> = EU_CAMPAIGN_MAPS.iter().map(|s| s.to_string()).collect();

    let chosen = match profile.as_str() {
        "core" => compute_bundle("core53+eu18", &core_53, &eu_maps)?,
        "campaign" => compute_bundle("rank1to3+eu18", &campaign_planes, &eu_maps)?,
        "full" => compute_bundle("all602+all61maps", &all_602, &all_61_maps)?,
        _ => {
            let _ = compute_bundle("core53+eu18", &core_53, &eu_maps)?;
            let _ = compute_bundle("rank1to3+eu18", &campaign_planes, &eu_maps)?;
            compute_bundle("all602+all61maps", &all_602, &all_61_maps)?
        }
    };

    if !dry_run {
        let dest = out_dir.expect("out_dir required when not --dry-run");
        let mut copied = 0usize;
        let mut skipped = 0usize;
        let mut total_bytes = 0u64;
        for rel in &chosen {
            let src = wt_dir.join(rel);
            let dst = dest.join(rel);
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)?;
            }
            let src_len = fs::metadata(&src)?.len();
            total_bytes += src_len;
            let same = fs::metadata(&dst).is_ok_and(|m| m.len() == src_len);
            if same {
                skipped += 1;
            } else {
                fs::copy(&src, &dst)
                    .map_err(|e| format!("copying {} -> {}: {e}", src.display(), dst.display()))?;
                copied += 1;
            }
        }
        println!(
            "Exported {} files ({:.1} MB) to {} (copied={}, up_to_date={}).",
            chosen.len(),
            total_bytes as f64 / 1_048_576.0,
            dest.display(),
            copied,
            skipped
        );
    }

    Ok(())
}
