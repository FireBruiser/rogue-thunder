//! The campaign chart rasterizes local Natural Earth land, lake and river
//! vectors once. Flight planning is drawn separately in briefing_chart.rs.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Procedural high-craft WWII Europe Theater tactical map image handle.
#[derive(Resource)]
pub struct EuropeMapTexture {
    pub handle: Handle<Image>,
}

pub struct EuropeBriefingPlugin;

impl Plugin for EuropeBriefingPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, generate_europe_map_texture);
    }
}

// ============================================================================
// 1. Europe chart. Source and extraction instructions in tools/prepare_europe.py.
// ============================================================================

const MAP_W: usize = 3640;
const MAP_H: usize = 1960;
const WEST: f32 = -22.;
const NORTH: f32 = 59.6;
pub(crate) const CHART_DEGREES: Vec2 = Vec2::new(52., 28.);

pub(crate) fn chart_uv(lon: f32, lat: f32) -> Vec2 {
    Vec2::new(lon - WEST, NORTH - lat) / CHART_DEGREES
}

fn chart_mask() -> Vec<u8> {
    let mut mask = vec![0; MAP_W * MAP_H];
    let mut crossings = vec![Vec::<f32>::new(); MAP_H];
    let size = Vec2::new(MAP_W as f32, MAP_H as f32);
    for line in include_str!("europe.geo").lines() {
        let mut fields = line.split_ascii_whitespace();
        let layer = fields.next().unwrap();
        let points: Vec<_> = fields
            .map(|p| {
                let (x, y) = p.split_once(',').unwrap();
                chart_uv(x.parse().unwrap(), y.parse().unwrap()) * size
            })
            .collect();
        let mut prev = if layer == "R" {
            points[0]
        } else {
            *points.last().unwrap()
        };
        let mut first = MAP_H;
        let mut last = 0;
        for &p in &points {
            let a = prev;
            prev = p;
            if layer == "R" {
                let steps = (p - a).abs().max_element().ceil() as usize;
                for i in 0..steps {
                    let v = a.lerp(p, i as f32 / steps as f32);
                    if v.cmpge(Vec2::ZERO).all() && v.cmplt(size).all() {
                        mask[v.y as usize * MAP_W + v.x as usize] = 2;
                    }
                }
                continue;
            }
            // Half-open edges at pixel centers. Boundaries may extend off-chart.
            let lo = ((a.y.min(p.y) - 0.5).ceil() as usize).min(MAP_H);
            let hi = ((a.y.max(p.y) - 0.5).ceil() as usize).min(MAP_H);
            first = first.min(lo);
            last = last.max(hi);
            for y in lo..hi {
                crossings[y].push(a.x + (y as f32 + 0.5 - a.y) * (p.x - a.x) / (p.y - a.y));
            }
        }
        for y in first..last {
            let xs = &mut crossings[y];
            xs.sort_unstable_by(f32::total_cmp);
            for pair in xs.chunks_exact(2) {
                let x = |v: f32| ((v - 0.5).ceil() as usize).min(MAP_W);
                let row = y * MAP_W;
                mask[row + x(pair[0])..row + x(pair[1])].fill(u8::from(layer == "L"));
            }
            xs.clear();
        }
    }
    mask
}

fn generate_europe_map_texture(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let mask = chart_mask();
    // A two-pass distance field gives the coast a pale keyline and shallow water.
    let mut coast = vec![64u8; mask.len()];
    for i in MAP_W..mask.len() {
        if i % MAP_W == 0 {
            continue;
        }
        let sea = mask[i] == 0;
        coast[i] = if (mask[i - 1] == 0) != sea || (mask[i - MAP_W] == 0) != sea {
            0
        } else {
            64.min(coast[i - 1].min(coast[i - MAP_W]) + 1)
        };
    }
    for i in (0..mask.len() - MAP_W).rev() {
        if (i + 1) % MAP_W != 0 {
            coast[i] = coast[i].min(coast[i + 1].min(coast[i + MAP_W]) + 1);
        }
    }
    let mut rgba = Vec::with_capacity(mask.len() * 4);
    for (i, &value) in mask.iter().enumerate() {
        let (x, y) = (i % MAP_W, i / MAP_W);
        let d = coast[i] as i16;
        let grain = (((x * 37 ^ y * 17 ^ x * y) & 31) as i16 - 16) / 2;
        // Five-degree graticule at 70 pixels per degree.
        let grid = if (x + 210) % 350 < 2 || (y + 28) % 350 < 2 {
            13
        } else {
            0
        };
        let light = grain + if value == 0 { grid } else { -grid };
        let (r, g, b) = match value {
            2 => (84, 132, 130),
            _ if d <= 2 => (245, 224, 175),
            0 => {
                let shoal = (64 - d) / 3 + if d == 16 || d == 32 { 12 } else { 0 };
                (13 + shoal / 2, 70 + shoal, 81 + shoal)
            }
            _ => (225 - d / 5, 189 - d / 6, 125 - d / 7),
        };
        rgba.extend_from_slice(&[(r + light) as u8, (g + light) as u8, (b + light) as u8, 255]);
    }
    let image = Image::new(
        Extent3d {
            width: MAP_W as u32,
            height: MAP_H as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    let handle = images.add(image);
    commands.insert_resource(EuropeMapTexture { handle });
}
