//! Aircraft metadata shared by the game and the TUI launcher.
//!
//! The roster contains five national trees. All model lookups use stable IDs.

use std::sync::LazyLock;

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
    /// Original aircraft label.
    pub label: &'static str,
    /// Chinese UI label. The id remains the key for saves, assets and flight data.
    pub name_zh: &'static str,
    /// Nation / operator (`USA`, `Germany`, `Great Britain`, `USSR`, `Japan`).
    pub nation: &'static str,
    /// Authentic War Thunder Air RB Battle Rating (e.g. `1.3`, `4.7`, `6.7`).
    pub battle_rating: f32,
    /// Roguelike progression rarity tier (Rank I -> IV Superprop).
    pub rarity: PlaneRarity,
    /// One-line description.
    pub description: &'static str,
    /// Chinese summary or weapons list, without a second English aircraft name.
    pub description_zh: &'static str,
}

/// Imported descriptions start with an English aircraft label before the armament.
pub(crate) fn armament_text(description: &str) -> &str {
    description.split_once("): ").map_or(description, |(_, guns)| guns)
}

/// Core 53 WWII prop aircraft. IDs are shared with the static art atlases.
const BASE_PLANES: &[PlaneInfo] = &[
    // ==================== ORIGINAL 19 CORE AIRCRAFT ====================
    PlaneInfo { id: "P-36A Hawk", label: "P-36A Hawk", name_zh: "P-36A 鹰", nation: "USA", battle_rating: 1.3, rarity: PlaneRarity::Common, description: "BR 1.3 early radial monoplane. Nimble, forgiving climb, nose .50 + .30.", description_zh: "早期星形发动机单翼战斗机，操纵轻快，机鼻配备 12.7 和 7.62 毫米机枪。" },
    PlaneInfo { id: "He 112 B-0", label: "He 112 B-0", name_zh: "亨克尔 He 112 B-0", nation: "Germany", battle_rating: 2.0, rarity: PlaneRarity::Common, description: "BR 2.0 sleek early German fighter armed with twin 20mm MG FF cannons.", description_zh: "早期德军战斗机，机身流线修长，配备两门 20 毫米 MG FF 机炮。" },
    PlaneInfo { id: "Ki-27 otsu", label: "Ki-27 otsu", name_zh: "Ki-27 九七式乙型", nation: "Japan", battle_rating: 2.0, rarity: PlaneRarity::Common, description: "BR 2.0 featherweight turn-fighter (73 kg/m^2); untouchable low-speed dogfighter.", description_zh: "翼载仅 73 千克/平方米，擅长低速水平盘旋。" },
    PlaneInfo { id: "Hurricane Mk I/L", label: "Hurricane Mk I/L", name_zh: "飓风 Mk I/L", nation: "Great Britain", battle_rating: 2.3, rarity: PlaneRarity::Common, description: "BR 2.3 Battle of Britain workhorse with 8x 7.7mm Browning bullet hoses.", description_zh: "不列颠空战主力，八挺 7.7 毫米勃朗宁机枪可形成密集火网。" },
    PlaneInfo { id: "I-153 M-62", label: "I-153 M-62", name_zh: "I-153 M-62 海鸥", nation: "USSR", battle_rating: 2.3, rarity: PlaneRarity::Common, description: "BR 2.3 legendary Chaika biplane: insane turn radius + 4x 30rps ShKAS machine guns.", description_zh: "双翼机身，转弯半径小，装有四挺高射速 ShKAS 机枪。" },
    PlaneInfo { id: "P-40E Warhawk", label: "P-40E Warhawk", name_zh: "P-40E 战鹰", nation: "USA", battle_rating: 2.7, rarity: PlaneRarity::Rare, description: "BR 2.7 balanced early-war fighter. Calibrated WT P-40E FM; sturdy 6x.50 all-rounder.", description_zh: "机体结实，性能均衡，装有六挺 12.7 毫米机枪。" },
    PlaneInfo { id: "Bf 109 E-4", label: "Bf 109 E-4", name_zh: "梅塞施密特 Bf 109 E-4", nation: "Germany", battle_rating: 3.0, rarity: PlaneRarity::Rare, description: "BR 3.0 Emil energy hunter: brisk 26.5 m/s climb & twin 20mm MG FF/M Minengeschoss.", description_zh: "爬升率 26.5 米/秒，配备两门 20 毫米 MG FF/M 机炮，擅长垂直机动。" },
    PlaneInfo { id: "Yak-1B", label: "Yak-1B", name_zh: "雅克-1B", nation: "USSR", battle_rating: 3.0, rarity: PlaneRarity::Rare, description: "BR 3.0 low-altitude Soviet scalpel: 609 km/h clean aerodynamics + nose 20mm ShVAK.", description_zh: "低空机动灵活，极速 609 千米/时，机鼻装有一门 20 毫米 ShVAK 机炮。" },
    PlaneInfo { id: "Spitfire Mk Vb", label: "Spitfire Mk Vb", name_zh: "喷火 Mk Vb", nation: "Great Britain", battle_rating: 3.7, rarity: PlaneRarity::Rare, description: "BR 3.7 classic elliptical-wing Spitfire with twin 20mm Hispano Mk II cannons.", description_zh: "经典椭圆翼，配备两门 20 毫米西斯帕诺 Mk II 机炮。" },
    PlaneInfo { id: "A6M3 Zero", label: "A6M3 Zero", name_zh: "A6M3 零战三二型", nation: "Japan", battle_rating: 4.3, rarity: PlaneRarity::Epic, description: "BR 4.3 ultralight turn-fighter. 108 kg/m^2 wing loading; dominates close dogfights.", description_zh: "翼载 108 千克/平方米，擅长近距离盘旋格斗。" },
    PlaneInfo { id: "F4U-4 Corsair", label: "F4U-4 Corsair", name_zh: "F4U-4 海盗", nation: "USA", battle_rating: 4.3, rarity: PlaneRarity::Epic, description: "BR 4.3 naval BnZ beast. 2472 hp WEP, 885 km/h Vne, superb energy retention & roll.", description_zh: "舰载俯冲战斗机，应急功率 2472 马力，极限速度 885 千米/时。" },
    PlaneInfo { id: "Fw 190 A-5", label: "Fw 190 A-5", name_zh: "Fw 190 A-5 百舌鸟", nation: "Germany", battle_rating: 4.3, rarity: PlaneRarity::Epic, description: "BR 4.3 Butcher Bird: blistering roll rate, 912 km/h dive limit, 4x 20mm devastation.", description_zh: "滚转迅速，俯冲极限 912 千米/时，配备四门 20 毫米机炮。" },
    PlaneInfo { id: "Spitfire F Mk IXc", label: "Spitfire F Mk IXc", name_zh: "喷火 F Mk IXc", nation: "Great Britain", battle_rating: 4.7, rarity: PlaneRarity::Epic, description: "BR 4.7 Merlin 66 apex dogfighter. 28 m/s climb, agile elliptical turn, 2x20mm + 2x.50.", description_zh: "梅林 66 发动机，爬升率 28 米/秒，配备两门 20 毫米机炮和两挺重机枪。" },
    PlaneInfo { id: "Bf 109 G-6", label: "Bf 109 G-6", name_zh: "梅塞施密特 Bf 109 G-6", nation: "Germany", battle_rating: 4.7, rarity: PlaneRarity::Epic, description: "BR 4.7 MW-50 vertical interceptor. Fierce climb & zoom + nose 20mm MG 151/20.", description_zh: "配备 MW-50 加力系统和一门轴装 MG 151/20 机炮，擅长跃升截击。" },
    PlaneInfo { id: "Ta 152 H-1", label: "Ta 152 H-1", name_zh: "福克-沃尔夫 Ta 152 H-1", nation: "Germany", battle_rating: 6.0, rarity: PlaneRarity::Legendary, description: "BR 6.0 ultra-high-aspect superprop (14.4m span): soaring energy + 30mm MK 108 & 2x20mm.", description_zh: "高展弦比长翼，翼展 14.4 米，配备一门 30 毫米和两门 20 毫米机炮。" },
    PlaneInfo { id: "La-9", label: "La-9", name_zh: "拉-9", nation: "USSR", battle_rating: 6.0, rarity: PlaneRarity::Legendary, description: "BR 6.0 post-war all-metal Soviet superprop: 30.4 m/s climb & 4x 23mm NS-23 cannons.", description_zh: "战后全金属战斗机，爬升率 30.4 米/秒，配备四门 23 毫米 NS-23 机炮。" },
    PlaneInfo { id: "P-51H-5-NA", label: "P-51H-5-NA", name_zh: "P-51H-5-NA 野马", nation: "USA", battle_rating: 6.3, rarity: PlaneRarity::Legendary, description: "BR 6.3 fastest piston fighter in WT: 2239 hp WEP, 742+ km/h, razor-sharp 483 km/h roll.", description_zh: "应急功率 2239 马力，极速超过 742 千米/时，高速滚转灵敏。" },
    PlaneInfo { id: "Ki-84 Hei", label: "Ki-84 Hei", name_zh: "Ki-84 疾风丙型", nation: "Japan", battle_rating: 6.3, rarity: PlaneRarity::Legendary, description: "BR 6.3 Frank superprop apex: 27.5 m/s climb, agile turn & devastating 2x30mm + 2x20mm.", description_zh: "爬升率 27.5 米/秒，转向灵活，配备两门 30 毫米和两门 20 毫米机炮。" },
    PlaneInfo { id: "Spitfire F Mk 24", label: "Spitfire F Mk 24", name_zh: "喷火 F Mk 24", nation: "Great Britain", battle_rating: 6.7, rarity: PlaneRarity::Legendary, description: "BR 6.7 Griffon-powered ultimate Spitfire: 751 km/h, 482 km/h roll, 4x 20mm Hispano Mk V.", description_zh: "格里芬发动机，极速 751 千米/时，配备四门 20 毫米西斯帕诺 Mk V 机炮。" },

    // ==================== EXTENDED 32 NATION-TREE AIRCRAFT ====================
    // --- USA (+7) ---
    PlaneInfo { id: "P-36C Hawk", label: "P-36C Hawk", name_zh: "P-36C 鹰", nation: "USA", battle_rating: 1.7, rarity: PlaneRarity::Common, description: "BR 1.7 upgraded Hawk with boosted radial engine + extra wing .30 guns.", description_zh: "改进型星形发动机，机翼增设 7.62 毫米机枪。" },
    PlaneInfo { id: "F2A-3 Buffalo", label: "F2A-3 Buffalo", name_zh: "F2A-3 水牛", nation: "USA", battle_rating: 2.3, rarity: PlaneRarity::Common, description: "BR 2.3 agile naval stub-fighter packing 4x .50 cal Brownings & snappy roll.", description_zh: "短机身舰载战斗机，滚转轻快，配备四挺 12.7 毫米勃朗宁机枪。" },
    PlaneInfo { id: "P-39N-0 Airacobra", label: "P-39N-0 Airacobra", name_zh: "P-39N-0 空中眼镜蛇", nation: "USA", battle_rating: 2.7, rarity: PlaneRarity::Rare, description: "BR 2.7 mid-engine speedster with nose 37mm M4 cannon & 886 km/h dive limit.", description_zh: "发动机中置，机鼻装有 37 毫米 M4 机炮，俯冲极限 886 千米/时。" },
    PlaneInfo { id: "P-51C-10 Mustang", label: "P-51C-10 Mustang", name_zh: "P-51C-10 野马", nation: "USA", battle_rating: 3.7, rarity: PlaneRarity::Rare, description: "BR 3.7 razorback Merlin Mustang: blistering high-altitude speed & laminar energy retention.", description_zh: "高背机身与梅林发动机，层流翼有助于在高空保持速度。" },
    PlaneInfo { id: "P-47D-28 Thunderbolt", label: "P-47D-28 Thunderbolt", name_zh: "P-47D-28 雷电", nation: "USA", battle_rating: 4.7, rarity: PlaneRarity::Epic, description: "BR 4.7 turbo-supercharged Jug: 2420 hp WEP, armored airframe, 8x .50 cal chainsaw.", description_zh: "涡轮增压发动机，应急功率 2420 马力，机体有装甲，配备八挺重机枪。" },
    PlaneInfo { id: "P-51D-30 Mustang", label: "P-51D-30 Mustang", name_zh: "P-51D-30 野马", nation: "USA", battle_rating: 5.0, rarity: PlaneRarity::Epic, description: "BR 5.0 late-war bubble-canopy Mustang: 910 km/h Vne, 485 km/h roll, 6x late .50 cals.", description_zh: "后期水滴座舱盖，极限速度 910 千米/时，配备六挺 12.7 毫米机枪。" },
    PlaneInfo { id: "F4U-4B Corsair", label: "F4U-4B Corsair", name_zh: "F4U-4B 海盗", nation: "USA", battle_rating: 5.7, rarity: PlaneRarity::Legendary, description: "BR 5.7 cannon Corsair superprop: 4x 20mm AN/M3 cannons + ferocious naval climb.", description_zh: "舰载机炮型，爬升强劲，配备四门 20 毫米 AN/M3 机炮。" },
    PlaneInfo { id: "F8F-1B Bearcat", label: "F8F-1B Bearcat", name_zh: "F8F-1B 熊猫", nation: "USA", battle_rating: 6.3, rarity: PlaneRarity::Legendary, description: "BR 6.3 rocket-climbing naval superprop: 4x 20mm AN/M3 + razor roll & low-alt dominance.", description_zh: "低空爬升和滚转出色，配备四门 20 毫米 AN/M3 机炮。" },
    // --- Germany (+5) ---
    PlaneInfo { id: "He 100 D-1", label: "He 100 D-1", name_zh: "亨克尔 He 100 D-1", nation: "Germany", battle_rating: 1.7, rarity: PlaneRarity::Common, description: "BR 1.7 hyper-aerodynamic speed demon (820 km/h Vne) that outruns every Rank I foe.", description_zh: "流线型高速战斗机，极限速度 820 千米/时，速度在同级中突出。" },
    PlaneInfo { id: "Bf 109 E-1", label: "Bf 109 E-1", name_zh: "梅塞施密特 Bf 109 E-1", nation: "Germany", battle_rating: 2.3, rarity: PlaneRarity::Common, description: "BR 2.3 early Emil energy fighter with 4x high-rate MG 17 & brisk climb.", description_zh: "早期能量战斗机，爬升迅速，配备四挺高射速 MG 17 机枪。" },
    PlaneInfo { id: "Bf 109 F-4", label: "Bf 109 F-4", name_zh: "梅塞施密特 Bf 109 F-4", nation: "Germany", battle_rating: 4.0, rarity: PlaneRarity::Epic, description: "BR 4.0 Friedrich legend: peak Bf 109 handling + nose-mounted 20mm MG 151/20.", description_zh: "操纵灵活，机鼻装有一门 20 毫米 MG 151/20 机炮。" },
    PlaneInfo { id: "Fw 190 D-9", label: "Fw 190 D-9", name_zh: "Fw 190 D-9 百舌鸟", nation: "Germany", battle_rating: 5.0, rarity: PlaneRarity::Epic, description: "BR 5.0 Dora long-nose inline Fw 190: 912 km/h dive, blistering roll & twin MG 151/20.", description_zh: "长机鼻直列发动机，滚转迅速，俯冲极限 912 千米/时，配备两门 MG 151/20 机炮。" },
    PlaneInfo { id: "Bf 109 K-4", label: "Bf 109 K-4", name_zh: "梅塞施密特 Bf 109 K-4", nation: "Germany", battle_rating: 5.7, rarity: PlaneRarity::Legendary, description: "BR 5.7 Kurfurst pinnacle 109: MW-50 rocket climb + nose 30mm MK 108 cannon.", description_zh: "配备 MW-50 加力系统和一门 30 毫米 MK 108 轴炮，爬升强劲。" },
    // --- Great Britain (+6) ---
    PlaneInfo { id: "Gladiator Mk II", label: "Gladiator Mk II", name_zh: "斗士 Mk II", nation: "Great Britain", battle_rating: 1.3, rarity: PlaneRarity::Common, description: "BR 1.3 last RAF biplane fighter: tight turn circles & 4x .303 Brownings.", description_zh: "英国皇家空军末代双翼战斗机，转弯半径小，配备四挺勃朗宁机枪。" },
    PlaneInfo { id: "Spitfire Mk Ia", label: "Spitfire Mk Ia", name_zh: "喷火 Mk Ia", nation: "Great Britain", battle_rating: 3.0, rarity: PlaneRarity::Rare, description: "BR 3.0 Battle of Britain icon: effortless elliptical turn & 8x .303 Browning stream.", description_zh: "不列颠空战中的椭圆翼战斗机，盘旋灵活，配备八挺勃朗宁机枪。" },
    PlaneInfo { id: "Typhoon Mk Ib/L", label: "Typhoon Mk Ib/L", name_zh: "台风 Mk Ib/L", nation: "Great Britain", battle_rating: 4.3, rarity: PlaneRarity::Epic, description: "BR 4.3 Sabre-powered low-alt powerhouse packing 4x 20mm Hispano Mk II cannons.", description_zh: "佩刀发动机，低空动力充足，配备四门 20 毫米西斯帕诺 Mk II 机炮。" },
    PlaneInfo { id: "Tempest Mk V", label: "Tempest Mk V", name_zh: "暴风 Mk V", nation: "Great Britain", battle_rating: 5.7, rarity: PlaneRarity::Legendary, description: "BR 5.7 low-altitude speed king (880 km/h Vne) armed with 4x 20mm Hispano Mk V.", description_zh: "擅长低空高速飞行，极限速度 880 千米/时，配备四门 20 毫米西斯帕诺 Mk V 机炮。" },
    PlaneInfo { id: "Spitfire F Mk XIVe", label: "Spitfire F Mk XIVe", name_zh: "喷火 F Mk XIVe", nation: "Great Britain", battle_rating: 5.7, rarity: PlaneRarity::Legendary, description: "BR 5.7 Griffon-powered high-climb Spitfire blending speed with elliptical agility.", description_zh: "格里芬发动机与椭圆翼，兼顾爬升、速度和转向性能。" },
    PlaneInfo { id: "Spitfire LF Mk IX", label: "Spitfire LF Mk IX", name_zh: "喷火 LF Mk IX", nation: "Great Britain", battle_rating: 6.0, rarity: PlaneRarity::Legendary, description: "BR 6.0 Spacefire low-alt Merlin 66 monster with unmatched vertical climb & turn.", description_zh: "梅林 66 发动机，擅长低空垂直爬升和盘旋格斗。" },
    // --- USSR (+7) ---
    PlaneInfo { id: "I-16 type 10", label: "I-16 type 10", name_zh: "伊-16 10型", nation: "USSR", battle_rating: 2.0, rarity: PlaneRarity::Common, description: "BR 2.0 Ishak barrel-roll acrobat armed with 4x rapid-fire ShKAS machine guns.", description_zh: "滚转灵活，擅长桶滚机动，配备四挺高射速 ShKAS 机枪。" },
    PlaneInfo { id: "LaGG-3-35", label: "LaGG-3-35", name_zh: "拉格-3 35型", nation: "USSR", battle_rating: 2.3, rarity: PlaneRarity::Common, description: "BR 2.3 sturdy wooden energy interceptor with nose 20mm ShVAK & 12.7mm UBS.", description_zh: "坚固的木质机身，机鼻装有 20 毫米 ShVAK 机炮和 12.7 毫米 UBS 机枪。" },
    PlaneInfo { id: "Yak-7B", label: "Yak-7B", name_zh: "雅克-7B", nation: "USSR", battle_rating: 2.7, rarity: PlaneRarity::Rare, description: "BR 2.7 balanced Soviet frontline workhorse with heavy nose ShVAK + 2x UBS.", description_zh: "性能均衡的前线战斗机，机鼻配备一门 ShVAK 机炮和两挺 UBS 机枪。" },
    PlaneInfo { id: "La-5FN", label: "La-5FN", name_zh: "拉-5FN", nation: "USSR", battle_rating: 3.7, rarity: PlaneRarity::Rare, description: "BR 3.7 fuel-injected radial Lavochkin: ferocious low-alt climb & twin nose 20mm.", description_zh: "直喷星形发动机，低空爬升强劲，机鼻装有两门 20 毫米机炮。" },
    PlaneInfo { id: "Yak-3", label: "Yak-3", name_zh: "雅克-3", nation: "USSR", battle_rating: 4.7, rarity: PlaneRarity::Epic, description: "BR 4.7 featherweight Soviet energy scalpel: 0.91 Oswald, insane low-alt acceleration.", description_zh: "轻型战斗机，低空加速迅速，奥斯瓦尔德效率因子为 0.91。" },
    PlaneInfo { id: "La-7", label: "La-7", name_zh: "拉-7", nation: "USSR", battle_rating: 4.7, rarity: PlaneRarity::Epic, description: "BR 4.7 streamlined Soviet ace steed: 605 km/h low-alt speed & crisp 410 km/h roll.", description_zh: "流线型机身，低空速度可达 605 千米/时，中速滚转灵敏。" },
    PlaneInfo { id: "I-185 (M-71)", label: "I-185 (M-71)", name_zh: "伊-185（M-71）", nation: "USSR", battle_rating: 5.0, rarity: PlaneRarity::Epic, description: "BR 5.0 experimental radial powerhouse: blistering roll + 3x nose 20mm ShVAK cannons.", description_zh: "试验型星形发动机战斗机，滚转迅速，机鼻配备三门 20 毫米 ShVAK 机炮。" },
    PlaneInfo { id: "Yak-3U", label: "Yak-3U", name_zh: "雅克-3U", nation: "USSR", battle_rating: 5.7, rarity: PlaneRarity::Legendary, description: "BR 5.7 radial-engine Yak superprop: UFO-tier thrust-to-weight + twin 20mm B-20S.", description_zh: "星形发动机带来出色的推重比，配备两门 20 毫米 B-20S 机炮。" },
    // --- Japan (+7) ---
    PlaneInfo { id: "Ki-43-I Hayabusa", label: "Ki-43-I Hayabusa", name_zh: "Ki-43 隼一型", nation: "Japan", battle_rating: 2.7, rarity: PlaneRarity::Rare, description: "BR 2.7 Oscar ultra-nimble army dogfighter with crisp roll & endless turning.", description_zh: "轻型陆军战斗机，滚转敏捷，能长时间保持小半径盘旋。" },
    PlaneInfo { id: "Ki-43-II Hayabusa", label: "Ki-43-II Hayabusa", name_zh: "Ki-43 隼二型", nation: "Japan", battle_rating: 2.7, rarity: PlaneRarity::Rare, description: "BR 2.7 twin-12.7mm Ho-103 Hayabusa: rapid climb & unbeatable close-in scissors.", description_zh: "爬升快速，擅长近距剪刀机动，配备两挺 12.7 毫米 Ho-103 机枪。" },
    PlaneInfo { id: "A6M2 Zero", label: "A6M2 Zero", name_zh: "A6M2 零战二一型", nation: "Japan", battle_rating: 3.7, rarity: PlaneRarity::Rare, description: "BR 3.7 Pearl Harbor legend: effortless slow turn circles & twin 20mm wing cannons.", description_zh: "低速盘旋半径小，两翼装有两门 20 毫米机炮。" },
    PlaneInfo { id: "Ki-44-II hei", label: "Ki-44-II hei", name_zh: "Ki-44 钟馗二型丙", nation: "Japan", battle_rating: 3.7, rarity: PlaneRarity::Rare, description: "BR 3.7 Shoki rocket-climbing interceptor (850 km/h Vne) with 4x 12.7mm Ho-103.", description_zh: "高速爬升截击机，极限速度 850 千米/时，配备四挺 12.7 毫米 Ho-103 机枪。" },
    PlaneInfo { id: "J2M2 Raiden", label: "J2M2 Raiden", name_zh: "J2M2 雷电一一型", nation: "Japan", battle_rating: 5.0, rarity: PlaneRarity::Epic, description: "BR 5.0 Thunderbolt of the Pacific: brutal 1820 hp vertical climb & 2x 20mm Mk 2.", description_zh: "1820 马力发动机，垂直爬升强劲，配备两门 20 毫米二号机炮。" },
    PlaneInfo { id: "Ki-84 ko", label: "Ki-84 ko", name_zh: "Ki-84 疾风甲型", nation: "Japan", battle_rating: 5.3, rarity: PlaneRarity::Epic, description: "BR 5.3 agile Hayate all-rounder: 837 km/h dive, brisk climb & twin 20mm Ho-5.", description_zh: "盘旋与爬升性能均衡，俯冲极限 837 千米/时，配备两门 20 毫米 Ho-5 机炮。" },
    PlaneInfo { id: "N1K2-J Shiden-Kai", label: "N1K2-J Shiden-Kai", name_zh: "N1K2-J 紫电改", nation: "Japan", battle_rating: 6.0, rarity: PlaneRarity::Legendary, description: "BR 6.0 Violet Lightning superprop: combat-flap turn wizard packing 4x 20mm cannons.", description_zh: "战斗襟翼有助于缩小转弯半径，配备四门 20 毫米机炮。" },
];

