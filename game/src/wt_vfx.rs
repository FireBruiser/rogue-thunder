//! Direct War Thunder VFX texture unpacker (`content/base/res/fx.dxp.bin`).
//!
//! Decodes authentic War Thunder animated sprite sheets, tracer streaks, muzzle
//! bursts, and volumetric cloud textures on a background thread (zero boot stall!)
//! and uploads GPU-ready HDR/alpha-blended materials consumed by `vfx.rs`,
//! `combat.rs`, `death_replay.rs`, and `wt_weather.rs`:
//! - `explosion_big_8x8_a_tex_a` (multi-stage fireball + smoke flipbook)
//! - `fires_flames_big_6x6_ab_tex_a` (roaring aircraft fuel fire flipbook)
//! - `smoke_soft_loop_6x6_a_tex_a` (dense dark oil/damage smoke plumes)
//! - `smoke_light_6x6_ab_tex_a` (coolant/radiator white-gray vapor leak & cannon smoke)
//! - `misc_expl_glow_a` (intense HDR blast shockwave glow)
//! - `explosion_small_hit_8x4_b_tex_a` (bullet hit flak/spark bursts)
//! - `muzzle_flash_a_tex_a` & `muzzle_flash_front_a_tex_a` (3D gun muzzle bursts)
//! - `tracer_tail` & `tracer_head_0` / `tracer_head_1` (luminous WT gun/cannon tracers & sparks)
//! - `water_hit_foam_fall_8x7_a_tex_a` (ocean impact water spray plumes)
//! - `smoke_round_soft_tex_a`, `smoke_soft_8x8_a_tex_a`, `strata_clouds_simple` (volumetric clouds & contrails)

use std::sync::{Arc, Mutex, mpsc};

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use wt_unpack::bridge::WarThunder;
use wt_unpack::texlib::Rgba;

use crate::wt_assets::WtProvider;

struct RawSpriteFrame {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

struct PreparedWtVfx {
    explosion_frames: Vec<RawSpriteFrame>,
    fire_frames: Vec<RawSpriteFrame>,
    smoke_dark_frames: Vec<RawSpriteFrame>,
    smoke_light_frames: Vec<RawSpriteFrame>,
    hit_frames: Vec<RawSpriteFrame>,
    water_frames: Vec<RawSpriteFrame>,
    cloud_frames: Vec<RawSpriteFrame>,
    strata_cloud: Option<RawSpriteFrame>,
    expl_glow: Option<RawSpriteFrame>,
    muzzle_flash: Option<RawSpriteFrame>,
    muzzle_front: Option<RawSpriteFrame>,
    tracer_tail: Option<RawSpriteFrame>,
    tracer_head: Option<RawSpriteFrame>,
    vapor_puff: Option<RawSpriteFrame>,
    loaded_sources: usize,
}

/// GPU-ready War Thunder VFX, tracer, and volumetric cloud materials.
#[derive(Resource, Default)]
pub struct WtVfxLibrary {
    pub ready: bool,
    pub explosion_mats: Vec<Handle<StandardMaterial>>,
    pub fire_mats: Vec<Handle<StandardMaterial>>,
    pub smoke_dark_mats: Vec<Handle<StandardMaterial>>,
    pub smoke_light_mats: Vec<Handle<StandardMaterial>>,
    pub hit_mats: Vec<Handle<StandardMaterial>>,
    pub water_mats: Vec<Handle<StandardMaterial>>,
    /// Sunlit upper cumulus puffs (`smoke_soft_8x8_a_tex_a` / `smoke_round_soft_tex_a`).
    pub cloud_sunlit_mats: Vec<Handle<StandardMaterial>>,
    /// Cooler shadowed lower cumulus base puffs.
    pub cloud_shade_mats: Vec<Handle<StandardMaterial>>,
    /// High-altitude cirrus/stratus cloud ceiling (`strata_clouds_simple`).
    pub strata_cloud_mat: Option<Handle<StandardMaterial>>,
    pub expl_glow_mat: Option<Handle<StandardMaterial>>,
    pub muzzle_flash_mat: Option<Handle<StandardMaterial>>,
    pub muzzle_front_mat: Option<Handle<StandardMaterial>>,
    /// Authentic WT textured HDR player & enemy tracer streak materials (`tracer_tail`).
    pub player_tracer_mat: Option<Handle<StandardMaterial>>,
    pub player_cannon_tracer_mat: Option<Handle<StandardMaterial>>,
    pub enemy_tracer_mat: Option<Handle<StandardMaterial>>,
    /// Luminous spark / tracer head sprite (`tracer_head_0`).
    pub spark_streak_mat: Option<Handle<StandardMaterial>>,
    pub vapor_mat: Option<Handle<StandardMaterial>>,
}

#[derive(Resource)]
struct WtVfxReceiver(Mutex<mpsc::Receiver<PreparedWtVfx>>);

pub struct WtVfxPlugin;

impl Plugin for WtVfxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WtVfxLibrary>();
        if let Some(wt) = app.world().get_resource::<WtProvider>().cloned() {
            let (tx, rx) = mpsc::channel::<PreparedWtVfx>();
            let provider = wt.provider;
            std::thread::Builder::new()
                .name("wt-vfx-loader".into())
                .spawn(move || {
                    let prepared = unpack_wt_vfx_sheets(&provider);
                    let _ = tx.send(prepared);
                })
                .expect("spawn wt-vfx-loader thread");
            app.insert_resource(WtVfxReceiver(Mutex::new(rx)))
                .add_systems(PreUpdate, poll_wt_vfx_library)
                .add_systems(Update, poll_wt_vfx_library);
        }
    }
}

