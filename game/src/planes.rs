//! Aircraft metadata shared by the game and the TUI launcher.
//!
//! **51 authentic War Thunder 2.61.0.11 WWII Prop Fighters** across all 5 major
//! nations (`USA`, `Germany`, `Great Britain`, `USSR`, `Japan`, 10–11 aircraft
//! per nation) ranked by official Air RB Battle Rating (`BR 1.3–6.7`).

/// Rarity / Progression tier mapped directly to War Thunder Air RB Battle Rating.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlaneRarity {
    /// I 级早期战机 (BR 1.3 - 2.3) — 普通
    Common = 1,
    /// II 级中期主力 (BR 2.7 - 3.7) — 精良
    Rare = 2,
    /// III 级中后期王牌 (BR 4.0 - 5.3) — 史诗
    Epic = 3,
    /// IV 级末代螺旋桨 (BR 5.7 - 6.7) — 传说
    Legendary = 4,
}

impl PlaneRarity {
    pub fn rank_num(self) -> u8 {
        self as u8
    }

    pub fn from_rank(r: u8) -> Self {
        match r {
            1 => PlaneRarity::Common,
            2 => PlaneRarity::Rare,
            3 => PlaneRarity::Epic,
            _ => PlaneRarity::Legendary,
        }
    }

    pub fn from_br(br: f32) -> Self {
        if br <= 2.35 {
            PlaneRarity::Common
        } else if br <= 3.75 {
            PlaneRarity::Rare
        } else if br <= 5.35 {
            PlaneRarity::Epic
        } else {
            PlaneRarity::Legendary
        }
    }

    pub fn next_tier(self) -> Self {
        match self {
            PlaneRarity::Common => PlaneRarity::Rare,
            PlaneRarity::Rare => PlaneRarity::Epic,
            PlaneRarity::Epic | PlaneRarity::Legendary => PlaneRarity::Legendary,
        }
    }

    pub fn label(self, cjk: bool) -> &'static str {
        match (self, cjk) {
            (PlaneRarity::Common, true) => "普通 · I级初战机",
            (PlaneRarity::Rare, true) => "精良 · II级主力机",
            (PlaneRarity::Epic, true) => "史诗 · III级王牌机",
            (PlaneRarity::Legendary, true) => "传说 · IV级末代螺旋桨",
            (PlaneRarity::Common, false) => "COMMON - RANK I",
            (PlaneRarity::Rare, false) => "RARE - RANK II",
            (PlaneRarity::Epic, false) => "EPIC - RANK III",
            (PlaneRarity::Legendary, false) => "LEGENDARY - SUPERPROP",
        }
    }

    pub fn short_tag(self, cjk: bool) -> &'static str {
        match (self, cjk) {
            (PlaneRarity::Common, true) => "普通 I级",
            (PlaneRarity::Rare, true) => "精良 II级",
            (PlaneRarity::Epic, true) => "史诗 III级",
            (PlaneRarity::Legendary, true) => "传说 IV级",
            (PlaneRarity::Common, false) => "I-CMN",
            (PlaneRarity::Rare, false) => "II-RARE",
            (PlaneRarity::Epic, false) => "III-EPIC",
            (PlaneRarity::Legendary, false) => "IV-LEG",
        }
    }
}

/// Basic information about a flyable aircraft type.
pub struct PlaneInfo {
    /// Stable id, matching `AircraftSpec::name` in the game.
    pub id: &'static str,
    /// Label shown in the launcher.
    pub label: &'static str,
    /// Nation / operator (`USA`, `Germany`, `Great Britain`, `USSR`, `Japan`).
    pub nation: &'static str,
    /// Authentic War Thunder Air RB Battle Rating (e.g. `1.3`, `4.7`, `6.7`).
    pub battle_rating: f32,
    /// Roguelike progression rarity tier (Rank I -> IV Superprop).
    pub rarity: PlaneRarity,
    /// One-line description.
    pub description: &'static str,
}