/// All 602 flyable aircraft (53 core WWII props + 120 USSR + 120 USA + 105 Great Britain + 94 Japan + 110 Germany,
/// giving complete 5-line Rank I..IX War Thunder Tech Trees for ALL 5 nations: USSR 131, USA 132, Great Britain 115, Japan 104 & Germany 120).
pub static PLANES: LazyLock<Vec<PlaneInfo>> = LazyLock::new(|| {
    let mut all = Vec::with_capacity(
        BASE_PLANES.len()
            + crate::ussr_tree_data::USSR_EXTRA_PLANES.len()
            + crate::usa_tree_data::USA_EXTRA_PLANES.len()
            + crate::gbr_tree_data::GBR_EXTRA_PLANES.len()
            + crate::jpn_tree_data::JPN_EXTRA_PLANES.len()
            + crate::ger_tree_data::GER_EXTRA_PLANES.len(),
    );
    all.extend(BASE_PLANES.iter().map(|p| PlaneInfo {
        id: p.id,
        label: p.label,
        name_zh: p.name_zh,
        nation: p.nation,
        battle_rating: p.battle_rating,
        rarity: p.rarity,
        description: p.description,
        description_zh: p.description_zh,
    }));
    all.extend(crate::ussr_tree_data::ussr_plane_infos());
    all.extend(crate::usa_tree_data::usa_plane_infos());
    all.extend(crate::gbr_tree_data::gbr_plane_infos());
    all.extend(crate::jpn_tree_data::jpn_plane_infos());
    all.extend(crate::ger_tree_data::ger_plane_infos());
    all
});