/// Extracts `sample_count` evenly spaced cells from a `(cols x rows)` sprite sheet,
/// guaranteeing clean transparent edges (never opaque black squares!).
fn slice_flipbook(
    sheet: &Rgba,
    cols: usize,
    rows: usize,
    sample_count: usize,
    additive: bool,
) -> Vec<RawSpriteFrame> {
    let sw = sheet.width as usize;
    let sh = sheet.height as usize;
    if cols == 0 || rows == 0 || sw < cols || sh < rows {
        return Vec::new();
    }
    let cw = sw / cols;
    let ch = sh / rows;
    let total = cols * rows;
    let count = sample_count.min(total).max(1);
    let mut frames = Vec::with_capacity(count);

    for i in 0..count {
        let cell_idx = if count == 1 {
            0
        } else {
            (i * (total - 1)) / (count - 1)
        };
        let cx = cell_idx % cols;
        let cy = cell_idx / cols;
        let x0 = cx * cw;
        let y0 = cy * ch;

        let mut rgba = vec![0u8; cw * ch * 4];
        for y in 0..ch {
            let src_row = ((y0 + y) * sw + x0) * 4;
            let dst_row = y * cw * 4;
            rgba[dst_row..dst_row + cw * 4]
                .copy_from_slice(&sheet.rgba[src_row..src_row + cw * 4]);
        }
        clean_sprite_alpha(&mut rgba, cw, ch, additive, true);
        frames.push(RawSpriteFrame {
            width: cw as u32,
            height: ch as u32,
            rgba,
        });
    }
    frames
}