/// All 53 aircraft the game knows about. Kept in sync with `plane_config::default_planes()`
/// (verified by `aircraft::tests::registry_matches_plane_list`).
pub const PLANES: &[PlaneInfo] = &[
    // ==================== ORIGINAL 19 CORE AIRCRAFT ====================
    PlaneInfo { id: "P-36A Hawk", label: "P-36A Hawk", nation: "USA", battle_rating: 1.3, rarity: PlaneRarity::Common, description: "BR 1.3 early radial monoplane. Nimble, forgiving climb, nose .50 + .30." },
    PlaneInfo { id: "He 112 B-0", label: "He 112 B-0", nation: "Germany", battle_rating: 2.0, rarity: PlaneRarity::Common, description: "BR 2.0 sleek early German fighter armed with twin 20mm MG FF cannons." },
    PlaneInfo { id: "Ki-27 otsu", label: "Ki-27 otsu", nation: "Japan", battle_rating: 2.0, rarity: PlaneRarity::Common, description: "BR 2.0 featherweight turn-fighter (73 kg/m^2); untouchable low-speed dogfighter." },
    PlaneInfo { id: "Hurricane Mk I/L", label: "Hurricane Mk I/L", nation: "Great Britain", battle_rating: 2.3, rarity: PlaneRarity::Common, description: "BR 2.3 Battle of Britain workhorse with 8x 7.7mm Browning bullet hoses." },
    PlaneInfo { id: "I-153 M-62", label: "I-153 M-62", nation: "USSR", battle_rating: 2.3, rarity: PlaneRarity::Common, description: "BR 2.3 legendary Chaika biplane: insane turn radius + 4x 30rps ShKAS machine guns." },
    PlaneInfo { id: "P-40E Warhawk", label: "P-40E Warhawk", nation: "USA", battle_rating: 2.7, rarity: PlaneRarity::Rare, description: "BR 2.7 balanced early-war fighter. Calibrated WT P-40E FM; sturdy 6x.50 all-rounder." },
    PlaneInfo { id: "Bf 109 E-4", label: "Bf 109 E-4", nation: "Germany", battle_rating: 3.0, rarity: PlaneRarity::Rare, description: "BR 3.0 Emil energy hunter: brisk 26.5 m/s climb & twin 20mm MG FF/M Minengeschoss." },
    PlaneInfo { id: "Yak-1B", label: "Yak-1B", nation: "USSR", battle_rating: 3.0, rarity: PlaneRarity::Rare, description: "BR 3.0 low-altitude Soviet scalpel: 609 km/h clean aerodynamics + nose 20mm ShVAK." },
    PlaneInfo { id: "Spitfire Mk Vb", label: "Spitfire Mk Vb", nation: "Great Britain", battle_rating: 3.7, rarity: PlaneRarity::Rare, description: "BR 3.7 classic elliptical-wing Spitfire with twin 20mm Hispano Mk II cannons." },
    PlaneInfo { id: "A6M3 Zero", label: "A6M3 Zero", nation: "Japan", battle_rating: 4.3, rarity: PlaneRarity::Epic, description: "BR 4.3 ultralight turn-fighter. 108 kg/m^2 wing loading; dominates close dogfights." },
    PlaneInfo { id: "F4U-4 Corsair", label: "F4U-4 Corsair", nation: "USA", battle_rating: 4.3, rarity: PlaneRarity::Epic, description: "BR 4.3 naval BnZ beast. 2472 hp WEP, 885 km/h Vne, superb energy retention & roll." },
    PlaneInfo { id: "Fw 190 A-5", label: "Fw 190 A-5", nation: "Germany", battle_rating: 4.3, rarity: PlaneRarity::Epic, description: "BR 4.3 Butcher Bird: blistering roll rate, 912 km/h dive limit, 4x 20mm devastation." },
    PlaneInfo { id: "Spitfire F Mk IXc", label: "Spitfire F Mk IXc", nation: "Great Britain", battle_rating: 4.7, rarity: PlaneRarity::Epic, description: "BR 4.7 Merlin 66 apex dogfighter. 28 m/s climb, agile elliptical turn, 2x20mm + 2x.50." },
    PlaneInfo { id: "Bf 109 G-6", label: "Bf 109 G-6", nation: "Germany", battle_rating: 4.7, rarity: PlaneRarity::Epic, description: "BR 4.7 MW-50 vertical interceptor. Fierce climb & zoom + nose 20mm MG 151/20." },
    PlaneInfo { id: "Ta 152 H-1", label: "Ta 152 H-1", nation: "Germany", battle_rating: 6.0, rarity: PlaneRarity::Legendary, description: "BR 6.0 ultra-high-aspect superprop (14.4m span): soaring energy + 30mm MK 108 & 2x20mm." },
    PlaneInfo { id: "La-9", label: "La-9", nation: "USSR", battle_rating: 6.0, rarity: PlaneRarity::Legendary, description: "BR 6.0 post-war all-metal Soviet superprop: 30.4 m/s climb & 4x 23mm NS-23 cannons." },
    PlaneInfo { id: "P-51H-5-NA", label: "P-51H-5-NA", nation: "USA", battle_rating: 6.3, rarity: PlaneRarity::Legendary, description: "BR 6.3 fastest piston fighter in WT: 2239 hp WEP, 742+ km/h, razor-sharp 483 km/h roll." },
    PlaneInfo { id: "Ki-84 Hei", label: "Ki-84 Hei", nation: "Japan", battle_rating: 6.3, rarity: PlaneRarity::Legendary, description: "BR 6.3 Frank superprop apex: 27.5 m/s climb, agile turn & devastating 2x30mm + 2x20mm." },
    PlaneInfo { id: "Spitfire F Mk 24", label: "Spitfire F Mk 24", nation: "Great Britain", battle_rating: 6.7, rarity: PlaneRarity::Legendary, description: "BR 6.7 Griffon-powered ultimate Spitfire: 751 km/h, 482 km/h roll, 4x 20mm Hispano Mk V." },

    // ==================== EXTENDED 32 NATION-TREE AIRCRAFT ====================
    // --- USA (+7) ---
    PlaneInfo { id: "P-36C Hawk", label: "P-36C Hawk", nation: "USA", battle_rating: 1.7, rarity: PlaneRarity::Common, description: "BR 1.7 upgraded Hawk with boosted radial engine + extra wing .30 guns." },
    PlaneInfo { id: "F2A-3 Buffalo", label: "F2A-3 Buffalo", nation: "USA", battle_rating: 2.3, rarity: PlaneRarity::Common, description: "BR 2.3 agile naval stub-fighter packing 4x .50 cal Brownings & snappy roll." },
    PlaneInfo { id: "P-39N-0 Airacobra", label: "P-39N-0 Airacobra", nation: "USA", battle_rating: 2.7, rarity: PlaneRarity::Rare, description: "BR 2.7 mid-engine speedster with nose 37mm M4 cannon & 886 km/h dive limit." },
    PlaneInfo { id: "P-51C-10 Mustang", label: "P-51C-10 Mustang", nation: "USA", battle_rating: 3.7, rarity: PlaneRarity::Rare, description: "BR 3.7 razorback Merlin Mustang: blistering high-altitude speed & laminar energy retention." },
    PlaneInfo { id: "P-47D-28 Thunderbolt", label: "P-47D-28 Thunderbolt", nation: "USA", battle_rating: 4.7, rarity: PlaneRarity::Epic, description: "BR 4.7 turbo-supercharged Jug: 2420 hp WEP, armored airframe, 8x .50 cal chainsaw." },
    PlaneInfo { id: "P-51D-30 Mustang", label: "P-51D-30 Mustang", nation: "USA", battle_rating: 5.0, rarity: PlaneRarity::Epic, description: "BR 5.0 late-war bubble-canopy Mustang: 910 km/h Vne, 485 km/h roll, 6x late .50 cals." },
    PlaneInfo { id: "F4U-4B Corsair", label: "F4U-4B Corsair", nation: "USA", battle_rating: 5.7, rarity: PlaneRarity::Legendary, description: "BR 5.7 cannon Corsair superprop: 4x 20mm AN/M3 cannons + ferocious naval climb." },
    PlaneInfo { id: "F8F-1B Bearcat", label: "F8F-1B Bearcat", nation: "USA", battle_rating: 6.3, rarity: PlaneRarity::Legendary, description: "BR 6.3 rocket-climbing naval superprop: 4x 20mm AN/M3 + razor roll & low-alt dominance." },
    // --- Germany (+5) ---
    PlaneInfo { id: "He 100 D-1", label: "He 100 D-1", nation: "Germany", battle_rating: 1.7, rarity: PlaneRarity::Common, description: "BR 1.7 hyper-aerodynamic speed demon (820 km/h Vne) that outruns every Rank I foe." },
    PlaneInfo { id: "Bf 109 E-1", label: "Bf 109 E-1", nation: "Germany", battle_rating: 2.3, rarity: PlaneRarity::Common, description: "BR 2.3 early Emil energy fighter with 4x high-rate MG 17 & brisk climb." },
    PlaneInfo { id: "Bf 109 F-4", label: "Bf 109 F-4", nation: "Germany", battle_rating: 4.0, rarity: PlaneRarity::Epic, description: "BR 4.0 Friedrich legend: peak Bf 109 handling + nose-mounted 20mm MG 151/20." },
    PlaneInfo { id: "Fw 190 D-9", label: "Fw 190 D-9", nation: "Germany", battle_rating: 5.0, rarity: PlaneRarity::Epic, description: "BR 5.0 Dora long-nose inline Fw 190: 912 km/h dive, blistering roll & twin MG 151/20." },
    PlaneInfo { id: "Bf 109 K-4", label: "Bf 109 K-4", nation: "Germany", battle_rating: 5.7, rarity: PlaneRarity::Legendary, description: "BR 5.7 Kurfurst pinnacle 109: MW-50 rocket climb + nose 30mm MK 108 cannon." },
    // --- Great Britain (+6) ---
    PlaneInfo { id: "Gladiator Mk II", label: "Gladiator Mk II", nation: "Great Britain", battle_rating: 1.3, rarity: PlaneRarity::Common, description: "BR 1.3 last RAF biplane fighter: tight turn circles & 4x .303 Brownings." },
    PlaneInfo { id: "Spitfire Mk Ia", label: "Spitfire Mk Ia", nation: "Great Britain", battle_rating: 3.0, rarity: PlaneRarity::Rare, description: "BR 3.0 Battle of Britain icon: effortless elliptical turn & 8x .303 Browning stream." },
    PlaneInfo { id: "Typhoon Mk Ib/L", label: "Typhoon Mk Ib/L", nation: "Great Britain", battle_rating: 4.3, rarity: PlaneRarity::Epic, description: "BR 4.3 Sabre-powered low-alt powerhouse packing 4x 20mm Hispano Mk II cannons." },
    PlaneInfo { id: "Tempest Mk V", label: "Tempest Mk V", nation: "Great Britain", battle_rating: 5.7, rarity: PlaneRarity::Legendary, description: "BR 5.7 low-altitude speed king (880 km/h Vne) armed with 4x 20mm Hispano Mk V." },
    PlaneInfo { id: "Spitfire F Mk XIVe", label: "Spitfire F Mk XIVe", nation: "Great Britain", battle_rating: 5.7, rarity: PlaneRarity::Legendary, description: "BR 5.7 Griffon-powered high-climb Spitfire blending speed with elliptical agility." },
    PlaneInfo { id: "Spitfire LF Mk IX", label: "Spitfire LF Mk IX", nation: "Great Britain", battle_rating: 6.0, rarity: PlaneRarity::Legendary, description: "BR 6.0 Spacefire low-alt Merlin 66 monster with unmatched vertical climb & turn." },
    // --- USSR (+7) ---
    PlaneInfo { id: "I-16 type 10", label: "I-16 type 10", nation: "USSR", battle_rating: 2.0, rarity: PlaneRarity::Common, description: "BR 2.0 Ishak barrel-roll acrobat armed with 4x rapid-fire ShKAS machine guns." },
    PlaneInfo { id: "LaGG-3-35", label: "LaGG-3-35", nation: "USSR", battle_rating: 2.3, rarity: PlaneRarity::Common, description: "BR 2.3 sturdy wooden energy interceptor with nose 20mm ShVAK & 12.7mm UBS." },
    PlaneInfo { id: "Yak-7B", label: "Yak-7B", nation: "USSR", battle_rating: 2.7, rarity: PlaneRarity::Rare, description: "BR 2.7 balanced Soviet frontline workhorse with heavy nose ShVAK + 2x UBS." },
    PlaneInfo { id: "La-5FN", label: "La-5FN", nation: "USSR", battle_rating: 3.7, rarity: PlaneRarity::Rare, description: "BR 3.7 fuel-injected radial Lavochkin: ferocious low-alt climb & twin nose 20mm." },
    PlaneInfo { id: "Yak-3", label: "Yak-3", nation: "USSR", battle_rating: 4.7, rarity: PlaneRarity::Epic, description: "BR 4.7 featherweight Soviet energy scalpel: 0.91 Oswald, insane low-alt acceleration." },
    PlaneInfo { id: "La-7", label: "La-7", nation: "USSR", battle_rating: 4.7, rarity: PlaneRarity::Epic, description: "BR 4.7 streamlined Soviet ace steed: 605 km/h low-alt speed & crisp 410 km/h roll." },
    PlaneInfo { id: "I-185 (M-71)", label: "I-185 (M-71)", nation: "USSR", battle_rating: 5.0, rarity: PlaneRarity::Epic, description: "BR 5.0 experimental radial powerhouse: blistering roll + 3x nose 20mm ShVAK cannons." },
    PlaneInfo { id: "Yak-3U", label: "Yak-3U", nation: "USSR", battle_rating: 5.7, rarity: PlaneRarity::Legendary, description: "BR 5.7 radial-engine Yak superprop: UFO-tier thrust-to-weight + twin 20mm B-20S." },
    // --- Japan (+7) ---
    PlaneInfo { id: "Ki-43-I Hayabusa", label: "Ki-43-I Hayabusa", nation: "Japan", battle_rating: 2.7, rarity: PlaneRarity::Rare, description: "BR 2.7 Oscar ultra-nimble army dogfighter with crisp roll & endless turning." },
    PlaneInfo { id: "Ki-43-II Hayabusa", label: "Ki-43-II Hayabusa", nation: "Japan", battle_rating: 2.7, rarity: PlaneRarity::Rare, description: "BR 2.7 twin-12.7mm Ho-103 Hayabusa: rapid climb & unbeatable close-in scissors." },
    PlaneInfo { id: "A6M2 Zero", label: "A6M2 Zero", nation: "Japan", battle_rating: 3.7, rarity: PlaneRarity::Rare, description: "BR 3.7 Pearl Harbor legend: effortless slow turn circles & twin 20mm wing cannons." },
    PlaneInfo { id: "Ki-44-II hei", label: "Ki-44-II hei", nation: "Japan", battle_rating: 3.7, rarity: PlaneRarity::Rare, description: "BR 3.7 Shoki rocket-climbing interceptor (850 km/h Vne) with 4x 12.7mm Ho-103." },
    PlaneInfo { id: "J2M2 Raiden", label: "J2M2 Raiden", nation: "Japan", battle_rating: 5.0, rarity: PlaneRarity::Epic, description: "BR 5.0 Thunderbolt of the Pacific: brutal 1820 hp vertical climb & 2x 20mm Mk 2." },
    PlaneInfo { id: "Ki-84 ko", label: "Ki-84 ko", nation: "Japan", battle_rating: 5.3, rarity: PlaneRarity::Epic, description: "BR 5.3 agile Hayate all-rounder: 837 km/h dive, brisk climb & twin 20mm Ho-5." },
    PlaneInfo { id: "N1K2-J Shiden-Kai", label: "N1K2-J Shiden-Kai", nation: "Japan", battle_rating: 6.0, rarity: PlaneRarity::Legendary, description: "BR 6.0 Violet Lightning superprop: combat-flap turn wizard packing 4x 20mm cannons." },
];

