//! Decoder for War Thunder Dagor Engine `ANIM` (AnimV20 v0x300/v0x301) skeletal
//! animation resources stored inside `.grp` vehicle packs (`<model>_anim`).
//!
//! Each aircraft `.grp` pack includes a `<model>_anim` resource (class ID
//! `0x40C586F9`) containing ACL v2.1.0 compressed `qvvf` (rotation +
//! translation + scale) tracks for every keyframed movable mechanism:
//! landing gear legs/linkages/bay doors (`gear_l*`, `gear_r*`, `gear_c*`),
//! flaps (`flap_l`, `flap_r`, ...), radiator shutters (`radiator*`),
//! cockpit canopy (`blister*`), leading-edge slats (`slat*`), airbrakes,
//! tailhooks, and more.

use std::collections::HashMap;

use anyhow::{bail, ensure, Result};

/// GRP resource class ID for Dagor `AnimV20::AnimData` (`*_anim`).
pub const ANIM_2_DATA_CLASS_ID: u32 = 0x40C5_86F9;

/// One local-space PRS sample in Dagor's left-handed coordinate frame.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct DagorPrs {
    /// Unit quaternion `(x, y, z, w)` in Dagor's local node frame.
    pub rotation: [f32; 4],
    /// Local translation `(x, y, z)` in metres.
    pub translation: [f32; 3],
    /// Local scale `(x, y, z)`.
    pub scale: [f32; 3],
}

impl Default for DagorPrs {
    fn default() -> Self {
        Self {
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation: [0.0; 3],
            scale: [1.0; 3],
        }
    }
}

/// Decoded War Thunder `<model>_anim` clip.
#[derive(Clone, Debug)]
pub struct AircraftAnim {
    pub sample_rate: f32,
    pub num_samples: usize,
    pub duration_secs: f32,
    /// Per-node keyframe samples (`samples.len() == num_samples`), keyed by exact Dagor skeleton node name.
    pub tracks: HashMap<String, Vec<DagorPrs>>,
    /// Note-track labels (`start`, `finish`, etc.) with time in seconds.
    pub labels: Vec<(String, f32)>,
}

impl AircraftAnim {
    /// Sample a node's Dagor local PRS at normalized phase `t in [0.0, 1.0]` with linear/slerp interpolation.
    pub fn sample(&self, node_name: &str, t: f32) -> Option<DagorPrs> {
        let samples = self.tracks.get(node_name)?;
        if samples.is_empty() {
            return None;
        }
        if samples.len() == 1 {
            return Some(samples[0]);
        }
        let u = t.clamp(0.0, 1.0) * (samples.len() - 1) as f32;
        let i0 = (u.floor() as usize).min(samples.len() - 1);
        let i1 = (i0 + 1).min(samples.len() - 1);
        let frac = u - i0 as f32;
        let a = samples[i0];
        let b = samples[i1];
        Some(lerp_prs(a, b, frac))
    }

    /// True if the named node actually moves (rotates or translates) across the animation clip.
    pub fn node_moves(&self, node_name: &str) -> bool {
        let Some(samples) = self.tracks.get(node_name) else {
            return false;
        };
        if samples.len() < 2 {
            return false;
        }
        let first = samples[0];
        samples.iter().skip(1).any(|s| {
            let dp = (0..3).map(|k| (s.translation[k] - first.translation[k]).abs()).fold(0.0f32, f32::max);
            let dot = (0..4).map(|k| s.rotation[k] * first.rotation[k]).sum::<f32>().abs();
            dp > 2e-3 || dot < 0.9999
        })
    }
}

fn lerp_prs(a: DagorPrs, b: DagorPrs, t: f32) -> DagorPrs {
    let translation = [0, 1, 2].map(|k| a.translation[k] + (b.translation[k] - a.translation[k]) * t);
    let scale = [0, 1, 2].map(|k| a.scale[k] + (b.scale[k] - a.scale[k]) * t);
    // Shortest-arc nlerp/slerp for quaternions.
    let mut dot: f32 = (0..4).map(|k| a.rotation[k] * b.rotation[k]).sum();
    let mut bq = b.rotation;
    if dot < 0.0 {
        dot = -dot;
        bq = bq.map(|c| -c);
    }
    let rotation = if dot > 0.9995 {
        let q = [0, 1, 2, 3].map(|k| a.rotation[k] + (bq[k] - a.rotation[k]) * t);
        normalize_quat(q)
    } else {
        let theta = dot.clamp(-1.0, 1.0).acos();
        let sin_t = theta.sin().max(1e-6);
        let w0 = ((1.0 - t) * theta).sin() / sin_t;
        let w1 = (t * theta).sin() / sin_t;
        normalize_quat([0, 1, 2, 3].map(|k| a.rotation[k] * w0 + bq[k] * w1))
    };
    DagorPrs { rotation, translation, scale }
}