/// Default starting aircraft for a fresh Rank I Roguelike campaign.
pub fn default_plane() -> &'static str {
    PLANES[0].id
}

/// Look up an aircraft by its id.
pub fn find(id: &str) -> Option<&'static PlaneInfo> {
    // This is also used by each visible aircraft marker every frame.
    static INDEX: LazyLock<std::collections::HashMap<&str, &PlaneInfo>> =
        LazyLock::new(|| PLANES.iter().map(|p| (p.id, p)).collect());
    INDEX.get(id).copied()
}

/// Authentic War Thunder Rank (`1..=9`) for any aircraft id.
pub fn wt_rank(id: &str) -> u8 {
    if let Some(u) = crate::ussr_tree_data::find_ussr_extra(id) {
        return u.wt_rank;
    }
    if let Some(u) = crate::usa_tree_data::find_usa_extra(id) {
        return u.wt_rank;
    }
    if let Some(u) = crate::gbr_tree_data::find_gbr_extra(id) {
        return u.wt_rank;
    }
    if let Some(u) = crate::jpn_tree_data::find_jpn_extra(id) {
        return u.wt_rank;
    }
    if let Some(u) = crate::ger_tree_data::find_ger_extra(id) {
        return u.wt_rank;
    }
    find(id).map_or(1, |p| p.rarity.rank_num())
}