/// Default starting aircraft for a fresh Rank I Roguelike campaign.
pub fn default_plane() -> &'static str {
    PLANES[0].id
}

/// Look up an aircraft by its id.
pub fn find(id: &str) -> Option<&'static PlaneInfo> {
    PLANES.iter().find(|plane| plane.id == id)
}

/// Return all aircraft belonging to a specific rarity / progression tier.
pub fn planes_in_rarity(rarity: PlaneRarity) -> Vec<&'static PlaneInfo> {
    PLANES.iter().filter(|p| p.rarity == rarity).collect()
}

/// Return all aircraft belonging to a specific nation (`USA`, `Germany`, `Great Britain`, `USSR`, `Japan`).
pub fn planes_in_nation(nation: &str) -> Vec<&'static PlaneInfo> {
    PLANES.iter().filter(|p| p.nation == nation).collect()
}

/// Display-friendly Chinese nation label.
pub fn nation_label_zh(nation: &str) -> &'static str {
    match nation {
        "USA" => "美系 · 美国陆航/海军",
        "Germany" => "德系 · 德国空军",
        "Great Britain" => "英系 · 英国皇家空军",
        "USSR" => "苏系 · 苏联空军",
        "Japan" => "日系 · 日本陆航/海航",
        _ => "联军",
    }
}

