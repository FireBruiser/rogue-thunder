//! Static atlas catalogue. One large print per starter, four paintings per other sheet.
//! The art is linked into the client so builds do not rely on a working directory.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    ui::widget::NodeImageMode,
};
use std::collections::HashMap;

struct Sheet {
    png: &'static [u8],
    ids: &'static [&'static str],
}
macro_rules! sheets {
    ($(($file:literal, $models:expr)),* $(,)?) => {
        &[$(Sheet { png: include_bytes!(concat!("../art/", $file, ".png")), ids: $models }),*]
    };
}
// Atlas order is row-major. IDs match the roster, independent of its sort order.
const SHEETS: &[Sheet] = sheets![
    ("us", &["P-36A Hawk"]),
    ("de", &["He 112 B-0"]),
    ("jp", &["Ki-27 otsu"]),
    ("gb", &["Hurricane Mk I/L"]),
    ("ru", &["I-153 M-62"]),
    (
        "air-01",
        &[
            "P-40E Warhawk",
            "P-36C Hawk",
            "F2A-3 Buffalo",
            "P-39N-0 Airacobra"
        ]
    ),
    (
        "air-02",
        &[
            "P-51C-10 Mustang",
            "P-47D-28 Thunderbolt",
            "F4U-4 Corsair",
            "P-51D-30 Mustang"
        ]
    ),
    (
        "air-03",
        &[
            "P-51H-5-NA",
            "F4U-4B Corsair",
            "F8F-1B Bearcat",
            "He 100 D-1"
        ]
    ),
    (
        "air-04",
        &["Bf 109 E-4", "Fw 190 A-5", "Bf 109 F-4", "Bf 109 G-6"]
    ),
    (
        "air-05",
        &["Bf 109 E-1", "Fw 190 D-9", "Bf 109 K-4", "Ta 152 H-1"]
    ),
    (
        "air-06",
        &[
            "Gladiator Mk II",
            "Spitfire Mk Vb",
            "Spitfire Mk Ia",
            "Typhoon Mk Ib/L"
        ]
    ),
    (
        "air-07",
        &[
            "Spitfire F Mk IXc",
            "Tempest Mk V",
            "Spitfire F Mk XIVe",
            "Spitfire F Mk 24"
        ]
    ),
    (
        "air-08",
        &["Spitfire LF Mk IX", "I-16 type 10", "Yak-1B", "La-9"]
    ),
    ("air-09", &["LaGG-3-35", "La-5FN", "Yak-7B", "Yak-3"]),
    (
        "air-10",
        &["La-7", "I-185 (M-71)", "Yak-3U", "Ki-43-I Hayabusa"]
    ),
    (
        "air-11",
        &[
            "A6M3 Zero",
            "Ki-43-II Hayabusa",
            "Ki-44-II hei",
            "A6M2 Zero"
        ]
    ),
    (
        "air-12",
        &["J2M2 Raiden", "Ki-84 ko", "N1K2-J Shiden-Kai", "Ki-84 Hei"]
    ),
];