/// Authentic War Thunder `unit_id` (used for loading official WT tech-tree portraits from `ui/atlases.vromfs.bin`).
pub fn wt_unit_id(id: &str) -> Option<&'static str> {
    crate::ussr_tree_data::find_ussr_extra(id)
        .map(|u| u.wt_unit_id)
        .or_else(|| crate::usa_tree_data::find_usa_extra(id).map(|u| u.wt_unit_id))
        .or_else(|| crate::gbr_tree_data::find_gbr_extra(id).map(|u| u.wt_unit_id))
        .or_else(|| crate::jpn_tree_data::find_jpn_extra(id).map(|u| u.wt_unit_id))
        .or_else(|| crate::ger_tree_data::find_ger_extra(id).map(|u| u.wt_unit_id))
}

/// Chinese display name for a built-in aircraft.
pub fn name_zh(id: &str) -> Option<&'static str> {
    find(id).map(|p| p.name_zh)
}

/// Preserve custom aircraft names and the original English UI.
pub fn display_name(id: &str, cjk: bool) -> &str {
    if cjk { name_zh(id).unwrap_or(id) } else { id }
}

/// True if this aircraft is a jet / rocket aircraft.
pub fn is_jet(id: &str) -> bool {
    crate::ussr_tree_data::find_ussr_extra(id).is_some_and(|u| u.is_jet)
        || crate::usa_tree_data::find_usa_extra(id).is_some_and(|u| u.is_jet)
        || crate::gbr_tree_data::find_gbr_extra(id).is_some_and(|u| u.is_jet)
        || crate::jpn_tree_data::find_jpn_extra(id).is_some_and(|u| u.is_jet)
        || crate::ger_tree_data::find_ger_extra(id).is_some_and(|u| u.is_jet)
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
    // ==================== USA (Full 132-plane 5-line War Thunder Tech Tree · Rank I..IX) ====================
    TechTreeLine {
        nation: "USA",
        line_idx: 0,
        name_zh: crate::usa_tree_data::USA_LINE_0_META.0,
        name_ascii: crate::usa_tree_data::USA_LINE_0_META.1,
        planes: crate::usa_tree_data::USA_LINE_0_PLANES,
    },
    TechTreeLine {
        nation: "USA",
        line_idx: 1,
        name_zh: crate::usa_tree_data::USA_LINE_1_META.0,
        name_ascii: crate::usa_tree_data::USA_LINE_1_META.1,
        planes: crate::usa_tree_data::USA_LINE_1_PLANES,
    },
    TechTreeLine {
        nation: "USA",
        line_idx: 2,
        name_zh: crate::usa_tree_data::USA_LINE_2_META.0,
        name_ascii: crate::usa_tree_data::USA_LINE_2_META.1,
        planes: crate::usa_tree_data::USA_LINE_2_PLANES,
    },
    TechTreeLine {
        nation: "USA",
        line_idx: 3,
        name_zh: crate::usa_tree_data::USA_LINE_3_META.0,
        name_ascii: crate::usa_tree_data::USA_LINE_3_META.1,
        planes: crate::usa_tree_data::USA_LINE_3_PLANES,
    },
    TechTreeLine {
        nation: "USA",
        line_idx: 4,
        name_zh: crate::usa_tree_data::USA_LINE_4_META.0,
        name_ascii: crate::usa_tree_data::USA_LINE_4_META.1,
        planes: crate::usa_tree_data::USA_LINE_4_PLANES,
    },
    // ==================== Germany (Full 120-plane 5-line War Thunder Tech Tree · Rank I..IX) ====================
    TechTreeLine {
        nation: "Germany",
        line_idx: 0,
        name_zh: crate::ger_tree_data::GER_LINE_0_META.0,
        name_ascii: crate::ger_tree_data::GER_LINE_0_META.1,
        planes: crate::ger_tree_data::GER_LINE_0_PLANES,
    },
    TechTreeLine {
        nation: "Germany",
        line_idx: 1,
        name_zh: crate::ger_tree_data::GER_LINE_1_META.0,
        name_ascii: crate::ger_tree_data::GER_LINE_1_META.1,
        planes: crate::ger_tree_data::GER_LINE_1_PLANES,
    },
    TechTreeLine {
        nation: "Germany",
        line_idx: 2,
        name_zh: crate::ger_tree_data::GER_LINE_2_META.0,
        name_ascii: crate::ger_tree_data::GER_LINE_2_META.1,
        planes: crate::ger_tree_data::GER_LINE_2_PLANES,
    },
    TechTreeLine {
        nation: "Germany",
        line_idx: 3,
        name_zh: crate::ger_tree_data::GER_LINE_3_META.0,
        name_ascii: crate::ger_tree_data::GER_LINE_3_META.1,
        planes: crate::ger_tree_data::GER_LINE_3_PLANES,
    },
    TechTreeLine {
        nation: "Germany",
        line_idx: 4,
        name_zh: crate::ger_tree_data::GER_LINE_4_META.0,
        name_ascii: crate::ger_tree_data::GER_LINE_4_META.1,
        planes: crate::ger_tree_data::GER_LINE_4_PLANES,
    },
    // ==================== Great Britain (Full 115-plane 5-line War Thunder Tech Tree · Rank I..IX) ====================
    TechTreeLine {
        nation: "Great Britain",
        line_idx: 0,
        name_zh: crate::gbr_tree_data::GBR_LINE_0_META.0,
        name_ascii: crate::gbr_tree_data::GBR_LINE_0_META.1,
        planes: crate::gbr_tree_data::GBR_LINE_0_PLANES,
    },
    TechTreeLine {
        nation: "Great Britain",
        line_idx: 1,
        name_zh: crate::gbr_tree_data::GBR_LINE_1_META.0,
        name_ascii: crate::gbr_tree_data::GBR_LINE_1_META.1,
        planes: crate::gbr_tree_data::GBR_LINE_1_PLANES,
    },
    TechTreeLine {
        nation: "Great Britain",
        line_idx: 2,
        name_zh: crate::gbr_tree_data::GBR_LINE_2_META.0,
        name_ascii: crate::gbr_tree_data::GBR_LINE_2_META.1,
        planes: crate::gbr_tree_data::GBR_LINE_2_PLANES,
    },
    TechTreeLine {
        nation: "Great Britain",
        line_idx: 3,
        name_zh: crate::gbr_tree_data::GBR_LINE_3_META.0,
        name_ascii: crate::gbr_tree_data::GBR_LINE_3_META.1,
        planes: crate::gbr_tree_data::GBR_LINE_3_PLANES,
    },
    TechTreeLine {
        nation: "Great Britain",
        line_idx: 4,
        name_zh: crate::gbr_tree_data::GBR_LINE_4_META.0,
        name_ascii: crate::gbr_tree_data::GBR_LINE_4_META.1,
        planes: crate::gbr_tree_data::GBR_LINE_4_PLANES,
    },
    // ==================== USSR (Full 131-plane 5-line War Thunder Tech Tree · Rank I..IX) ====================
    TechTreeLine {
        nation: "USSR",
        line_idx: 0,
        name_zh: crate::ussr_tree_data::USSR_LINE_0_META.0,
        name_ascii: crate::ussr_tree_data::USSR_LINE_0_META.1,
        planes: crate::ussr_tree_data::USSR_LINE_0_PLANES,
    },
    TechTreeLine {
        nation: "USSR",
        line_idx: 1,
        name_zh: crate::ussr_tree_data::USSR_LINE_1_META.0,
        name_ascii: crate::ussr_tree_data::USSR_LINE_1_META.1,
        planes: crate::ussr_tree_data::USSR_LINE_1_PLANES,
    },
    TechTreeLine {
        nation: "USSR",
        line_idx: 2,
        name_zh: crate::ussr_tree_data::USSR_LINE_2_META.0,
        name_ascii: crate::ussr_tree_data::USSR_LINE_2_META.1,
        planes: crate::ussr_tree_data::USSR_LINE_2_PLANES,
    },
    TechTreeLine {
        nation: "USSR",
        line_idx: 3,
        name_zh: crate::ussr_tree_data::USSR_LINE_3_META.0,
        name_ascii: crate::ussr_tree_data::USSR_LINE_3_META.1,
        planes: crate::ussr_tree_data::USSR_LINE_3_PLANES,
    },
    TechTreeLine {
        nation: "USSR",
        line_idx: 4,
        name_zh: crate::ussr_tree_data::USSR_LINE_4_META.0,
        name_ascii: crate::ussr_tree_data::USSR_LINE_4_META.1,
        planes: crate::ussr_tree_data::USSR_LINE_4_PLANES,
    },
    // ==================== Japan (Full 104-plane 5-line War Thunder Tech Tree · Rank I..IX) ====================
    TechTreeLine {
        nation: "Japan",
        line_idx: 0,
        name_zh: crate::jpn_tree_data::JPN_LINE_0_META.0,
        name_ascii: crate::jpn_tree_data::JPN_LINE_0_META.1,
        planes: crate::jpn_tree_data::JPN_LINE_0_PLANES,
    },
    TechTreeLine {
        nation: "Japan",
        line_idx: 1,
        name_zh: crate::jpn_tree_data::JPN_LINE_1_META.0,
        name_ascii: crate::jpn_tree_data::JPN_LINE_1_META.1,
        planes: crate::jpn_tree_data::JPN_LINE_1_PLANES,
    },
    TechTreeLine {
        nation: "Japan",
        line_idx: 2,
        name_zh: crate::jpn_tree_data::JPN_LINE_2_META.0,
        name_ascii: crate::jpn_tree_data::JPN_LINE_2_META.1,
        planes: crate::jpn_tree_data::JPN_LINE_2_PLANES,
    },
    TechTreeLine {
        nation: "Japan",
        line_idx: 3,
        name_zh: crate::jpn_tree_data::JPN_LINE_3_META.0,
        name_ascii: crate::jpn_tree_data::JPN_LINE_3_META.1,
        planes: crate::jpn_tree_data::JPN_LINE_3_PLANES,
    },
    TechTreeLine {
        nation: "Japan",
        line_idx: 4,
        name_zh: crate::jpn_tree_data::JPN_LINE_4_META.0,
        name_ascii: crate::jpn_tree_data::JPN_LINE_4_META.1,
        planes: crate::jpn_tree_data::JPN_LINE_4_PLANES,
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

/// Roman numeral rank tag (`I 级` .. `IX 级`).
pub fn rank_label(rank: u8, cjk: bool) -> &'static str {
    match (rank, cjk) {
        (1, true) => "I 级",
        (2, true) => "II 级",
        (3, true) => "III 级",
        (4, true) => "IV 级",
        (5, true) => "V 级",
        (6, true) => "VI 级",
        (7, true) => "VII 级",
        (8, true) => "VIII 级",
        (_, true) => "IX 级",
        (1, false) => "Rank I",
        (2, false) => "Rank II",
        (3, false) => "Rank III",
        (4, false) => "Rank IV",
        (5, false) => "Rank V",
        (6, false) => "Rank VI",
        (7, false) => "Rank VII",
        (8, false) => "Rank VIII",
        (_, false) => "Rank IX",
    }
}

#[cfg(test)]
mod name_tests {
    use super::*;
    #[test]
    fn chinese_names_cover_the_roster_and_keep_variants_distinct() {
        let mut names = std::collections::HashSet::new();
        for p in PLANES.iter() {
            let label = display_name(p.id, true);
            assert!(label.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)), "{}", p.id);
            assert!(names.insert((p.nation, label)), "duplicate {label}");
            assert_eq!(display_name(p.id, false), p.id);
            assert_eq!(find(p.id).unwrap().name_zh, label);
            assert!(!p.description_zh.is_empty(), "{}", p.id);
            assert!(!p.description_zh.contains("): "), "{}", p.id);
        }
        assert_eq!(display_name("P-36A Hawk", true), "P-36A 鹰");
        assert_eq!(display_name("Fw 190 A-5/U12", true), "Fw 190 A-5/U12 百舌鸟");
        assert_eq!(display_name("F-14B", true), "F-14B 雄猫");
        assert_eq!(display_name("Custom P-36A", true), "Custom P-36A");
    }
}