pub fn nation_short_zh(nation: &str) -> &'static str {
    match nation {
        "USA" => "美系",
        "Germany" => "德系",
        "Great Britain" => "英系",
        "USSR" => "苏系",
        "Japan" => "日系",
        _ => "联军",
    }
}

// ============================================================================
// War Thunder 3-Rank Parallel-Line Prop Tech Trees (All 5 Nations · 53 Planes)
// ============================================================================

/// One aircraft node placed inside a Nation's 3-Rank WWII prop Tech Tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TechTreeNode {
    pub plane_id: &'static str,
    pub nation: &'static str,
    /// Tech Tree Rank: `1` (I 级), `2` (II 级), or `3` (III 级).
    pub rank: u8,
    /// Parallel vertical research line index (`0`, `1`, or `2`).
    pub line_idx: usize,
    /// Zero-based sequential order along this vertical research line (`0 -> 1 -> 2 -> ...`).
    pub order_in_line: usize,
}

/// Metadata for one vertical research line inside a Nation's Tech Tree.
#[derive(Clone, Copy, Debug)]
pub struct TechTreeLine {
    pub nation: &'static str,
    pub line_idx: usize,
    pub name_zh: &'static str,
    pub name_ascii: &'static str,
    pub planes: &'static [(&'static str, u8)],
}