/// Ensures every unpacked WT FX sprite has clean feathered transparent borders so
/// billboard quads NEVER display visible square corners!
fn clean_sprite_alpha(rgba: &mut [u8], w: usize, h: usize, additive: bool, radial_mask: bool) {
    if w == 0 || h == 0 {
        return;
    }
    let corner_alphas = [
        rgba[3],
        rgba[(w - 1) * 4 + 3],
        rgba[((h - 1) * w) * 4 + 3],
        rgba[((h - 1) * w + (w - 1)) * 4 + 3],
    ];
    let has_native_alpha = corner_alphas.iter().any(|&a| a < 220);
    let inv_w = 1.0 / (w as f32);
    let inv_h = 1.0 / (h as f32);

    for y in 0..h {
        let dy = ((y as f32 + 0.5) * inv_h - 0.5) * 2.0;
        for x in 0..w {
            let dx = ((x as f32 + 0.5) * inv_w - 0.5) * 2.0;
            let edge_fade = if radial_mask {
                let r = (dx * dx + dy * dy).sqrt();
                ((1.0 - r) / 0.16).clamp(0.0, 1.0)
            } else {
                let fx = ((1.0 - dx.abs()) / 0.08).clamp(0.0, 1.0);
                let fy = ((1.0 - dy.abs()) / 0.08).clamp(0.0, 1.0);
                fx * fy
            };
            let idx = (y * w + x) * 4;
            let cr = rgba[idx] as f32;
            let cg = rgba[idx + 1] as f32;
            let cb = rgba[idx + 2] as f32;
            let max_c = cr.max(cg).max(cb);

            if additive {
                let lum = max_c / 255.0;
                let a = if has_native_alpha {
                    (rgba[idx + 3] as f32 / 255.0) * edge_fade
                } else {
                    lum.powf(0.85) * edge_fade
                };
                if max_c < 8.0 || a < 0.008 {
                    rgba[idx] = 0;
                    rgba[idx + 1] = 0;
                    rgba[idx + 2] = 0;
                    rgba[idx + 3] = 0;
                } else {
                    rgba[idx] = (cr * edge_fade).clamp(0.0, 255.0) as u8;
                    rgba[idx + 1] = (cg * edge_fade).clamp(0.0, 255.0) as u8;
                    rgba[idx + 2] = (cb * edge_fade).clamp(0.0, 255.0) as u8;
                    rgba[idx + 3] = (a * 255.0).clamp(0.0, 255.0) as u8;
                }
            } else if has_native_alpha {
                let a = (rgba[idx + 3] as f32 / 255.0) * edge_fade;
                rgba[idx + 3] = (a * 255.0).clamp(0.0, 255.0) as u8;
            } else {
                let lum = (0.299 * cr + 0.587 * cg + 0.114 * cb) / 255.0;
                let a = (lum * edge_fade).clamp(0.0, 1.0);
                rgba[idx + 3] = (a * 255.0).clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// Converts War Thunder cloud puffs (`smoke_soft_8x8` / `strata_clouds_simple`) into bright
/// white soft-feathered volumetric cloud RGBA so sunlit/shadow tinting reads naturally!
fn prepare_cloud_rgba(rgba: &mut [u8], w: usize, h: usize, radial_mask: bool) {
    if w == 0 || h == 0 {
        return;
    }
    let corner_alphas = [
        rgba[3],
        rgba[(w - 1) * 4 + 3],
        rgba[((h - 1) * w) * 4 + 3],
        rgba[((h - 1) * w + (w - 1)) * 4 + 3],
    ];
    let has_native_alpha = corner_alphas.iter().any(|&a| a < 220);
    let inv_w = 1.0 / (w as f32);
    let inv_h = 1.0 / (h as f32);

    for y in 0..h {
        let dy = ((y as f32 + 0.5) * inv_h - 0.5) * 2.0;
        for x in 0..w {
            let dx = ((x as f32 + 0.5) * inv_w - 0.5) * 2.0;
            let idx = (y * w + x) * 4;
            let cr = rgba[idx] as f32 / 255.0;
            let cg = rgba[idx + 1] as f32 / 255.0;
            let cb = rgba[idx + 2] as f32 / 255.0;
            let lum = (0.299 * cr + 0.587 * cg + 0.114 * cb).clamp(0.0, 1.0);
            let native_a = rgba[idx + 3] as f32 / 255.0;

            let mask = if radial_mask {
                let r = (dx * dx + dy * dy).sqrt();
                let f = ((0.96 - r) / 0.34).clamp(0.0, 1.0);
                f * f * (3.0 - 2.0 * f)
            } else {
                1.0
            };

            let raw_a = if has_native_alpha { native_a } else { lum };
            let alpha = (raw_a.powf(0.85) * mask).clamp(0.0, 1.0);

            // Subtle vertical cloud self-shading: warm sunlit upper billow, cool pale base!
            let top_shade = (0.86 + 0.14 * (-dy * 0.5 + 0.5)).clamp(0.78, 1.0);
            let detail = (0.88 + 0.12 * lum).clamp(0.82, 1.0);
            let v = (top_shade * detail * 255.0).clamp(0.0, 255.0) as u8;
            rgba[idx] = v;
            rgba[idx + 1] = v;
            rgba[idx + 2] = (v as f32 * 1.02).min(255.0) as u8;
            rgba[idx + 3] = (alpha * 255.0).clamp(0.0, 255.0) as u8;
        }
    }
}

fn unpack_wt_vfx_sheets(provider: &Arc<WarThunder>) -> PreparedWtVfx {
    let mut loaded_sources = 0usize;
    let mut get = |name: &str, max_side: u32| -> Option<Rgba> {
        match provider.decode_texture(name, max_side) {
            Ok(Some(img)) => {
                loaded_sources += 1;
                Some(img)
            }
            _ => None,
        }
    };

    let explosion_frames = get("explosion_big_8x8_a_tex_a", 512)
        .or_else(|| get("explosion_medium_8x8_a_tex_a", 512))
        .map(|s| slice_flipbook(&s, 8, 8, 10, true))
        .unwrap_or_default();

    let fire_frames = get("fires_flames_big_6x6_ab_tex_a", 512)
        .or_else(|| get("fires_flames_med_6x6_ab_tex_a", 512))
        .map(|s| slice_flipbook(&s, 6, 6, 8, true))
        .unwrap_or_default();

    let smoke_dark_frames = get("smoke_soft_loop_6x6_a_tex_a", 512)
        .or_else(|| get("smoke_soft_8x8_a_tex_a", 512))
        .map(|s| slice_flipbook(&s, 6, 6, 6, false))
        .unwrap_or_default();

    let smoke_light_frames = get("smoke_light_6x6_ab_tex_a", 512)
        .map(|s| slice_flipbook(&s, 6, 6, 6, false))
        .unwrap_or_default();

    let hit_frames = get("explosion_small_hit_8x4_b_tex_a", 512)
        .map(|s| slice_flipbook(&s, 8, 4, 6, true))
        .unwrap_or_default();

    let water_frames = get("water_hit_foam_fall_8x7_a_tex_a", 512)
        .map(|s| slice_flipbook(&s, 8, 7, 5, false))
        .unwrap_or_default();

    // Volumetric cumulus puff variants from WT `smoke_soft_8x8_a_tex_a`!
    let cloud_frames = get("smoke_soft_8x8_a_tex_a", 512)
        .map(|s| {
            let sw = s.width as usize;
            let sh = s.height as usize;
            let cw = sw / 8;
            let ch = sh / 8;
            let mut out = Vec::new();
            for cell in [2usize, 9, 18, 27, 36, 45] {
                let cx = cell % 8;
                let cy = cell / 8;
                let mut rgba = vec![0u8; cw * ch * 4];
                for y in 0..ch {
                    let sr = ((cy * ch + y) * sw + cx * cw) * 4;
                    let dr = y * cw * 4;
                    rgba[dr..dr + cw * 4].copy_from_slice(&s.rgba[sr..sr + cw * 4]);
                }
                prepare_cloud_rgba(&mut rgba, cw, ch, true);
                out.push(RawSpriteFrame {
                    width: cw as u32,
                    height: ch as u32,
                    rgba,
                });
            }
            out
        })
        .unwrap_or_default();

    let strata_cloud = get("strata_clouds_simple", 512).map(|mut s| {
        prepare_cloud_rgba(&mut s.rgba, s.width as usize, s.height as usize, false);
        RawSpriteFrame {
            width: s.width,
            height: s.height,
            rgba: s.rgba,
        }
    });

    let expl_glow = get("misc_expl_glow_a", 256).map(|mut s| {
        clean_sprite_alpha(&mut s.rgba, s.width as usize, s.height as usize, true, true);
        RawSpriteFrame {
            width: s.width,
            height: s.height,
            rgba: s.rgba,
        }
    });

    let muzzle_flash = get("muzzle_flash_a_tex_a", 256).map(|mut s| {
        clean_sprite_alpha(&mut s.rgba, s.width as usize, s.height as usize, true, true);
        RawSpriteFrame {
            width: s.width,
            height: s.height,
            rgba: s.rgba,
        }
    });

    let muzzle_front = get("muzzle_flash_front_a_tex_a", 256).map(|mut s| {
        clean_sprite_alpha(&mut s.rgba, s.width as usize, s.height as usize, true, true);
        RawSpriteFrame {
            width: s.width,
            height: s.height,
            rgba: s.rgba,
        }
    });

    let tracer_tail = get("tracer_tail", 256).map(|mut s| {
        clean_sprite_alpha(&mut s.rgba, s.width as usize, s.height as usize, true, false);
        RawSpriteFrame {
            width: s.width,
            height: s.height,
            rgba: s.rgba,
        }
    });

    let tracer_head = get("tracer_head_0", 256)
        .or_else(|| get("tracer_head_1", 256))
        .map(|mut s| {
            clean_sprite_alpha(&mut s.rgba, s.width as usize, s.height as usize, true, true);
            RawSpriteFrame {
                width: s.width,
                height: s.height,
                rgba: s.rgba,
            }
        });

    let vapor_puff = get("smoke_round_soft_tex_a", 256).map(|mut s| {
        clean_sprite_alpha(&mut s.rgba, s.width as usize, s.height as usize, false, true);
        RawSpriteFrame {
            width: s.width,
            height: s.height,
            rgba: s.rgba,
        }
    });

    PreparedWtVfx {
        explosion_frames,
        fire_frames,
        smoke_dark_frames,
        smoke_light_frames,
        hit_frames,
        water_frames,
        cloud_frames,
        strata_cloud,
        expl_glow,
        muzzle_flash,
        muzzle_front,
        tracer_tail,
        tracer_head,
        vapor_puff,
        loaded_sources,
    }
}

fn upload_fx_image(frame: RawSpriteFrame, repeat: bool, images: &mut Assets<Image>) -> Handle<Image> {
    let mut img = Image::new(
        Extent3d {
            width: frame.width,
            height: frame.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        frame.rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    let addr = if repeat {
        ImageAddressMode::Repeat
    } else {
        ImageAddressMode::ClampToEdge
    };
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: addr,
        address_mode_v: addr,
        ..ImageSamplerDescriptor::linear()
    });
    images.add(img)
}

fn upload_fx_material(
    frame: RawSpriteFrame,
    tint: Color,
    emissive: LinearRgba,
    additive: bool,
    images: &mut Assets<Image>,
    materials: &mut Assets<StandardMaterial>,
) -> Handle<StandardMaterial> {
    let tex = upload_fx_image(frame, false, images);
    materials.add(StandardMaterial {
        base_color: tint,
        base_color_texture: Some(tex),
        emissive,
        unlit: true,
        double_sided: true,
        cull_mode: None,
        alpha_mode: if additive {
            AlphaMode::Add
        } else {
            AlphaMode::Blend
        },
        ..default()
    })
}

fn poll_wt_vfx_library(
    rx: Option<Res<WtVfxReceiver>>,
    mut lib: ResMut<WtVfxLibrary>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if lib.ready {
        return;
    }
    let Some(rx) = rx else {
        return;
    };
    let Ok(guard) = rx.0.lock() else {
        return;
    };
    let Ok(prep) = guard.try_recv() else {
        return;
    };

    lib.explosion_mats = prep
        .explosion_frames
        .into_iter()
        .map(|f| {
            upload_fx_material(
                f,
                Color::srgba(1.0, 0.72, 0.34, 0.96),
                LinearRgba::rgb(4.8, 2.1, 0.45),
                true,
                &mut images,
                &mut materials,
            )
        })
        .collect();

    lib.fire_mats = prep
        .fire_frames
        .into_iter()
        .map(|f| {
            upload_fx_material(
                f,
                Color::srgba(1.0, 0.62, 0.22, 0.94),
                LinearRgba::rgb(4.4, 1.6, 0.28),
                true,
                &mut images,
                &mut materials,
            )
        })
        .collect();

    lib.smoke_dark_mats = prep
        .smoke_dark_frames
        .into_iter()
        .map(|f| {
            upload_fx_material(
                f,
                Color::srgba(0.16, 0.16, 0.18, 0.78),
                LinearRgba::BLACK,
                false,
                &mut images,
                &mut materials,
            )
        })
        .collect();

    lib.smoke_light_mats = prep
        .smoke_light_frames
        .into_iter()
        .map(|f| {
            upload_fx_material(
                f,
                Color::srgba(0.84, 0.86, 0.90, 0.52),
                LinearRgba::BLACK,
                false,
                &mut images,
                &mut materials,
            )
        })
        .collect();

    lib.hit_mats = prep
        .hit_frames
        .into_iter()
        .map(|f| {
            upload_fx_material(
                f,
                Color::srgba(1.0, 0.88, 0.52, 0.95),
                LinearRgba::rgb(5.4, 3.3, 0.95),
                true,
                &mut images,
                &mut materials,
            )
        })
        .collect();

    lib.water_mats = prep
        .water_frames
        .into_iter()
        .map(|f| {
            upload_fx_material(
                f,
                Color::srgba(0.92, 0.96, 1.0, 0.82),
                LinearRgba::BLACK,
                false,
                &mut images,
                &mut materials,
            )
        })
        .collect();

    // Upload volumetric cloud puff materials (both sunlit upper billows & cool shaded cloud bases!)
    for f in prep.cloud_frames {
        let tex = upload_fx_image(f, false, &mut images);
        lib.cloud_sunlit_mats.push(materials.add(StandardMaterial {
            base_color: Color::srgba(0.98, 0.96, 0.93, 0.68),
            base_color_texture: Some(tex.clone()),
            unlit: true,
            double_sided: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Blend,
            ..default()
        }));
        lib.cloud_shade_mats.push(materials.add(StandardMaterial {
            base_color: Color::srgba(0.64, 0.70, 0.78, 0.64),
            base_color_texture: Some(tex),
            unlit: true,
            double_sided: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Blend,
            ..default()
        }));
    }

    lib.strata_cloud_mat = prep.strata_cloud.map(|f| {
        let tex = upload_fx_image(f, true, &mut images);
        materials.add(StandardMaterial {
            base_color: Color::srgba(0.94, 0.96, 1.0, 0.34),
            base_color_texture: Some(tex),
            unlit: true,
            double_sided: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Blend,
            ..default()
        })
    });

    lib.expl_glow_mat = prep.expl_glow.map(|f| {
        upload_fx_material(
            f,
            Color::srgba(1.0, 0.86, 0.48, 0.96),
            LinearRgba::rgb(6.8, 3.8, 1.0),
            true,
            &mut images,
            &mut materials,
        )
    });

    lib.muzzle_flash_mat = prep.muzzle_flash.map(|f| {
        upload_fx_material(
            f,
            Color::srgba(1.0, 0.90, 0.55, 0.95),
            LinearRgba::rgb(7.5, 4.4, 1.2),
            true,
            &mut images,
            &mut materials,
        )
    });

    lib.muzzle_front_mat = prep.muzzle_front.map(|f| {
        upload_fx_material(
            f,
            Color::srgba(1.0, 0.92, 0.62, 0.95),
            LinearRgba::rgb(8.0, 5.0, 1.4),
            true,
            &mut images,
            &mut materials,
        )
    });

    if let Some(f) = prep.tracer_tail {
        let tex = upload_fx_image(f, false, &mut images);
        lib.player_tracer_mat = Some(materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.95, 0.62, 0.96),
            base_color_texture: Some(tex.clone()),
            emissive: LinearRgba::rgb(7.5, 5.4, 1.6),
            unlit: true,
            double_sided: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Add,
            ..default()
        }));
        lib.player_cannon_tracer_mat = Some(materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.82, 0.36, 0.98),
            base_color_texture: Some(tex.clone()),
            emissive: LinearRgba::rgb(9.5, 4.8, 1.0),
            unlit: true,
            double_sided: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Add,
            ..default()
        }));
        lib.enemy_tracer_mat = Some(materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.42, 0.22, 0.96),
            base_color_texture: Some(tex),
            emissive: LinearRgba::rgb(8.5, 1.8, 0.45),
            unlit: true,
            double_sided: true,
            cull_mode: None,
            alpha_mode: AlphaMode::Add,
            ..default()
        }));
    }

    lib.spark_streak_mat = prep.tracer_head.map(|f| {
        upload_fx_material(
            f,
            Color::srgba(1.0, 0.90, 0.50, 0.98),
            LinearRgba::rgb(8.2, 5.0, 1.3),
            true,
            &mut images,
            &mut materials,
        )
    });

    lib.vapor_mat = prep.vapor_puff.map(|f| {
        upload_fx_material(
            f,
            Color::srgba(0.95, 0.97, 1.0, 0.42),
            LinearRgba::BLACK,
            false,
            &mut images,
            &mut materials,
        )
    });

    lib.ready = true;
    info!(
        "Loaded War Thunder FX & cloud sprites from fx.dxp.bin ({} sheets: {} expl, {} fire, {} dark smoke, {} light smoke, {} hit, {} splash, {} cloud puffs, tracer={}).",
        prep.loaded_sources,
        lib.explosion_mats.len(),
        lib.fire_mats.len(),
        lib.smoke_dark_mats.len(),
        lib.smoke_light_mats.len(),
        lib.hit_mats.len(),
        lib.water_mats.len(),
        lib.cloud_sunlit_mats.len(),
        lib.player_tracer_mat.is_some(),
    );
}
