//! Starters have full-page prints. Other propeller aircraft have individual atlas cells.
//! The art is linked into the client so builds do not rely on a working directory.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    ui::widget::NodeImageMode,
};
use std::{collections::HashMap, sync::LazyLock};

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
#[rustfmt::skip]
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
    // Extended propeller aircraft, one line per row of the painting.
    ("prop-usa-01", &[
        "P-26A-34 M2", "P-26A-33", "P-26B-35",
        "P-400", "P-38E", "P-38G-1",
        "P-39Q-5", "P-63A-5", "P-63A-10",
    ]),
    ("prop-usa-02", &[
        "P-63C-5", "P-38J-15", "P-38L-5-LO",
        "F-82E", "P-36G", "P-40F-10",
        "P-51", "P-51D-5", "P-47D-22-RE",
    ]),
    ("prop-usa-03", &[
        "P-47D-25", "P-47N-15", "BF2C-1",
        "F3F-2", "F2A-1", "F4F-3",
        "F4F-4", "F6F-5", "F4U-1A",
    ]),
    ("prop-usa-04", &[
        "F4U-1A (USMC)", "F4U-1D", "F8F-1",
        "F6F-5N", "F4U-1C", "F7F-1",
        "OS2U-1", "OS2U-3", "SB2U-2",
    ]),
    ("prop-usa-05", &[
        "SB2U-3", "TBF-1C", "SBD-3",
        "A-36", "A-20G-25", "SB2C-1C",
        "SB2C-4", "PBJ-1J", "PBJ-1H",
    ]),
    ("prop-usa-06", &[
        "P-61C-1", "A-26B-10", "A-26B-50",
        "AD-2", "AD-4", "AM-1",
        "TBD-1", "B-18A", "PBY-5 Catalina",
    ]),
    ("prop-usa-07", &[
        "PBY-5A Catalina", "PBM-1 Mariner",
        "B-34", "B-25J-1",
        "B-25J-20", "B-26B",
    ]),
    ("prop-usa-08", &[
        "B-17E", "B-17E/L",
        "PB4Y-2", "B-17G-60-VE",
        "B-24D-25-CO", "B-29A-BN",
    ]),
    ("prop-ger-01", &[
        "Bf 109 B-1", "Bf 109 C-1", "Bf 109 E-3",
        "Bf 109 F-1", "Bf 109 F-2", "Bf 109 F-4/trop",
        "Bf 109 G-2/trop", "Bf 109 G-14", "Bf 109 G-10",
    ]),
    ("prop-ger-02", &[
        "He 51 A-1", "He 51 B-1", "He 51 C-1",
        "He 51 C-1/L", "He 112 V-5", "He 112 A-0",
        "C-3604", "Fw 190 A-1", "Fw 190 A-4",
    ]),
    ("prop-ger-03", &[
        "Fw 190 A-5/U2", "Fw 190 A-5/U12", "Fw 190 A-8",
        "Fw 190 D-12", "Ta 152 C-3", "Do 17 Z-7",
        "Do 217 J-1", "Do 217 J-2", "Ju 88 C-6",
    ]),
    ("prop-ger-04", &[
        "Do 217 N-1", "Do 217 N-2", "Bf 110 C-7",
        "Bf 110 F-2", "Bf 110 G-2", "Bf 110 G-4",
        "Me 410 A-1/U2", "Me 410 B-1/U2", "Me 410 B-6/R3",
    ]),
    ("prop-ger-05", &[
        "Hs 123 A-1", "Ju 87 B-2", "Ju 87 R-2",
        "Ju 87 G-1", "Ju 87 G-2", "Hs 129 B-3",
        "Hs 129 B-2", "Ju 87 D-3", "Ju 87 D-5",
    ]),
    ("prop-ger-06", &[
        "Me 210 A-1", "Me 410 A-1/U4", "Me 410 B-2/U4",
        "Me 410 A-1", "Me 410 B-1", "Do 335 A-1",
        "Do 335 A-0", "Fw 190 F-8", "Do 17 E-1",
    ]),
    ("prop-ger-07", &[
        "Do 17 Z-2", "He 115 C-1",
        "BV 138 C-1", "He 111 H-3",
        "Fw 200 C-1", "Ju 88 A-1",
    ]),
    ("prop-ger-08", &[
        "Ju 88 A-4", "He 111 H-6",
        "He 111 H-16", "Me 264",
    ]),
    ("prop-ger-09", &[
        "Do 217 E-2", "Do 217 E-4",
        "Do 217 K-1", "Do 217 M-1",
        "Ju 188 A-2", "He 177 A-5",
    ]),
    ("prop-gbr-01", &[
        "Fury Mk I", "Fury Mk II", "Hurricane Mk IIB/Trop",
        "Typhoon Mk Ia", "Tempest Mk II", "Gladiator Mk II (Early)",
        "Gladiator Mk II (Silver)", "Spitfire Mk IIa", "Spitfire Mk IIb",
    ]),
    ("prop-gbr-02", &[
        "Spitfire Mk Vb (Std)", "Spitfire F Mk XVI", "Spitfire Mk Vc/trop",
        "Spitfire Mk Vc", "Spitfire F Mk XVIIIe", "Spitfire F Mk 22",
        "Nimrod Mk I", "Nimrod Mk II", "Sea Gladiator Mk I",
    ]),
    ("prop-gbr-03", &[
        "Sea Hurricane Mk IB", "Sea Hurricane Mk IC", "Firebrand TF Mk IV",
        "Firefly F Mk I", "Firefly FR Mk V", "Seafire LF Mk.III",
        "Seafire F Mk XVII", "Seafire FR 47", "Sea Fury FB 11",
    ]),
    ("prop-gbr-04", &[
        "Chesapeake Mk I", "Blenheim Mk IV", "Beaufort Mk VIII",
        "Fulmar Mk.II", "Hurricane Mk IV", "Beaufighter Mk VIc",
        "Beaufighter Mk X", "Beaufighter Mk 21", "Tempest Mk V (Vickers P)",
    ]),
    ("prop-gbr-05", &[
        "Mosquito FB Mk VI", "Mosquito FB Mk XVIII", "Mosquito NF.Mk.II",
        "Mosquito TR.Mk.33", "Brigand B 1", "Whirlwind Mk I",
        "Welkin F.Mk.I", "Hornet Mk.III", "Swordfish Mk I",
    ]),
    ("prop-gbr-06", &[
        "Hampden Mk I", "Hampden TB Mk I",
        "Sunderland Mk IIIa", "Sunderland Mk V",
        "Wellington Mk Ic", "Wellington Mk Ic/L",
    ]),
    ("prop-gbr-07", &[
        "Wellington Mk III", "Wellington Mk X",
        "Halifax B Mk IIIa", "Stirling B Mk I",
        "Stirling B Mk III", "Lancaster B Mk I",
    ]),
    ("prop-gbr-08", &[
        "Lancaster B Mk III", "Lincoln B Mk II",
        "Shackleton MR.Mk.2", "Washington B.Mk.I",
    ]),
    ("prop-jpn-01", &[
        "F1M2", "A5M4", "A6M2-N",
        "N1K1", "A6M2 mod. 11", "A6M3 mod. 22",
        "A6M3 mod. 22Ko", "A6M5", "A6M5 Otsu",
    ]),
    ("prop-jpn-02", &[
        "A6M5 Hei", "A7M2", "N1K1-Ja",
        "N1K2-Ja", "Ki-10-I", "Ki-10-II",
        "Ki-10-I C", "Ki-10-II C", "Ki-44-I",
    ]),
    ("prop-jpn-03", &[
        "Ki-61-I Ko", "Ki-61-I Otsu", "Ki-43-III Otsu",
        "Ki-61-I Tei", "Ki-61-II Otsu Kai", "Ki-100",
        "Ki-61-I Hei", "Ki-84 Otsu", "Ki-45 Tei",
    ]),
    ("prop-jpn-04", &[
        "Ki-45 Otsu", "Ki-45 Ko", "Ki-45 Hei",
        "Ki-109", "J1N1", "Ki-102 Otsu",
        "Ki-108 Kai", "J5N1", "J7W1",
    ]),
    ("prop-jpn-05", &[
        "J2M3", "J2M5", "Ki-83",
        "B5N2", "D3A1", "B6N1 Model 11",
        "B6N2 Model 12", "B6N2a Model 12Ko", "D4Y1",
    ]),
    ("prop-jpn-06", &[
        "D4Y2", "D4Y3 Ko",
        "Firefly F Mk I (TH)", "P1Y1 mod. 11",
        "B7A2", "Ki-93-I Ko",
    ]),
    ("prop-jpn-07", &[
        "B-33 (ID)", "Ki-32",
        "Ki-21-Ia", "H6K4",
        "G4M1", "H8K2",
    ]),
    ("prop-jpn-08", &[
        "Ki-49-I", "Ki-49-IIa",
        "Ki-49-IIb", "Ki-49-IIb/L",
    ]),
    ("prop-jpn-09", &[
        "G5N1", "Ki-67-I Ko",
        "Ki-67-I Otsu", "G8N1",
    ]),
    ("prop-ussr-01", &[
        "Yak-1 (19)", "Yak-9", "Yak-9B",
        "Yak-9T", "Yak-9K", "Yak-9U",
        "Yak-3P", "Yak-9P", "Yak-9UT",
    ]),
    ("prop-ussr-02", &[
        "I-16 type 5", "MiG-3-15", "I-16 type 18",
        "I-16 type 24", "MiG-3-15 (BK)", "MiG-3-34",
        "I-16 type 27", "I-185 (M-82)", "I-225",
    ]),
    ("prop-ussr-03", &[
        "I-15 WR", "I-15 M-22", "I-15 M-25",
        "I-15bis", "LaGG-3-8", "LaGG-3-11",
        "LaGG-3-66", "La-5", "La-5F",
    ]),
    ("prop-ussr-04", &[
        "La-7B-20", "Po-2", "Po-2 Night Witch",
        "BB-1", "Su-2 MV-5", "Su-2 TSS-1",
        "Su-2 (M-82)", "Pe-3 (e)", "Pe-3",
    ]),
    ("prop-ussr-05", &[
        "Yak-2 KABB", "IL-2 (1941)", "IL-2 (1942)",
        "IL-2-37", "Pe-3bis", "IL-2M (1943)",
        "IL-2M type 3", "Su-6 (M-71F)", "Su-6 (AM-42)",
    ]),
    ("prop-ussr-06", &[
        "IL-10", "IL-10 (1946)", "SB 2M-100A",
        "SB 2M-103", "Yak-4", "Ar-2",
        "SB 2M-103U MV-3", "SB 2M-105", "SB 2M-103U",
    ]),
    ("prop-ussr-07", &[
        "SB 2M-103 MV-3", "DB-3B", "IL-4",
        "Pe-2-1", "Pe-2-31", "Pe-2-83",
        "Yer-2 (M-105)", "Yer-2 (M-105R) LU", "Yer-2 (M-105) TAT",
    ]),
    ("prop-ussr-08", &[
        "Yer-2 (M-105R) TAT", "Pe-2-110",
        "Pe-2-359", "Pe-8",
        "Yer-2 (ACh-30B) (e)", "Yer-2 (ACh-30B) (l)",
    ]),
    ("prop-ussr-09", &[
        "Tu-2S (7)", "Tu-2S (1)",
        "Tu-2S (8)", "Tu-4",
    ]),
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