pub const TECH_TREE_LINES: &[TechTreeLine] = &[
    // ==================== USA (12 planes · 3 parallel lines) ====================
    TechTreeLine {
        nation: "USA",
        line_idx: 0,
        name_zh: "陆航野马线",
        name_ascii: "USAAF Mustang",
        planes: &[
            ("P-36A Hawk", 1),
            ("P-39N-0 Airacobra", 2),
            ("P-51C-10 Mustang", 2),
            ("P-51D-30 Mustang", 3),
            ("P-51H-5-NA", 3),
        ],
    },
    TechTreeLine {
        nation: "USA",
        line_idx: 1,
        name_zh: "战斧 / 雷电线",
        name_ascii: "Warhawk & Jug",
        planes: &[
            ("P-36C Hawk", 1),
            ("P-40E Warhawk", 2),
            ("P-47D-28 Thunderbolt", 3),
        ],
    },
    TechTreeLine {
        nation: "USA",
        line_idx: 2,
        name_zh: "海航舰载线",
        name_ascii: "USN Carrier",
        planes: &[
            ("F2A-3 Buffalo", 1),
            ("F4U-4 Corsair", 2),
            ("F4U-4B Corsair", 3),
            ("F8F-1B Bearcat", 3),
        ],
    },
    // ==================== Germany (10 planes · 2 parallel lines) ====================
    TechTreeLine {
        nation: "Germany",
        line_idx: 0,
        name_zh: "梅塞施密特 109 线",
        name_ascii: "Bf 109 Line",
        planes: &[
            ("He 112 B-0", 1),
            ("Bf 109 E-1", 1),
            ("Bf 109 E-4", 2),
            ("Bf 109 F-4", 2),
            ("Bf 109 G-6", 3),
            ("Bf 109 K-4", 3),
        ],
    },
    TechTreeLine {
        nation: "Germany",
        line_idx: 1,
        name_zh: "亨克尔 / Fw 190 线",
        name_ascii: "Fw 190 / Ta 152",
        planes: &[
            ("He 100 D-1", 1),
            ("Fw 190 A-5", 2),
            ("Fw 190 D-9", 3),
            ("Ta 152 H-1", 3),
        ],
    },
    // ==================== Great Britain (10 planes · 2 parallel lines) ====================
    TechTreeLine {
        nation: "Great Britain",
        line_idx: 0,
        name_zh: "霍克风暴 / 格里芬线",
        name_ascii: "Hawker & Griffon",
        planes: &[
            ("Hurricane Mk I/L", 1),
            ("Typhoon Mk Ib/L", 2),
            ("Tempest Mk V", 3),
            ("Spitfire F Mk 24", 3),
        ],
    },
    TechTreeLine {
        nation: "Great Britain",
        line_idx: 1,
        name_zh: "超级马林喷火线",
        name_ascii: "Spitfire Line",
        planes: &[
            ("Gladiator Mk II", 1),
            ("Spitfire Mk Ia", 1),
            ("Spitfire Mk Vb", 2),
            ("Spitfire F Mk IXc", 2),
            ("Spitfire F Mk XIVe", 3),
            ("Spitfire LF Mk IX", 3),
        ],
    },
    // ==================== USSR (11 planes · 2 parallel lines) ====================
    TechTreeLine {
        nation: "USSR",
        line_idx: 0,
        name_zh: "拉沃契金星型线",
        name_ascii: "Lavochkin Line",
        planes: &[
            ("I-153 M-62", 1),
            ("LaGG-3-35", 1),
            ("La-5FN", 2),
            ("La-7", 2),
            ("I-185 (M-71)", 3),
            ("La-9", 3),
        ],
    },
    TechTreeLine {
        nation: "USSR",
        line_idx: 1,
        name_zh: "雅科夫列夫轻战线",
        name_ascii: "Yakovlev Line",
        planes: &[
            ("I-16 type 10", 1),
            ("Yak-7B", 2),
            ("Yak-1B", 2),
            ("Yak-3", 3),
            ("Yak-3U", 3),
        ],
    },
    // ==================== Japan (10 planes · 2 parallel lines) ====================
    TechTreeLine {
        nation: "Japan",
        line_idx: 0,
        name_zh: "日本陆航中岛线",
        name_ascii: "IJAAF Army Line",
        planes: &[
            ("Ki-27 otsu", 1),
            ("Ki-43-I Hayabusa", 1),
            ("Ki-44-II hei", 2),
            ("Ki-84 ko", 3),
            ("Ki-84 Hei", 3),
        ],
    },
    TechTreeLine {
        nation: "Japan",
        line_idx: 1,
        name_zh: "日本海航零战 / 紫电线",
        name_ascii: "IJNAS Navy Line",
        planes: &[
            ("Ki-43-II Hayabusa", 1),
            ("A6M2 Zero", 2),
            ("A6M3 Zero", 2),
            ("J2M2 Raiden", 3),
            ("N1K2-J Shiden-Kai", 3),
        ],
    },
];