fn normalize_quat(q: [f32; 4]) -> [f32; 4] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len > 1e-8 {
        q.map(|c| c / len)
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct Aligned16([u8; 16]);

extern "C" {
    fn wt_acl_inspect(
        aligned_data: *const u8,
        out_num_tracks: *mut u32,
        out_num_samples: *mut u32,
        out_sample_rate: *mut f32,
    ) -> bool;

    fn wt_acl_decode_all(
        aligned_data: *const u8,
        num_samples: u32,
        num_tracks: u32,
        output: *mut DagorPrs,
    ) -> bool;
}

fn read_u16(b: &[u8], off: usize) -> Result<u16> {
    let s = b.get(off..off + 2).ok_or_else(|| anyhow::anyhow!("ANIM truncated u16 at {off:#x}"))?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn read_u32(b: &[u8], off: usize) -> Result<u32> {
    let s = b.get(off..off + 4).ok_or_else(|| anyhow::anyhow!("ANIM truncated u32 at {off:#x}"))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_u64(b: &[u8], off: usize) -> Result<u64> {
    let s = b.get(off..off + 8).ok_or_else(|| anyhow::anyhow!("ANIM truncated u64 at {off:#x}"))?;
    Ok(u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
}

fn read_cstr(b: &[u8], off: usize) -> Result<String> {
    let rest = b.get(off..).ok_or_else(|| anyhow::anyhow!("ANIM string offset {off:#x} out of bounds"))?;
    let end = rest.iter().position(|&c| c == 0).unwrap_or(rest.len());
    Ok(String::from_utf8_lossy(&rest[..end]).into_owned())
}

/// Parses a War Thunder `ANIM` (`AnimV20::AnimData`, v0x300 or v0x301) resource chunk from a `.grp` pack.
///
/// Inside `.grp` packs, `<model>_anim` begins with a Dagor compressed-block header:
/// - Uncompressed: `u32 size` (bit 31 clear), followed immediately by `'ANIM'`.
/// - Oodle-compressed: `u32 (0x8000_0000 | packed_len)`, `u32 unpacked_len`, followed by Oodle Kraken bytes.
/// - Zstd-compressed: `u32 (flags | packed_len)`, `u32 unpacked_len`, followed by a zstd frame (`28 B5 2F FD`).
pub fn parse_anim(raw: &[u8]) -> Result<AircraftAnim> {
    let decompressed: Vec<u8>;
    let data: &[u8] = if raw.get(0..4) == Some(b"ANIM") {
        raw
    } else if raw.get(4..8) == Some(b"ANIM") {
        &raw[4..]
    } else if raw.len() >= 12 {
        let tag = read_u32(raw, 0)?;
        let unpacked_len = read_u32(raw, 4)? as usize;
        let payload = &raw[8..];
        let packed_len = (tag & 0x3FFF_FFFF) as usize;
        let stream = payload.get(..packed_len.min(payload.len())).unwrap_or(payload);
        ensure!(
            unpacked_len >= 80 && unpacked_len <= 32 * 1024 * 1024,
            "unexpected compressed ANIM unpacked_len {unpacked_len}"
        );
        if stream.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]) {
            let mut dec = ruzstd::decoding::StreamingDecoder::new(stream)
                .map_err(|e| anyhow::anyhow!("zstd ANIM init: {e:?}"))?;
            let mut out = Vec::with_capacity(unpacked_len);
            std::io::Read::read_to_end(&mut dec, &mut out)?;
            decompressed = out;
        } else if (tag & 0x8000_0000) != 0 {
            let mut out = vec![0u8; unpacked_len];
            lztans::decode(stream, &mut out)
                .map_err(|e| anyhow::anyhow!("Oodle ANIM decode: {e:?}"))?;
            decompressed = out;
        } else {
            bail!("ANIM resource missing 'ANIM' magic (tag={tag:#x})");
        }
        if decompressed.get(0..4) == Some(b"ANIM") {
            &decompressed[..]
        } else if decompressed.get(4..8) == Some(b"ANIM") {
            &decompressed[4..]
        } else {
            bail!("decompressed ANIM missing 'ANIM' magic");
        }
    } else {
        bail!("ANIM resource too short ({} bytes)", raw.len());
    };
    ensure!(data.len() >= 16 + 64, "ANIM resource too short ({} bytes)", data.len());
    let ver = read_u32(data, 4)?;
    ensure!(ver == 0x300 || ver == 0x301, "unsupported ANIM version {ver:#x}");
    let hdr_size = read_u32(data, 8)? as usize;
    let dump_size = read_u32(data, 12)? as usize;
    ensure!(hdr_size == 16, "unexpected ANIM hdr_size {hdr_size}");
    ensure!(hdr_size + dump_size + 64 <= data.len(), "ANIM dumpSize {dump_size:#x} exceeds buffer {}", data.len());

    let dump = &data[hdr_size..hdr_size + dump_size];
    let dd = &data[hdr_size + dump_size..hdr_size + dump_size + 64];

    // DumpData layout (4 PatchableTab structs, each 16 bytes: u64 offset, u32 count, u32 pad):
    //   [0] chanPoint3 (pos, scale)
    //   [1] chanQuat   (rot)
    //   [2] chanReal
    //   [3] noteTrack
    let tab = |idx: usize| -> Result<(usize, usize)> {
        let base = idx * 16;
        let ofs = read_u32(dd, base)? as usize;
        let cnt = read_u32(dd, base + 4)? as usize;
        Ok((ofs, cnt))
    };

    let (p3_ofs, p3_cnt) = tab(0)?;
    let (q_ofs, q_cnt) = tab(1)?;
    let (note_ofs, note_cnt) = tab(3)?;

    // Parse note track labels.
    let mut labels = Vec::with_capacity(note_cnt);
    for i in 0..note_cnt {
        let base = note_ofs + i * 16;
        if base + 16 > dump.len() {
            break;
        }
        let name_ofs = read_u64(dump, base)? as usize;
        let time_ticks = read_u32(dump, base + 8)? as i32;
        if let Ok(name) = read_cstr(dump, name_ofs) {
            labels.push((name, time_ticks as f32 / (60 << 8) as f32));
        }
    }

    // Prefer chanQuat[0] (or chanPoint3[0]); in Dagor PRS channels share the same ACL qvvf blob!
    let (chan_ofs, chan_cnt) = if q_cnt > 0 { (q_ofs, q_cnt) } else { (p3_ofs, p3_cnt) };
    ensure!(chan_cnt > 0, "ANIM contains no rotation or position channels");
    ensure!(chan_ofs + 40 <= dump.len(), "ANIM channel table out of bounds");

    let anim_ofs = read_u64(dump, chan_ofs)? as usize;
    let nt_ofs = read_u64(dump, chan_ofs + 8)? as usize;
    let node_num = read_u32(dump, chan_ofs + 16)? as usize;
    let nn_ofs = read_u64(dump, chan_ofs + 32)? as usize;

    ensure!(anim_ofs + 32 <= dump.len(), "ACL offset out of bounds");
    let acl_size = read_u32(dump, anim_ofs)? as usize;
    ensure!(acl_size >= 32 && anim_ofs + acl_size <= dump.len(), "invalid ACL buffer size {acl_size}");
    let acl_bytes = &dump[anim_ofs..anim_ofs + acl_size];

    // Copy ACL stream into 16-byte-aligned storage as required by acl::compressed_tracks.
    let mut aligned = vec![Aligned16([0u8; 16]); acl_bytes.len().div_ceil(16)];
    for (dst, chunk) in aligned.iter_mut().zip(acl_bytes.chunks(16)) {
        dst.0[..chunk.len()].copy_from_slice(chunk);
    }

    let mut num_tracks = 0u32;
    let mut num_samples = 0u32;
    let mut sample_rate = 0.0f32;
    let ok = unsafe {
        wt_acl_inspect(
            aligned.as_ptr().cast(),
            &mut num_tracks,
            &mut num_samples,
            &mut sample_rate,
        )
    };
    ensure!(ok && num_tracks > 0 && num_samples > 0 && sample_rate > 0.0, "ACL inspect failed");
    ensure!(
        (num_tracks as usize).saturating_mul(num_samples as usize) <= 4_000_000,
        "ACL decoded pose table too large ({num_tracks} x {num_samples})"
    );

    let mut decoded = vec![DagorPrs::default(); num_tracks as usize * num_samples as usize];
    let ok = unsafe {
        wt_acl_decode_all(
            aligned.as_ptr().cast(),
            num_samples,
            num_tracks,
            decoded.as_mut_ptr(),
        )
    };
    ensure!(ok, "ACL decode failed");

    let mut tracks: HashMap<String, Vec<DagorPrs>> = HashMap::with_capacity(node_num);
    for j in 0..node_num {
        if nn_ofs + (j + 1) * 8 > dump.len() || nt_ofs + (j + 1) * 2 > dump.len() {
            break;
        }
        let str_ofs = read_u64(dump, nn_ofs + j * 8)? as usize;
        let track_id = read_u16(dump, nt_ofs + j * 2)? as usize;
        if track_id >= num_tracks as usize {
            continue;
        }
        let name = read_cstr(dump, str_ofs)?;
        let mut samples = Vec::with_capacity(num_samples as usize);
        for s in 0..num_samples as usize {
            samples.push(decoded[s * num_tracks as usize + track_id]);
        }
        tracks.insert(name, samples);
    }

    let duration_secs = if num_samples > 1 {
        (num_samples - 1) as f32 / sample_rate
    } else {
        0.0
    };

    Ok(AircraftAnim {
        sample_rate,
        num_samples: num_samples as usize,
        duration_secs,
        tracks,
        labels,
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn decode_real_wt_aircraft_anims_and_levels() {
        let game = Path::new(r"D:\WarThunderOffline\0.9.5+\client");
        if !game.is_dir() {
            return;
        }
        let wt = crate::bridge::WarThunder::new(game);
        for (rel, model) in [
            ("aircrafts/usa_p_40e.grp", "p_40e"),
            ("aircrafts/germ_fw_190.grp", "fw_190a_5"),
            ("aircrafts/germ_fw_190.grp", "ta_152h_1"),
            ("aircrafts/germ_bf_109.grp", "bf_109g_6"),
            ("aircrafts/usa_f4u.grp", "f4u_4"),
            ("aircrafts/uk_spitfire.grp", "spitfire_mk9c"),
            ("aircrafts/jp_a6m3.grp", "a6m3"),
        ] {
            let ac = wt.load_aircraft_with_anim(rel, model, 0).expect(model);
            let anim = ac.anim.as_ref().expect("anim present");
            let moving: Vec<&str> = anim
                .tracks
                .keys()
                .filter(|k| anim.node_moves(k))
                .map(|s| s.as_str())
                .collect();
            println!(
                "AIRCRAFT {model}: meshes={} mats={} nodes={} anim_samples={} tracks={} moving={}",
                ac.vehicle.meshes.len(),
                ac.vehicle.materials.len(),
                ac.vehicle.nodes.len(),
                anim.num_samples,
                anim.tracks.len(),
                moving.len(),
            );
            for probe in ["gear_l", "wheel_l", "flap_l", "blister1", "radiator1", "slat_l"] {
                if let (Some(a), Some(b)) = (anim.sample(probe, 0.0), anim.sample(probe, 1.0)) {
                    println!(
                        "  {probe:10}: t=0 p={:?} q={:?} | t=1 p={:?} q={:?}",
                        a.translation, a.rotation, b.translation, b.rotation
                    );
                }
            }
            assert!(!ac.vehicle.meshes.is_empty());
            assert!(anim.num_samples >= 2);
        }

        // Benchmark air-combat level load with TerrainElevation!
        let opts = crate::scene::SceneOptions {
            lod_distance_m: 350.0,
            object_texture_px: 256,
            colormap_mb: 128,
            playable_texel_m: 4.0,
            outer_texel_m: 32.0,
            fine_mesh_m: 16.0,
            coarse_mesh_m: 128.0,
            ground_texture_mb: 128,
            terrain_vertices_k: 600,
        };
        for lvl in ["levels/arcade_ireland.bin", "levels/britain.bin"] {
            let (scene, report, leaves, elev) = wt.load_level_for_flight(lvl, &opts).expect(lvl);
            let elev = elev.expect("terrain elevation");
            println!(
                "LEVEL {lvl}: load={}ms models={} instances={} terrain_tiles={} terrain_tris={} leaf_inst={} center_h={:.1}m water={:?}",
                report.load_ms,
                scene.models.len(),
                scene.instances.len(),
                report.terrain_tiles,
                report.terrain_triangles,
                leaves.instances.len(),
                elev.center_ground_level(),
                elev.water_level,
            );
            assert!(report.terrain_tiles > 0);
        }
    }
}