fn grid(count: usize) -> (usize, usize) {
    match count {
        1 => (1, 1),
        4 => (2, 2),
        6 => (2, 3),
        9 => (3, 3),
        _ => panic!("unsupported atlas with {count} paintings"),
    }
}

fn region(size: Vec2, count: usize, slot: usize) -> Rect {
    if count == 1 {
        return Rect::from_corners(Vec2::ZERO, size);
    }
    let (cols, rows) = grid(count);
    let cell = size / Vec2::new(cols as f32, rows as f32);
    let origin = cell * Vec2::new((slot % cols) as f32, (slot / cols) as f32);
    // Keep the seam and the linear sampler's neighboring texels out of each print.
    let inset = Vec2::splat(7.);
    Rect::from_corners(origin.floor() + inset, (origin + cell).floor() - inset)
}

fn locate(id: &str) -> Option<(usize, usize)> {
    static INDEX: LazyLock<HashMap<&str, (usize, usize)>> = LazyLock::new(|| {
        let mut index = HashMap::new();
        for (page, sheet) in SHEETS.iter().enumerate() {
            for (slot, &name) in sheet.ids.iter().enumerate() {
                index.insert(name, (page, slot));
            }
        }
        index
    });
    INDEX.get(id).copied()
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
        // Prefer the embedded painting even if a local unit card is available.
        if let Some((index, slot)) = locate(print.0) {
            let sheet = &SHEETS[index];
            let (image, size) = library.pages.entry(index).or_insert_with(|| {
                let img = decode(sheet.png);
                let size = img.size_f32();
                (images.add(img), size)
            });
            node.image = image.clone();
            let bounds = region(*size, sheet.ids.len(), slot);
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

        // Jets and rockets can still use a locally installed unit card.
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

        // Fallback for aircraft without either source.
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
        if let Some((index, slot)) = locate(fallback_id) {
            let sheet = &SHEETS[index];
            let (image, size) = library.pages.entry(index).or_insert_with(|| {
                let img = decode(sheet.png);
                let size = img.size_f32();
                (images.add(img), size)
            });
            node.image = image.clone();
            node.rect = Some(region(*size, sheet.ids.len(), slot));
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
    pub rewards: (Handle<Image>, Vec2),
    pub rewards_ext: (Handle<Image>, Vec2),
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
    let rewards = decode(include_bytes!("../art/rewards.png"));
    let tile = rewards.size_f32() / Vec2::new(4., 3.);
    let rewards_ext = decode(include_bytes!("../art/rewards_ext.png"));
    let tile_ext = rewards_ext.size_f32() / Vec2::new(4., 3.);
    cmd.insert_resource(Stationery {
        rewards: (images.add(rewards), tile),
        rewards_ext: (images.add(rewards_ext), tile_ext),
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
    pub fn perk(&self, perk: crate::rewards::Perk, aspect: f32) -> ImageNode {
        let raw = perk as usize;
        let (sheet, slot) = if raw < 12 {
            (&self.rewards, raw)
        } else {
            (&self.rewards_ext, raw - 12)
        };
        let start = sheet.1 * Vec2::new((slot % 4) as f32, (slot / 4) as f32);
        // Preserve the shape of each illustration in both the wide cards and square badges.
        let tile = sheet.1 - Vec2::splat(6.);
        let height = (tile.x / aspect).min(tile.y);
        let offset = (tile.y - height) * if slot >= 8 { 0.31 } else { 0.5 };
        let min = start + Vec2::new(3., 3. + offset);
        ImageNode {
            rect: Some(Rect::from_corners(min, min + Vec2::new(tile.x, height))),
            ..super::poster::sprite(&sheet.0, Color::WHITE)
        }
    }
    pub fn scene(&self, index: usize) -> ImageNode {
        ImageNode {
            rect: Some(region(self.scenes.1, 4, index)),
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
    fn every_propeller_aircraft_has_one_decodable_print() {
        for (index, page) in SHEETS.iter().enumerate() {
            let img = decode(page.png);
            let size = img.size_f32();
            let (cols, rows) = grid(page.ids.len());
            let aspect = (size.x / cols as f32) / (size.y / rows as f32);
            assert!((aspect - 16. / 9.).abs() < 0.04, "{:?}: {size}", page.ids);
            for (slot, &id) in page.ids.iter().enumerate() {
                assert_eq!(locate(id), Some((index, slot)), "duplicate print for {id}");
                assert!(planes::find(id).is_some(), "unknown plane {id}");
                assert_eq!(page.ids.len() == 1, STARTER_PLANES.contains(&id), "{id}");
                let rect = region(size, page.ids.len(), slot);
                assert!(
                    rect.min.cmpge(Vec2::ZERO).all() && rect.max.cmple(size).all(),
                    "{id}"
                );
                assert!(rect.width() > 0. && rect.height() > 0., "{id}");
            }
        }
        for p in planes::PLANES.iter() {
            if locate(p.id).is_none() {
                assert!(planes::is_jet(p.id), "missing propeller painting for {}", p.id);
                assert!(planes::wt_unit_id(p.id).is_some(), "missing card for {}", p.id);
            }
        }
    }

    #[test]
    fn both_reward_atlases_decode_and_cover_all_24_perks() {
        let a = decode(include_bytes!("../art/rewards.png")).size_f32();
        let b = decode(include_bytes!("../art/rewards_ext.png")).size_f32();
        assert_eq!(a, b);
        assert!((a.x / a.y - 4. / 3.).abs() < 0.02);
        assert_eq!(crate::rewards::BOOK.len(), 24);
        for (i, entry) in crate::rewards::BOOK.iter().enumerate() {
            assert_eq!(entry.perk as usize, i);
        }
    }
}