/// Return all parallel research lines for a nation.
pub fn nation_tech_lines(nation: &str) -> Vec<&'static TechTreeLine> {
    TECH_TREE_LINES
        .iter()
        .filter(|l| l.nation == nation)
        .collect()
}

/// Look up any aircraft's Tech Tree coordinates `(nation, rank, line_idx, order_in_line)`.
pub fn tech_node(plane_id: &str) -> Option<TechTreeNode> {
    for line in TECH_TREE_LINES {
        for (idx, &(pid, rank)) in line.planes.iter().enumerate() {
            if pid == plane_id {
                return Some(TechTreeNode {
                    plane_id: pid,
                    nation: line.nation,
                    rank,
                    line_idx: line.line_idx,
                    order_in_line: idx,
                });
            }
        }
    }
    None
}

/// Tech tree rank (`1`, `2`, or `3`) for any aircraft id.
pub fn tech_rank(plane_id: &str) -> u8 {
    tech_node(plane_id).map_or(1, |n| n.rank)
}

/// Immediate next aircraft connected along the SAME vertical research line (if any).
pub fn next_in_tech_line(plane_id: &str) -> Option<TechTreeNode> {
    let cur = tech_node(plane_id)?;
    let line = TECH_TREE_LINES
        .iter()
        .find(|l| l.nation == cur.nation && l.line_idx == cur.line_idx)?;
    let (next_id, next_rank) = *line.planes.get(cur.order_in_line + 1)?;
    Some(TechTreeNode {
        plane_id: next_id,
        nation: line.nation,
        rank: next_rank,
        line_idx: line.line_idx,
        order_in_line: cur.order_in_line + 1,
    })
}