#[derive(Component, Clone, Copy)]
pub(crate) struct Print(pub &'static str);

#[derive(Resource, Default)]
pub(super) struct Library {
    pages: HashMap<usize, (Handle<Image>, Vec2)>,
    wt_cards: HashMap<&'static str, Option<Handle<Image>>>,
}

pub(crate) fn decode(bytes: &[u8]) -> Image {
    Image::from_buffer(
        bytes,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::linear(),
        RenderAssetUsages::RENDER_WORLD,
    )
    .expect("invalid embedded print")
}

fn region(size: Vec2, slot: usize) -> Rect {
    let half = (size / 2.).floor();
    let origin = half * Vec2::new((slot % 2) as f32, (slot / 2) as f32);
    Rect::from_corners(origin + Vec2::splat(7.), origin + half - Vec2::splat(7.))
}

/// Decode once, when a page or War Thunder DDSx unit card is first displayed.
/// Keep handles across UI rebuilds.
pub(super) fn resolve(
    mut library: ResMut<Library>,
    mut images: ResMut<Assets<Image>>,
    wt: Option<Res<crate::wt_assets::WtProvider>>,
    mut prints: Query<(&Print, &mut ImageNode, Option<&PrintSlice>), Changed<Print>>,
) {
    for (print, mut node, crop) in &mut prints {
        // 1. Static painted atlas sheet (original 53 core aircraft)
        if let Some((index, sheet, slot)) = SHEETS.iter().enumerate().find_map(|(i, s)| {
            s.ids
                .iter()
                .position(|&name| name == print.0)
                .map(|slot| (i, s, slot))
        }) {
            let (image, size) = library.pages.entry(index).or_insert_with(|| {
                let img = decode(sheet.png);
                let size = img.size_f32();
                (images.add(img), size)
            });
            node.image = image.clone();
            let bounds = if sheet.ids.len() > 1 {
                region(*size, slot)
            } else {
                Rect::from_corners(Vec2::ZERO, *size)
            };
            node.rect = Some(if let Some(PrintSlice(top, bottom)) = crop {
                Rect::new(
                    bounds.min.x,
                    bounds.min.y + top * bounds.height(),
                    bounds.max.x,
                    bounds.min.y + bottom * bounds.height(),
                )
            } else {
                bounds
            });
            continue;
        }

        // 2. Authentic War Thunder tech-tree portrait decoded directly from `ui/atlases.vromfs.bin`!
        let wt_handle = library
            .wt_cards
            .entry(print.0)
            .or_insert_with(|| {
                let unit_id = planes::wt_unit_id(print.0)?;
                let prov = wt.as_ref()?;
                let (w, h, rgba) = prov.provider.load_unit_card_rgba(unit_id).ok().flatten()?;
                if w == 0 || h == 0 || rgba.len() != (w * h * 4) as usize {
                    return None;
                }
                let mut img = Image::new(
                    bevy::render::render_resource::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                    bevy::render::render_resource::TextureDimension::D2,
                    rgba,
                    bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
                    RenderAssetUsages::RENDER_WORLD,
                );
                img.sampler = ImageSampler::linear();
                Some(images.add(img))
            })
            .clone();

        if let Some(handle) = wt_handle {
            node.image = handle;
            node.rect = None;
            continue;
        }

        // 3. Clean fallback when running without local War Thunder install
        let fallback_id = if planes::find(print.0).is_some_and(|p| p.nation == "USA") {
            if planes::is_jet(print.0) {
                "P-51H-5-NA"
            } else if print.0.starts_with('F') || print.0.starts_with("SB") || print.0.starts_with("AD") {
                "F4U-4B Corsair"
            } else {
                "P-40E Warhawk"
            }
        } else if planes::find(print.0).is_some_and(|p| p.nation == "Great Britain") {
            if planes::is_jet(print.0) {
                "Spitfire F Mk 24"
            } else if print.0.contains("Tempest") || print.0.contains("Typhoon") || print.0.contains("Fury") {
                "Tempest Mk V"
            } else {
                "Spitfire LF Mk IX"
            }
        } else if planes::find(print.0).is_some_and(|p| p.nation == "Japan") {
            if planes::is_jet(print.0) {
                "Ki-84 Hei"
            } else if print.0.starts_with("A6M") || print.0.starts_with("A7M") || print.0.starts_with("N1K") {
                "N1K2-J Shiden-Kai"
            } else {
                "A6M3 Zero"
            }
        } else if planes::find(print.0).is_some_and(|p| p.nation == "Germany") {
            if planes::is_jet(print.0) {
                "Ta 152 H-1"
            } else if print.0.contains("190") || print.0.contains("152") {
                "Fw 190 D-9"
            } else {
                "Bf 109 G-6"
            }
        } else if planes::is_jet(print.0) || print.0.starts_with("La") {
            "La-9"
        } else if print.0.starts_with("Yak") {
            "Yak-3"
        } else {
            "I-16 type 10"
        };
        if let Some((index, sheet, slot)) = SHEETS.iter().enumerate().find_map(|(i, s)| {
            s.ids
                .iter()
                .position(|&name| name == fallback_id)
                .map(|slot| (i, s, slot))
        }) {
            let (image, size) = library.pages.entry(index).or_insert_with(|| {
                let img = decode(sheet.png);
                let size = img.size_f32();
                (images.add(img), size)
            });
            node.image = image.clone();
            node.rect = Some(region(*size, slot));
        }
    }
}

pub(crate) fn painting(name: &'static str) -> impl Bundle {
    (
        Print(name),
        ImageNode {
            image_mode: NodeImageMode::Stretch,
            ..default()
        },
    )
}

#[derive(Resource)]
pub(crate) struct Stationery {
    pub brush: Handle<Image>,
    pub veil: Handle<Image>,
    cover: Handle<Image>,
    scenes: (Handle<Image>, Vec2),
    pub title: Handle<Image>,
    pub tab: Handle<Image>,
    pub outline: Handle<Image>,
    pub wash: Handle<Image>,
    pub bolt: Handle<Image>,
    pub map: Handle<Image>,
    pub tree: Handle<Image>,
    pub silhouettes: [Handle<Image>; 5],
    pub model: Option<FontSource>,
    pub bold: Option<FontSource>,
}

pub(super) fn load_stationery(
    mut cmd: Commands,
    mut images: ResMut<Assets<Image>>,
    mut fonts: ResMut<Assets<Font>>,
) {
    let mut font = |file: &str| {
        let root = std::env::var_os("WINDIR")?;
        let bytes = std::fs::read(std::path::PathBuf::from(root).join("Fonts").join(file)).ok()?;
        Some(FontSource::Handle(fonts.add(Font::from_bytes(bytes))))
    };
    macro_rules! ink {
        ($name:literal) => {
            images.add(decode(include_bytes!(concat!("../art/", $name, ".png"))))
        };
    }
    let sheet = decode(include_bytes!("../art/scenes.png"));
    let size = sheet.size_f32();
    cmd.insert_resource(Stationery {
        brush: ink!("brush"),
        veil: ink!("veil"),
        cover: ink!("menu-us"),
        scenes: (images.add(sheet), size),
        title: ink!("brand"),
        tab: ink!("tab"),
        outline: ink!("outline"),
        wash: ink!("wash"),
        bolt: ink!("bolt"),
        map: ink!("map"),
        tree: ink!("tree"),
        silhouettes: [
            ink!("hawk"),
            ink!("he112"),
            ink!("ki27"),
            ink!("hurricane"),
            ink!("chaika"),
        ],
        model: font("impact.ttf"),
        bold: font("Dengb.ttf"),
    });
}

impl Stationery {
    pub fn scene(&self, index: usize) -> ImageNode {
        ImageNode {
            rect: Some(region(self.scenes.1, index)),
            ..super::poster::sprite(&self.scenes.0, Color::WHITE)
        }
    }
    pub fn hangar(&self, root: &mut ChildSpawnerCommands, chosen: usize) {
        use super::poster::{at, sprite};
        if chosen == 0 {
            root.spawn((at(0., 0., 100., 100.), sprite(&self.cover, Color::WHITE)));
        } else {
            // Keep the aircraft at the print's aspect ratio and extend just the landscape.
            let name = STARTER_PLANES[chosen];
            root.spawn((at(0., 0., 100., 100.), BackgroundColor(INK)));
            for (y, h, top, bottom) in [(7., 57., 0., 0.76), (64., 36., 0.76, 1.)] {
                root.spawn((at(25., y, 75., h), painting(name), PrintSlice(top, bottom)));
            }
            root.spawn((
                at(25., 7., 75., 11.),
                ImageNode {
                    flip_y: true,
                    ..sprite(&self.wash, Color::WHITE)
                },
            ));
            root.spawn((at(0., 0., 38.5, 100.), sprite(&self.veil, INK)));
        }
    }
}
#[derive(Component)]
pub(super) struct PrintSlice(pub f32, pub f32);
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_aircraft_has_one_decodable_print() {
        let mut ids = std::collections::HashSet::new();
        for page in SHEETS {
            let img = decode(page.png);
            let size = img.size_f32();
            assert!((size.x / size.y - 16. / 9.).abs() < 0.04);
            assert!(matches!(page.ids.len(), 1 | 4));
            for (slot, &id) in page.ids.iter().enumerate() {
                assert!(ids.insert(id) && planes::find(id).is_some(), "{id}");
                assert_eq!(page.ids.len() == 1, STARTER_PLANES.contains(&id), "{id}");
                assert!(region(size, slot).max.cmple(size).all());
            }
        }
        // Every core aircraft has a static atlas print, and every extended aircraft has a WT unit card id.
        for p in planes::PLANES.iter() {
            assert!(
                ids.contains(p.id) || planes::wt_unit_id(p.id).is_some(),
                "aircraft '{}' has neither static sheet nor WT unit card id",
                p.id
            );
        }
    }
}