/// All subsequent aircraft ahead of `plane_id` on the SAME research line, in order.
pub fn ahead_in_tech_line(plane_id: &str) -> Vec<TechTreeNode> {
    let Some(cur) = tech_node(plane_id) else {
        return Vec::new();
    };
    let Some(line) = TECH_TREE_LINES
        .iter()
        .find(|l| l.nation == cur.nation && l.line_idx == cur.line_idx)
    else {
        return Vec::new();
    };
    line.planes
        .iter()
        .enumerate()
        .skip(cur.order_in_line + 1)
        .map(|(idx, &(pid, rank))| TechTreeNode {
            plane_id: pid,
            nation: line.nation,
            rank,
            line_idx: line.line_idx,
            order_in_line: idx,
        })
        .collect()
}

/// All aircraft on PARALLEL lines (same nation, `line_idx != active_line`) with `rank <= max_rank`.
pub fn parallel_line_planes(nation: &str, active_line: usize, max_rank: u8) -> Vec<TechTreeNode> {
    let mut out = Vec::new();
    for line in TECH_TREE_LINES {
        if line.nation != nation || line.line_idx == active_line {
            continue;
        }
        for (idx, &(pid, rank)) in line.planes.iter().enumerate() {
            if rank <= max_rank {
                out.push(TechTreeNode {
                    plane_id: pid,
                    nation: line.nation,
                    rank,
                    line_idx: line.line_idx,
                    order_in_line: idx,
                });
            }
        }
    }
    out
}

/// Roman numeral rank tag (`I级` / `II级` / `III级`).
pub fn rank_label(rank: u8, cjk: bool) -> &'static str {
    match (rank, cjk) {
        (1, true) => "I 级",
        (2, true) => "II 级",
        (_, true) => "III 级",
        (1, false) => "Rank I",
        (2, false) => "Rank II",
        (_, false) => "Rank III",
    }
}
