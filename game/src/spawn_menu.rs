//! Aircraft selection menu with War Thunder flight specs and Champion AI
//! self-play tactical dossiers.
//!
//! In default single-player instant-combat mode (P1-01), the game skips this
//! menu on launch so the player enters combat in under 1 second. Press `Esc`
//! -> "Change plane" (更换机型) anytime to inspect each aircraft's WT flight
//! characteristics, read our 99,480-fight self-play Champion AI verdict, and
//! immediately deploy into combat with the chosen aircraft.

use bevy::prelude::*;
use bevy::window::{PrimaryWindow, Window};
use openthunder::protocol::ClientMessage;
use openthunder::settings::Settings;

use crate::ai::NameplateFont;
use crate::aircraft::{Aircraft, AircraftRegistry, AircraftSpec, PlayerControlled, spawn_aircraft};
use crate::damage::DamageModel;
use crate::flight::MouseAim;
use crate::net::NetClient;
use crate::ui_theme::*;
use crate::roguelike_ui::{air_art::{Stationery,Print,painting},poster::{self,at,block,sprite}};
#[derive(Component)]
struct DossierPrint;

/// True while the player is choosing a plane.
#[derive(Resource, Default)]
pub struct SpawnState {
    pub choosing: bool,
    pub selected: usize,
    /// Nation filter: `0=All`, `1=USSR`, `2=USA`, `3=Germany`, `4=Great Britain`, `5=Japan`.
    pub nation_filter: usize,
}

const NATION_FILTERS: [(&str, &str, Option<&str>); 6] = [
    ("全部", "ALL", None),
    ("苏系", "USSR", Some("USSR")),
    ("美系", "USA", Some("USA")),
    ("德系", "GER", Some("Germany")),
    ("英系", "GBR", Some("Great Britain")),
    ("日系", "JPN", Some("Japan")),
];

fn filtered_indices(registry: &AircraftRegistry, filter_idx: usize) -> Vec<usize> {
    let target_nation = NATION_FILTERS
        .get(filter_idx)
        .and_then(|&(_, _, n)| n);
    registry
        .specs
        .iter()
        .enumerate()
        .filter(|(_, s)| match target_nation {
            None => true,
            Some(nat) => openthunder::planes::find(&s.name).is_some_and(|p| p.nation == nat),
        })
        .map(|(i, _)| i)
        .collect()
}

/// Request raised when the player picks a plane in instant-combat mode so the
/// encounter manager spawns both player and AI cleanly in the air.
#[derive(Resource, Default)]
pub struct PendingPlaneSwitch(pub Option<String>);

#[derive(Component)]
struct SpawnRoot;

#[derive(Component)]
struct SpawnItem;

#[derive(Component)]
struct SpawnRow(usize);

#[derive(Component)]
struct SpawnTitle;

#[derive(Component)]
struct SpawnSubtitle;

#[derive(Component)]
struct SpawnDossierHeader;

#[derive(Component)]
struct SpawnDossierStats;

#[derive(Component)]
struct SpawnDossierAiVerdict;

#[derive(Component)]
struct SpawnDossierTactics;

/// Empirical aircraft dossier derived from War Thunder 2.61.0.11 FMs +
/// 99,480-match 6-DoF multi-aircraft self-play Champion training.
pub struct PlaneTacticalBrief {
    pub nation_zh: &'static str,
    pub role_zh: &'static str,
    pub role_ascii: &'static str,
    pub ai_verdict_zh: &'static str,
    pub ai_verdict_ascii: &'static str,
    pub tactics_zh: &'static str,
    pub tactics_ascii: &'static str,
}

pub fn tactical_brief(plane_name: &str) -> PlaneTacticalBrief {
    if let Some(u) = openthunder::ussr_tree_data::find_ussr_extra(plane_name) {
        if u.is_jet {
            if u.mach_max >= 1.75 {
                return PlaneTacticalBrief {
                    nation_zh: "苏系",
                    role_zh: "现代超音速加力喷气战机",
                    role_ascii: "Supersonic Afterburning Soviet Jet",
                    ai_verdict_zh: "战雷原版拆包超音速喷气机: 真实战雷气动、涡扇加力推力与高马赫红线，内置战雷3D加力尾焰、AL-31/涡喷发动机音效及GSh机炮。",
                    ai_verdict_ascii: "Unpacked WT Supersonic Jet: real thrust/afterburner curve, 3D afterburner cones & authentic Soviet jet audio.",
                    tactics_zh: "推荐打法: 按住 Shift 开启加力燃烧室突破音障，保持高速能量切入并用高射速机炮精准短点。",
                    tactics_ascii: "Tactics: Engage WEP afterburner past Mach 1; dictate vertical energy & snap-shoot with high-RoF cannons.",
                };
            } else if u.is_assault || u.is_bomber {
                return PlaneTacticalBrief {
                    nation_zh: "苏系",
                    role_zh: "苏军喷气强击 / 战术轰炸机",
                    role_ascii: "Soviet Jet Attacker / Strike Aircraft",
                    ai_verdict_zh: "战雷原版拆包苏系喷气攻击机: 坚固高生存机体与重型前射航炮，配战雷涡喷引擎音效与可动气动舵面。",
                    ai_verdict_ascii: "Unpacked WT Soviet Jet Striker: rugged airframe, heavy forward cannons & real WT turbojet audio.",
                    tactics_zh: "推荐打法: 善用喷气高速突防与重炮火力，保持速度避免陷入低速缠斗。",
                    tactics_ascii: "Tactics: Exploit jet speed & heavy cannons; stay fast and avoid slow turnfights.",
                };
            } else {
                return PlaneTacticalBrief {
                    nation_zh: "苏系",
                    role_zh: "冷战初期苏系喷气截击机",
                    role_ascii: "Early Cold War Soviet Jet Fighter",
                    ai_verdict_zh: "战雷原版拆包苏系一代/二代喷气机: 迅猛高速爬升与大口径23mm/37mm机炮，搭配战雷原声涡喷与高空高速气动。",
                    ai_verdict_ascii: "Unpacked WT Early Soviet Jet: brisk high-speed climb & heavy 23mm/37mm cannons with WT jet audio.",
                    tactics_zh: "推荐打法: 保持600+ km/h高速能量打垂直大回环，贴近用大口径轴炮一击解体敌机。",
                    tactics_ascii: "Tactics: Stay above 600 km/h in vertical energy loops; close in for devastating heavy-cannon bursts.",
                };
            }
        } else if u.is_bomber {
            return PlaneTacticalBrief {
                nation_zh: "苏系",
                role_zh: "苏军双发/四发重型轰炸机",
                role_ascii: "Soviet Multi-Engine Bomber",
                ai_verdict_zh: "战雷原版拆包苏系轰炸机: 完整多发螺旋桨动画、真实翼展气动与抗打击大型机体，已配置可操控前射防卫火力。",
                ai_verdict_ascii: "Unpacked WT Soviet Bomber: multi-prop animations, authentic heavy airframe & playable gunnery.",
                tactics_zh: "推荐打法: 善用高机体耐久稳健巡航迎敌，预判提前量用密集火力压制迫近截击机。",
                tactics_ascii: "Tactics: Use high structural durability and steady flight paths to hammer approaching interceptors.",
            };
        } else if u.is_assault {
            return PlaneTacticalBrief {
                nation_zh: "苏系",
                role_zh: "苏军装甲强击机 (飞行坦克)",
                role_ascii: "Soviet Armored Stormovik Attacker",
                ai_verdict_zh: "战雷原版拆包苏系强击机: 重甲高耐久与恐怖前射20/23/37mm航炮组合，中低空瞬时转向稳健且迎头对射极强。",
                ai_verdict_ascii: "Unpacked WT Soviet Stormovik: armored high-HP hull with devastating 20/23/37mm forward cannons.",
                tactics_zh: "推荐打法: 发挥装甲与重炮优势果断迎头截射，善用低速大襟翼瞬转反咬敌机。",
                tactics_ascii: "Tactics: Dominate head-ons with heavy armor & cannons; use flaps for sharp defensive reversals.",
            };
        } else if u.is_biplane {
            return PlaneTacticalBrief {
                nation_zh: "苏系",
                role_zh: "苏军早期双翼超轻格斗机",
                role_ascii: "Soviet Early Biplane Turnfighter",
                ai_verdict_zh: "战雷原版拆包苏系双翼战机: 超轻翼载原地掉头与高射速四挺机枪弹幕，近距狗斗几乎无人能及。",
                ai_verdict_ascii: "Unpacked WT Soviet Biplane: ultra-light wing loading & rapid quad-MG firepower in tight turns.",
                tactics_zh: "推荐打法: 拖入低速近距盘旋咬死六点持续扫射，切忌高速大俯冲。",
                tactics_ascii: "Tactics: Force tight low-speed turnfights and hose hostile sixes; avoid steep high-speed dives.",
            };
        } else {
            return PlaneTacticalBrief {
                nation_zh: "苏系",
                role_zh: "苏军二战活塞主力战斗机",
                role_ascii: "Soviet WWII Piston Fighter",
                ai_verdict_zh: "战雷原版拆包苏系战斗机: 真实战雷空战质量、翼面积、动力与全机鼻轴炮武装，中低空加速与格斗极度均衡。",
                ai_verdict_ascii: "Unpacked WT Soviet Fighter: authentic WT mass, wing area, power & centerline cannon armament.",
                tactics_zh: "推荐打法: 把握4000m以下中低空动力优势打持续能量格斗，靠机鼻轴炮精准点射要害。",
                tactics_ascii: "Tactics: Own low-to-medium altitudes with strong acceleration and pinpoint centerline gunnery.",
            };
        }
    }
    if let Some(u) = openthunder::usa_tree_data::find_usa_extra(plane_name) {
        if u.id.contains("A-10") {
            return PlaneTacticalBrief {
                nation_zh: "美系",
                role_zh: "美军钛合金浴缸近距攻击机 (疣猪)",
                role_ascii: "USAF A-10 Warthog Close Air Support Jet",
                ai_verdict_zh: "战雷原版拆包A-10疣猪: 搭载传奇30mm GAU-8/A复仇者七管转管航炮与TF34高涵道涡扇引擎原声，厚重抗打击机身配合恐怖火力撕碎一切目标。",
                ai_verdict_ascii: "Unpacked WT A-10 Warthog: 30mm GAU-8/A Avenger rotary cannon, authentic TF34 turbofan whine & rugged hull.",
                tactics_zh: "推荐打法: 善用低速大升力平直翼切入内弯，迎头或咬尾短点GAU-8/A一瞬间融化敌机。",
                tactics_ascii: "Tactics: Exploit low-speed straight-wing turn authority and shred targets with GAU-8/A bursts.",
            };
        } else if u.is_jet {
            if u.mach_max >= 1.65 {
                return PlaneTacticalBrief {
                    nation_zh: "美系",
                    role_zh: "美军现代超音速加力喷气战机",
                    role_ascii: "Supersonic Afterburning US Jet Fighter",
                    ai_verdict_zh: "战雷原版拆包美系超音速战机: 完整战雷气动、涡扇加力燃烧室、3D加力尾焰、F-14/美军喷气引擎原声及M61A1火神六管转管炮。",
                    ai_verdict_ascii: "Unpacked WT Supersonic US Jet: real thrust/afterburner curve, 3D burner cones, US jet audio & M61 Vulcan.",
                    tactics_zh: "推荐打法: 按住 Shift 开启全加力抢占高空与高速能量，俯冲切入并用M61A1高射速转管炮一击制胜。",
                    tactics_ascii: "Tactics: Engage WEP afterburner to own speed & altitude; slash through with blazing M61A1 bursts.",
                };
            } else if u.is_assault || u.is_bomber {
                return PlaneTacticalBrief {
                    nation_zh: "美系",
                    role_zh: "美军喷气攻击机 / 战术轰炸机",
                    role_ascii: "US Jet Attacker / Tactical Bomber",
                    ai_verdict_zh: "战雷原版拆包美系喷气强击平台: 具备强劲低空高速突防能力与高射速20/25/30mm前射航炮，搭配战雷原声涡喷与完整可动气动舵面。",
                    ai_verdict_ascii: "Unpacked WT US Jet Striker: brisk low-alt penetration, rapid 20/25/30mm cannons & authentic WT jet audio.",
                    tactics_zh: "推荐打法: 保持高速直线突袭与高悠悠重整，避免陷入低速持续绕圈。",
                    tactics_ascii: "Tactics: Keep speed high in slashing attack runs; avoid prolonged low-speed turnfights.",
                };
            } else {
                return PlaneTacticalBrief {
                    nation_zh: "美系",
                    role_zh: "美军冷战喷气战斗机 / 舰载截击机",
                    role_ascii: "Cold War US Jet Fighter / Naval Interceptor",
                    ai_verdict_zh: "战雷原版拆包美系冷战喷气机: 迅猛高速滚转与存能表现，配备高射速M3勃朗宁或20mm机炮与战雷原声喷气动力。",
                    ai_verdict_ascii: "Unpacked WT Cold War US Jet: crisp high-speed roll & energy retention with rapid M3 .50s or 20mm cannons.",
                    tactics_zh: "推荐打法: 保持650+ km/h巡航速度打垂直大回环与高速滚转切入，持续能量压制对手。",
                    tactics_ascii: "Tactics: Maintain 650+ km/h in vertical sweeps and high-speed rolling cuts.",
                };
            }
        } else if u.is_bomber {
            return PlaneTacticalBrief {
                nation_zh: "美系",
                role_zh: "美军空中堡垒 / 战略轰炸机",
                role_ascii: "US Multi-Engine Strategic Bomber",
                ai_verdict_zh: "战雷原版拆包美系多发轰炸机: 完整多发星型螺旋桨动画、超大翼展真实气动与超高机体结构耐久，已配置可操控前射防卫机枪。",
                ai_verdict_ascii: "Unpacked WT US Heavy Bomber: multi-prop animations, authentic heavy airframe & rugged defensive fire.",
                tactics_zh: "推荐打法: 发挥重型轰炸机超高耐久与稳健飞行姿态，迎头压制来袭截击机群。",
                tactics_ascii: "Tactics: Use heavy structural durability and steady aim to suppress incoming interceptors.",
            };
        } else if u.is_assault {
            return PlaneTacticalBrief {
                nation_zh: "美系",
                role_zh: "美军俯冲轰炸 / 对地强击机",
                role_ascii: "US Naval Dive Bomber / Heavy Attacker",
                ai_verdict_zh: "战雷原版拆包美系强击机: 坚固耐打星型机身搭载密集.50机枪或大口径20/37/75mm前射炮组，低空瞬时转向稳健且火力凶猛。",
                ai_verdict_ascii: "Unpacked WT US Attacker: sturdy airframe with heavy .50 cal or 20/37/75mm forward firepower.",
                tactics_zh: "推荐打法: 善用坚固机体与大口径前射火力迎头截击，拉大襟翼做低速防御反杀。",
                tactics_ascii: "Tactics: Punish head-ons with heavy nose armament and use flaps for tight defensive turns.",
            };
        } else if u.is_biplane {
            return PlaneTacticalBrief {
                nation_zh: "美系",
                role_zh: "美军战前舰载双翼格斗机",
                role_ascii: "US Navy Interwar Biplane Fighter",
                ai_verdict_zh: "战雷原版拆包美系双翼机: 超轻翼载配合敏捷滚转与稳定机鼻火力，近距低速缠斗极易绕进对手内圈。",
                ai_verdict_ascii: "Unpacked WT US Biplane: light wing loading & crisp agility for tight low-speed dogfights.",
                tactics_zh: "推荐打法: 主动拉近拖入低速水平盘旋咬死六点持续输出，避免高速大俯冲。",
                tactics_ascii: "Tactics: Pull targets into tight low-speed turns and stay glued to their six.",
            };
        } else {
            return PlaneTacticalBrief {
                nation_zh: "美系",
                role_zh: "美军二战高速能量主力战机",
                role_ascii: "US WWII High-Speed Energy Fighter",
                ai_verdict_zh: "战雷原版拆包美系战机: 真实战雷空战质量、大马力星型/液冷引擎与充足.50/20mm备弹，高速俯冲红线与中远距火力压制极强。",
                ai_verdict_ascii: "Unpacked WT US Fighter: authentic WT mass, high dive Vne & abundant .50 cal / 20mm firepower.",
                tactics_zh: "推荐打法: 保持高速能量打BZ俯冲截击与高悠悠，善用平直弹道中远距精准点射。",
                tactics_ascii: "Tactics: Stay fast with Boom-and-Zoom passes and flat-shooting medium-range bursts.",
            };
        }
    }
    if let Some(u) = openthunder::gbr_tree_data::find_gbr_extra(plane_name) {
        if u.id.contains("Typhoon FGR") || u.id.contains("Typhoon (AESA)") || u.id.contains("JAS39") {
            return PlaneTacticalBrief {
                nation_zh: "英系",
                role_zh: "皇家空军鸭式三角翼四代半超音速战机",
                role_ascii: "RAF Canard-Delta 4.5-Gen Supersonic Fighter",
                ai_verdict_zh: "战雷原版拆包欧洲台风/鹰狮战机: 配备EJ200/RM12原版加力引擎与尾焰、极高推重比与27mm毛瑟BK-27高初速转膛机炮，超音速加速与瞬时盘旋兼备。",
                ai_verdict_ascii: "Unpacked WT Eurofighter/Gripen: authentic Typhoon EJ200 jet & afterburner audio, extreme T/W & 27mm BK-27.",
                tactics_zh: "推荐打法: 全加力压制垂直能量并善用鸭翼大迎角瞬转切入射击窗口，BK-27短点即可摧毁目标。",
                tactics_ascii: "Tactics: Dominate vertical energy on full burner and snap-turn with canard authority for 27mm kills.",
            };
        } else if u.id.contains("Harrier") {
            return PlaneTacticalBrief {
                nation_zh: "英系",
                role_zh: "英国垂直起降矢量喷气强击机 (鹞式)",
                role_ascii: "British V/STOL Harrier Jet Fighter-Bomber",
                ai_verdict_zh: "战雷原版拆包英系鹞式战机: 佩加索斯大推力涡扇引擎带来惊人低空加速与爬升率，搭载30mm ADEN或25mm ADEN 25转膛航炮火力凶猛。",
                ai_verdict_ascii: "Unpacked WT British Harrier: monstrous Pegasus low-alt thrust-to-weight & rapid 30mm/25mm ADEN cannons.",
                tactics_zh: "推荐打法: 利用超高推重比打垂直能量压制与低空高速切入，贴近用ADEN转膛炮瞬间击溃敌机。",
                tactics_ascii: "Tactics: Exploit monstrous low-alt acceleration and shred targets inside 600m with ADEN cannons.",
            };
        } else if u.is_jet {
            if u.mach_max >= 1.65 {
                return PlaneTacticalBrief {
                    nation_zh: "英系",
                    role_zh: "皇家空军超音速加力喷气战机",
                    role_ascii: "RAF Supersonic Afterburning Jet",
                    ai_verdict_zh: "战雷原版拆包英系超音速喷气机: 真实战雷高速气动与加力燃烧室推力，配备3D加力尾焰、战雷原声喷气音效与高初速机炮。",
                    ai_verdict_ascii: "Unpacked WT Supersonic RAF Jet: authentic supersonic FM, 3D afterburner & heavy rotary/revolver cannons.",
                    tactics_zh: "推荐打法: 按住 Shift 开启全加力抢占速度与高度，高速切入用密集航炮短点终结战斗。",
                    tactics_ascii: "Tactics: Engage full afterburner to dictate speed & altitude; strike in high-speed passes.",
                };
            } else if u.is_assault || u.is_bomber {
                return PlaneTacticalBrief {
                    nation_zh: "英系",
                    role_zh: "英军喷气攻击 / 战术轰炸机",
                    role_ascii: "British Jet Attacker / Bomber",
                    ai_verdict_zh: "战雷原版拆包英系喷气强击与堪培拉/掠夺者平台: 坚固耐打结构配合强劲喷气巡航速度与20/30mm航炮武装。",
                    ai_verdict_ascii: "Unpacked WT British Jet Striker/Bomber: durable hull, brisk jet speed & punchy 20mm/30mm cannons.",
                    tactics_zh: "推荐打法: 善用高速直线突袭与能量拉高重整，避免低速纠缠。",
                    tactics_ascii: "Tactics: Keep speed high in straight slashing passes and zoom climbs.",
                };
            } else {
                return PlaneTacticalBrief {
                    nation_zh: "英系",
                    role_zh: "皇家空军冷战喷气战斗机",
                    role_ascii: "Cold War RAF / Fleet Air Arm Jet Fighter",
                    ai_verdict_zh: "战雷原版拆包英系早期/冷战喷气机: 流星/吸血鬼/猎人/海鹰一脉相承的优雅盘旋与4门西斯帕诺/ADEN集中机鼻火力。",
                    ai_verdict_ascii: "Unpacked WT Cold War British Jet: graceful turn handling paired with 4x nose Hispano/ADEN firepower.",
                    tactics_zh: "推荐打法: 保持600+ km/h高速巡航，靠机鼻四联航炮中近距精准点射一击制胜。",
                    tactics_ascii: "Tactics: Hold 600+ km/h energy and hammer targets with concentrated 4x nose cannon bursts.",
                };
            }
        } else if u.is_bomber {
            return PlaneTacticalBrief {
                nation_zh: "英系",
                role_zh: "皇家空军多发重型轰炸机",
                role_ascii: "RAF Multi-Engine Heavy Bomber",
                ai_verdict_zh: "战雷原版拆包英系兰开斯特/哈利法克斯/惠灵顿轰炸机: 原版兰开斯特四发梅林音效、完整多发螺旋桨动画与超高结构耐久。",
                ai_verdict_ascii: "Unpacked WT RAF Bomber: authentic Lancaster 4x Merlin audio, multi-prop animations & heavy durability.",
                tactics_zh: "推荐打法: 发挥重型机体超高耐久稳健飞航，用密集防卫机枪弹幕压制来袭截击机。",
                tactics_ascii: "Tactics: Leverage high structural HP and steady defensive fire against interceptors.",
            };
        } else if u.is_assault {
            return PlaneTacticalBrief {
                nation_zh: "英系",
                role_zh: "英军双发重战 / 强击截击机",
                role_ascii: "British Twin-Engine Heavy Fighter / Attacker",
                ai_verdict_zh: "战雷原版拆包蚊式/英俊战士/大黄蜂重型战机: 双发澎湃动力配四门机鼻20mm西斯帕诺或57mm莫林斯/40mm维克斯重炮，迎头毁伤极其恐怖。",
                ai_verdict_ascii: "Unpacked WT British Heavy Fighter: twin-engine power with nose 4x 20mm Hispanos or 40mm/57mm cannons.",
                tactics_zh: "推荐打法: 善用机鼻集中重炮火力果断迎头截射，保持速度打高悠悠避免低速死缠。",
                tactics_ascii: "Tactics: Dominate head-ons with concentrated nose cannons and maintain speed in sweeping passes.",
            };
        } else if u.is_biplane {
            return PlaneTacticalBrief {
                nation_zh: "英系",
                role_zh: "皇家空军 / 舰队航空兵双翼格斗机",
                role_ascii: "RAF / Fleet Air Arm Biplane Turnfighter",
                ai_verdict_zh: "战雷原版拆包英系狂怒/猎手/海斗士/剑鱼双翼机: 超大双翼升力实现极小盘旋半径，搭配战雷原声.303维克斯机枪近身缠斗无往不利。",
                ai_verdict_ascii: "Unpacked WT British Biplane: tightest turn radius with authentic .303 Vickers machine gun fire.",
                tactics_zh: "推荐打法: 拖入低速水平绕圈粘死敌机六点持续扫射，避免高速大角度俯冲。",
                tactics_ascii: "Tactics: Force tight low-speed turnfights and glue to bandit tails.",
            };
        } else {
            return PlaneTacticalBrief {
                nation_zh: "英系",
                role_zh: "皇家空军主力活塞战斗机",
                role_ascii: "RAF / Fleet Air Arm WWII Piston Fighter",
                ai_verdict_zh: "战雷原版拆包英系喷火/海喷/飓风/海怒战机: 真实战雷梅林/格里芬/星型动力与原版声浪，兼顾优雅盘旋敏捷与高初速西斯帕诺航炮火力。",
                ai_verdict_ascii: "Unpacked WT British Fighter: authentic Merlin/Griffon/radial audio, crisp turn agility & Hispano punch.",
                tactics_zh: "推荐打法: 中低速切内弯压制重型对手，借西斯帕诺平直弹道中距截射要害。",
                tactics_ascii: "Tactics: Out-turn heavy fighters at medium speed and snipe with flat-shooting 20mm Hispanos.",
            };
        }
    }
    if let Some(u) = openthunder::jpn_tree_data::find_jpn_extra(plane_name) {
        if u.id == "Ki-200" {
            return PlaneTacticalBrief {
                nation_zh: "日系",
                role_zh: "日系无尾火箭动力截击机 (秋水)",
                role_ascii: "Japanese Rocket-Powered Interceptor (Shusui)",
                ai_verdict_zh: "战雷原版拆包秋水火箭战机: 搭载原版火箭发动机轰鸣与极端推重比，几乎垂直爬升并配备双30mm五式重炮瞬间解体敌机。",
                ai_verdict_ascii: "Unpacked WT Ki-200 Shusui: authentic rocket motor roar, vertical climb & twin 30mm Type 5 cannons.",
                tactics_zh: "推荐打法: 发挥逆天火箭推重比打极致垂直大回环，俯冲贴近用30mm重炮一击必杀。",
                tactics_ascii: "Tactics: Dominate vertically with rocket thrust and erase targets with twin 30mm snapshots.",
            };
        } else if u.id == "J7W1" {
            return PlaneTacticalBrief {
                nation_zh: "日系",
                role_zh: "日系后推鸭式高空截击机 (震电)",
                role_ascii: "Japanese Canard-Pusher Interceptor (Shinden)",
                ai_verdict_zh: "战雷原版拆包震电鸭翼推进式战机: 机鼻集中四门30mm五式机炮零交汇误差，高空极速与俯冲红线极佳，迎头对射近乎无敌。",
                ai_verdict_ascii: "Unpacked WT J7W1 Shinden: iconic canard-pusher layout with 4x nose 30mm Type 5 cannons.",
                tactics_zh: "推荐打法: 善用高速俯冲与机鼻四门30mm迎头截击，保持高速切忌陷入低速绕圈。",
                tactics_ascii: "Tactics: Pure high-speed BnZ & lethal 4x30mm head-ons; never slow-turnfight.",
            };
        } else if u.is_jet {
            if u.mach_max >= 1.70 {
                return PlaneTacticalBrief {
                    nation_zh: "日系",
                    role_zh: "空自 / 东盟现代超音速加力战机",
                    role_ascii: "JASDF / ASEAN Supersonic Afterburning Jet",
                    ai_verdict_zh: "战雷原版拆包日系超音速战机 (F-15J/F-2A/F-4EJ/F-16AJ/T-2/苏-30MKM): 真实战雷加力推力、3D尾焰、F-4EJ/涡扇原声及火神/GSh/BK-27航炮。",
                    ai_verdict_ascii: "Unpacked WT Supersonic Japan Jet: real afterburner thrust, 3D cones & authentic jet/cannon audio.",
                    tactics_zh: "推荐打法: 按住 Shift 全加力掌控高空高速主动权，切入窗口用高射速航炮精准短点。",
                    tactics_ascii: "Tactics: Engage WEP afterburner to dictate speed & vertical energy; finish with rapid cannon bursts.",
                };
            } else {
                return PlaneTacticalBrief {
                    nation_zh: "日系",
                    role_zh: "战后喷气截击 / 对地支援机",
                    role_ascii: "Post-War Jet Fighter / Strike Aircraft",
                    ai_verdict_zh: "战雷原版拆包日系橘花/佩刀/阿尔法喷气/天鹰喷气平台: 敏捷高速滚转配合原版喷气声浪与集中机鼻火力。",
                    ai_verdict_ascii: "Unpacked WT Post-War Jet: agile high-speed handling with WT jet audio & punchy nose armament.",
                    tactics_zh: "推荐打法: 保持600+ km/h巡航能量打高速掠袭与垂直高悠悠。",
                    tactics_ascii: "Tactics: Keep speed above 600 km/h for slashing passes and vertical sweeps.",
                };
            }
        } else if u.is_bomber {
            return PlaneTacticalBrief {
                nation_zh: "日系",
                role_zh: "日系多发重型轰炸机 / 舰攻 / 水上飞行艇",
                role_ascii: "Japanese Bomber / Flying Boat / Carrier Attacker",
                ai_verdict_zh: "战雷原版拆包连山/深山/二式大艇/一式陆攻/流星平台: 完整多发螺旋桨动画与大翼展气动，已配置前射防卫/俯冲火力。",
                ai_verdict_ascii: "Unpacked WT Japanese Bomber/Flying Boat: multi-prop animation, wide-span FM & playable gunnery.",
                tactics_zh: "推荐打法: 借大型机体稳健航线与防卫火力压制来袭截击机，流星/彗星亦可俯冲切入空战。",
                tactics_ascii: "Tactics: Hold steady flight paths to hammer interceptors; agile dive bombers can slash opportunistically.",
            };
        } else if u.is_assault {
            return PlaneTacticalBrief {
                nation_zh: "日系",
                role_zh: "日系大口径双发重型截击机",
                role_ascii: "Japanese Heavy Twin-Engine Cannon Interceptor",
                ai_verdict_zh: "战雷原版拆包屠龙/Ki-102/Ki-109/Ki-93双发重战: 搭载37mm/57mm/75mm战雷原声巨炮，一发高爆弹即可瞬间撕碎任何目标。",
                ai_verdict_ascii: "Unpacked WT Japanese Heavy Interceptor: twin-engine frame carrying devastating 37/57/75mm cannons.",
                tactics_zh: "推荐打法: 善用双发爬升抢占高空势能，近距稳准预判提前量用大口径机鼻巨炮一击必杀。",
                tactics_ascii: "Tactics: Climb high and line up clean close-range shots with massive nose cannons.",
            };
        } else if u.is_biplane {
            return PlaneTacticalBrief {
                nation_zh: "日系",
                role_zh: "九五式双翼 / 零式水观超轻格斗机",
                role_ascii: "Japanese Ultralight Biplane Turnfighter",
                ai_verdict_zh: "战雷原版拆包日系双翼轻战: 极致轻盈翼载实现原地掉头级盘旋半径，近距低速狗斗轻松咬死对手六点。",
                ai_verdict_ascii: "Unpacked WT Japanese Biplane: featherweight wing loading for effortless low-speed turnfights.",
                tactics_zh: "推荐打法: 强迫敌机进入低速近距绕圈，贴死尾部持续扫射座舱与引擎。",
                tactics_ascii: "Tactics: Drag every opponent into slow turning circles and hose their six.",
            };
        } else {
            return PlaneTacticalBrief {
                nation_zh: "日系",
                role_zh: "日系轻量化高机动主力战机",
                role_ascii: "Japanese High-Agility WWII Fighter",
                ai_verdict_zh: "战雷原版拆包零战/烈风/雷电/紫电/飞燕/五式战/疾风: 真实战雷低翼载气动、星型/液冷原声引擎及20mm九九式/Ho-5航炮。",
                ai_verdict_ascii: "Unpacked WT Japanese Fighter: authentic low wing loading, radial/inline audio & lethal 20mm cannons.",
                tactics_zh: "推荐打法: 发挥极佳瞬盘与爬升优势抢占内圈，用20mm机炮近中距精准短点终结对手。",
                tactics_ascii: "Tactics: Seize the inside turn circle with superior agility and finish cleanly with 20mm bursts.",
            };
        }
    }
    if let Some(u) = openthunder::ger_tree_data::find_ger_extra(plane_name) {
        if u.id.starts_with("Me 163") {
            return PlaneTacticalBrief {
                nation_zh: "德系",
                role_zh: "德军无尾火箭动力截击机 (彗星)",
                role_ascii: "Luftwaffe Rocket-Powered Interceptor (Komet)",
                ai_verdict_zh: "战雷原版拆包Me 163彗星火箭战机: 搭载原版火箭发动机咆哮与逆天推重比，近乎垂直爬升并配备双30mm MK 108或20mm MG 151高爆航炮。",
                ai_verdict_ascii: "Unpacked WT Me 163 Komet: authentic rocket motor roar, vertical climb & lethal 30mm/20mm firepower.",
                tactics_zh: "推荐打法: 借极端推重比打垂直能量陷阱，高速掠袭用双炮短点瞬间解体敌机。",
                tactics_ascii: "Tactics: Dictate vertical energy with rocket thrust and shred targets in slashing bursts.",
            };
        } else if u.id.starts_with("Ho 229") {
            return PlaneTacticalBrief {
                nation_zh: "德系",
                role_zh: "德军全飞翼喷气隐身原型机 (蝙蝠)",
                role_ascii: "Luftwaffe Flying-Wing Jet Fighter (Horten)",
                ai_verdict_zh: "战雷原版拆包Ho 229飞翼喷气战机: 无尾飞翼带来超低翼载与惊人水平瞬盘，内置双30mm MK 103高初速穿甲高爆炮一轮即可撕碎目标。",
                ai_verdict_ascii: "Unpacked WT Ho 229 V3: iconic flying wing with outrageous turn rate & twin 30mm MK 103 cannons.",
                tactics_zh: "推荐打法: 发挥中高速逆天水平盘旋半径切入内弯，用双30mm MK 103高初速连射终结对手。",
                tactics_ascii: "Tactics: Out-turn nearly every jet on the deck and hammer them with twin high-velocity 30mm MK 103s.",
            };
        } else if u.id.starts_with("EF-2000") {
            return PlaneTacticalBrief {
                nation_zh: "德系",
                role_zh: "德国空军欧洲台风四代半超音速战机",
                role_ascii: "Luftwaffe Eurofighter EF-2000 4.5-Gen Jet",
                ai_verdict_zh: "战雷原版拆包德国空军EF-2000台风: 配备EJ200双发加力原声与3D尾焰、2.46马赫红线、鸭翼大迎角瞬转及27mm毛瑟BK-27转膛炮。",
                ai_verdict_ascii: "Unpacked WT Luftwaffe EF-2000: authentic EJ200 jet & afterburner audio, Mach 2.46 & 27mm BK-27.",
                tactics_zh: "推荐打法: 全加力主导垂直空域并善用鸭式三角翼瞬时指向，BK-27高初速短点即分胜负。",
                tactics_ascii: "Tactics: Rule vertical energy on full afterburner and snap-shoot with 27mm BK-27 bursts.",
            };
        } else if u.is_jet {
            if u.mach_max >= 1.65 {
                return PlaneTacticalBrief {
                    nation_zh: "德系",
                    role_zh: "联邦/人民军/瑞士超音速加力战机",
                    role_ascii: "German / Swiss Supersonic Afterburning Jet",
                    ai_verdict_zh: "战雷原版拆包德系超音速战机 (MiG-29G/狂风IDS/F-4F/F-104G/幻影IIIS/瑞士F/A-18C): 真实战雷加力气动、3D尾焰与原版喷气及航炮音效。",
                    ai_verdict_ascii: "Unpacked WT Supersonic German Jet: real afterburner FM, 3D cones & authentic jet/cannon audio.",
                    tactics_zh: "推荐打法: 按住 Shift 开启全加力抢占高空高速势能，俯冲切入并用高射速机炮精准点射。",
                    tactics_ascii: "Tactics: Engage full afterburner for altitude & speed dominance; finish with rapid cannon bursts.",
                };
            } else {
                return PlaneTacticalBrief {
                    nation_zh: "德系",
                    role_zh: "德军初代 / 冷战喷气战机与轰炸机",
                    role_ascii: "German Early / Cold War Jet Aircraft",
                    ai_verdict_zh: "战雷原版拆包Me 262燕子/He 162国民战机/Ar 234闪电/CL-13佩刀/G.91平台: 澎湃涡喷加速与四门30mm MK 108或50mm BK 5机鼻重炮。",
                    ai_verdict_ascii: "Unpacked WT German Jet: brisk turbojet energy paired with devastating 30mm/50mm nose firepower.",
                    tactics_zh: "推荐打法: 严格保持650+ km/h高速能量打直线掠袭与大垂直回环，绝不低速平盘。",
                    tactics_ascii: "Tactics: Stay fast above 650 km/h in straight Boom-and-Zoom sweeps; never slow-turn.",
                };
            }
        } else if u.is_bomber {
            return PlaneTacticalBrief {
                nation_zh: "德系",
                role_zh: "德军双发 / 四发远程战略轰炸机",
                role_ascii: "Luftwaffe Multi-Engine Bomber",
                ai_verdict_zh: "战雷原版拆包He 111/Ju 88/Me 264/He 177狮鹫/Fw 200秃鹰轰炸机: 原版多发重轰引擎声浪、完整多桨动画与超高结构耐久。",
                ai_verdict_ascii: "Unpacked WT Luftwaffe Bomber: authentic heavy bomber audio, multi-prop animation & high durability.",
                tactics_zh: "推荐打法: 借重型轰炸机高耐久稳健巡航，用前射/防卫MG 151与MG 131火力压制来袭敌机。",
                tactics_ascii: "Tactics: Leverage high HP and steady defensive fire to punish interceptors.",
            };
        } else if u.is_assault {
            return PlaneTacticalBrief {
                nation_zh: "德系",
                role_zh: "德军俯冲轰炸 / 反坦克重炮强击机",
                role_ascii: "Luftwaffe Stuka / Heavy Cannon Destroyer",
                ai_verdict_zh: "战雷原版拆包斯图卡/Hs 129鸭子/Bf 110/Me 410/Do 335箭式重战: 原版尤莫斯图卡引擎声及37mm BK 3.7 / 50mm BK 5 / 75mm BK 7.5反坦克重炮。",
                ai_verdict_ascii: "Unpacked WT Luftwaffe Attacker: authentic Stuka/DB audio & thunderous 37/50/75mm BK cannons.",
                tactics_zh: "推荐打法: 发挥极强机鼻集中炮组与厚重机身果断迎头截射，高空高速掠袭轰杀重型目标。",
                tactics_ascii: "Tactics: Dominate head-ons with heavy nose cannons and run fast slashing attacks.",
            };
        } else if u.is_biplane {
            return PlaneTacticalBrief {
                nation_zh: "德系",
                role_zh: "德军战前双翼格斗 / 强击机",
                role_ascii: "Luftwaffe Interwar Biplane Fighter",
                ai_verdict_zh: "战雷原版拆包He 51/Hs 123双翼机: 超轻翼载配合敏捷低速盘旋与双联7.92mm MG 17机鼻射速，近身格斗极易绕进对手内圈。",
                ai_verdict_ascii: "Unpacked WT Luftwaffe Biplane: tight low-speed turning paired with rapid nose MG 17 fire.",
                tactics_zh: "推荐打法: 主动拖入低速水平绕圈咬死六点持续扫射，避免高速大角度俯冲。",
                tactics_ascii: "Tactics: Pull targets into slow turnfights and stay glued to their tail.",
            };
        } else {
            return PlaneTacticalBrief {
                nation_zh: "德系",
                role_zh: "德军高速垂直能量主力战机",
                role_ascii: "Luftwaffe High-Climb Energy Fighter",
                ai_verdict_zh: "战雷原版拆包Bf 109 / Fw 190 / Ta 152主力战机: 真实战雷DB液冷/BMW星型动力、惊人爬升与滚转率及20mm MG 151薄壳弹秒杀火力。",
                ai_verdict_ascii: "Unpacked WT Luftwaffe Fighter: fierce climb/roll authority with lethal 20mm MG 151/20 Minengeschoss.",
                tactics_zh: "推荐打法: 抢占高空能量打垂直高悠悠与高速BZ俯冲截击，MG 151短点即可重创机翼。",
                tactics_ascii: "Tactics: Seize altitude for High Yo-Yo & Boom-and-Zoom passes; crisp MG 151 bursts shatter wings.",
            };
        }
    }
    let k = plane_name.to_ascii_lowercase();
    if k.contains("p-36") {
        PlaneTacticalBrief {
            nation_zh: "美系",
            role_zh: "均衡敏捷星型初战机",
            role_ascii: "Rank I Balanced Radial Starter (BR 1.3)",
            ai_verdict_zh: "战雷研判: I级最均衡的入门单翼战机，25 m/s爬升与106 kg/m2轻翼载兼顾盘旋与爬升，机鼻同轴12.7mm+.30火力稳定，适合新手过渡至II级美系主力。",
            ai_verdict_ascii: "WT Dossier: Balanced Rank I monoplane (25 m/s climb, 106 kg/m2) with crisp nose .50+.30 guns.",
            tactics_zh: "推荐打法: 善用初期爬升优势抢占中空，对双翼机保持速度打高悠悠，对早期重战果断拉近盘旋。",
            tactics_ascii: "Tactics: Climb early; out-energy biplanes and out-turn heavier monoplanes.",
        }
    } else if k.contains("he 112") || k.contains("he-112") {
        PlaneTacticalBrief {
            nation_zh: "德系",
            role_zh: "早期双20mm机炮轻战",
            role_ascii: "Rank I Twin-20mm Early Cannon Fighter (BR 2.0)",
            ai_verdict_zh: "战雷研判: 早期罕见的翼载双20mm MG FF机炮平台，气动修长极速518 km/h且730 km/h俯冲红线冠绝I级，短点爆发力强但弹药偏紧、动力偏温和。",
            ai_verdict_ascii: "WT Dossier: Rare Rank I twin-20mm cannon fighter with sleek 518 km/h speed and 730 km/h dive limit.",
            tactics_zh: "推荐打法: 善用俯冲红线与双20mm近距精准点射，省着打机炮弹药，优先瞄准座舱与翼根。",
            tactics_ascii: "Tactics: Leverage 730 km/h dive speed and disciplined close 20mm bursts.",
        }
    } else if k.contains("ki-27") {
        PlaneTacticalBrief {
            nation_zh: "日系",
            role_zh: "羽量级极致盘旋雏鹰",
            role_ascii: "Rank I Featherweight Pure Turnfighter (BR 2.0)",
            ai_verdict_zh: "战雷研判: 仅1.35吨超轻机体配合73 kg/m2逆天翼载与27.8 m/s爬升，近距盘旋几乎无敌；但双7.7mm单次毁伤温和且红线仅554 km/h，需持续咬尾输出。",
            ai_verdict_ascii: "WT Dossier: 73 kg/m2 featherweight turn monster (27.8 m/s climb); gentle twin 7.7mm requires sustained six-tracking.",
            tactics_zh: "推荐打法: 粘死敌机六点持续扫射座舱与引擎，绝不高速俯冲追击，利用超高爬升把敌机拖入低速绕圈。",
            tactics_ascii: "Tactics: Glue to bandit six with nonstop turns; aim for cockpit & engine; avoid high-speed dives.",
        }
    } else if k.contains("hurricane") {
        PlaneTacticalBrief {
            nation_zh: "英系",
            role_zh: "八挺机枪不列颠之盾",
            role_ascii: "Rank I 8x .303 Bullet-Hose Stalwart (BR 2.3)",
            ai_verdict_zh: "战雷研判: 8挺.303布朗宁组成2672发密集弹幕，机身厚实抗打且370 km/h副翼仍保持顺滑滚转；极速稍慢但综合容错率位居I级前列。",
            ai_verdict_ascii: "WT Dossier: Sturdy Battle of Britain workhorse with 8x .303 bullet hose (2672 rds) & smooth 370 km/h roll.",
            tactics_zh: "推荐打法: 在400m交汇距离泼洒密集弹幕覆盖敌机翼根与座舱，稳健拉盘旋与滚转剪刀。",
            tactics_ascii: "Tactics: Hose 400m converged 8x .303 bursts into cockpit/wing roots; steady turning.",
        }
    } else if k.contains("i-153") {
        PlaneTacticalBrief {
            nation_zh: "苏系",
            role_zh: "传奇双翼海鸥格斗王",
            role_ascii: "Rank I Chaika Biplane Turn Legend (BR 2.3)",
            ai_verdict_zh: "战雷研判: 双翼海鸥以75 kg/m2翼载+21度超大失速迎角称霸原地掉头，机鼻4挺30发/秒施卡斯机枪如同激光焊枪！唯极速仅468 km/h且高速易锁舵。",
            ai_verdict_ascii: "WT Dossier: Legendary Chaika biplane with instant turn reversal & 4x 30rps ShKAS laser hose.",
            tactics_zh: "推荐打法: 强迫一切对手进入300 km/h以下近身缠斗，用高射速施卡斯瞬间融化敌机引擎与飞行员。",
            tactics_ascii: "Tactics: Force slow sub-300 km/h knife-fights; melt engines/pilots with 120 rps combined ShKAS fire.",
        }
    } else if k.contains("109 e-4") || k.contains("109e-4") {
        PlaneTacticalBrief {
            nation_zh: "德系",
            role_zh: "经典垂直能量猎手",
            role_ascii: "Rank II Classic Vertical Energy Hunter (BR 3.0)",
            ai_verdict_zh: "战雷研判: 26.5 m/s强劲爬升配790 km/h红线与双20mm薄壳弹机炮，中低空垂直能量格斗极度犀利，450 km/h高速滚转丝滑不锁舵。",
            ai_verdict_ascii: "WT Dossier: Brisk 26.5 m/s climb, 790 km/h Vne, crisp 450 km/h roll & punchy twin 20mm MG FF/M.",
            tactics_zh: "推荐打法: 抢占高度优势打垂直高悠悠与俯冲截击，机炮贴近400m内短点一击重创。",
            tactics_ascii: "Tactics: Dominate altitude with High Yo-Yo & BnZ; close inside 400m for lethal 20mm snapshots.",
        }
    } else if k.contains("yak-1b") {
        PlaneTacticalBrief {
            nation_zh: "苏系",
            role_zh: "低空轻量化空战手术刀",
            role_ascii: "Rank II Low-Alt Agile Energy Scalpel (BR 3.0)",
            ai_verdict_zh: "战雷研判: 2.6吨轻盈机身爆发609 km/h低空高速，奥斯瓦尔德效率高达0.91存能惊人，全机鼻20mm施瓦克+12.7mm别列津零交汇误差精准无比。",
            ai_verdict_ascii: "WT Dossier: 609 km/h low-alt energy retention (Oswald 0.91) with pinpoint nose-mounted 20mm+12.7mm.",
            tactics_zh: "推荐打法: 在3000m以下中低空把敌机拖入持续回转能量战，靠机鼻轴炮精准点射座舱。",
            tactics_ascii: "Tactics: Dominate below 3000m in sustained energy turns; snipe cockpits with center-mounted 20mm.",
        }
    } else if k.contains("spitfire mk vb") || k.contains("mk5b") {
        PlaneTacticalBrief {
            nation_zh: "英系",
            role_zh: "经典椭圆翼双炮喷火",
            role_ascii: "Rank II Elliptical-Wing Cannon Spitfire (BR 3.7)",
            ai_verdict_zh: "战雷研判: 125 kg/m2低翼载与0.90椭圆翼效率使其在II级空战中攻守兼备，双20mm西斯帕诺高速弹道平直精准，四挺.303补伤稳定。",
            ai_verdict_ascii: "WT Dossier: 125 kg/m2 elliptical turn agility paired with flat-shooting twin 20mm Hispanos.",
            tactics_zh: "推荐打法: 中低速切内弯压制德美能量机，利用西斯帕诺880 m/s高速炮弹中距截射。",
            tactics_ascii: "Tactics: Out-turn energy fighters at medium speed; leverage 880 m/s Hispano lead accuracy.",
        }
    } else if k.contains("190") {
        PlaneTacticalBrief {
            nation_zh: "德系",
            role_zh: "极速滚转屠夫鸟",
            role_ascii: "Rank III High-Roll Butcher Bird (BR 4.3)",
            ai_verdict_zh: "战雷研判: 全场最强滚转率配912 km/h恐怖俯冲红线与翼根双20mm MG 151（500发备弹），滚转防御剪刀与高速BZ俯冲截击堪称艺术，唯不可平盘硬拉。",
            ai_verdict_ascii: "WT Dossier: Unmatched roll authority, 912 km/h Vne & twin MG 151/20 (500 rds); king of rolling scissors & BnZ.",
            tactics_zh: "推荐打法: 严守高速俯冲扫射与滚转桶滚诱超，绝不和喷火/零战拼水平盘旋半径。",
            tactics_ascii: "Tactics: Strict BnZ & rolling defensive reversals; never flat-turn with Spitfires or Zeros.",
        }
    } else if k.contains("ta 152") || k.contains("ta-152") {
        PlaneTacticalBrief {
            nation_zh: "德系",
            role_zh: "末代高展弦比超长翼怪兽",
            role_ascii: "Rank IV High-Aspect Superprop Monster (BR 6.0)",
            ai_verdict_zh: "战雷研判: 14.44米超长高展弦比机翼+0.96惊人奥斯瓦尔德效率，能量保持近乎无解；机鼻30mm MK 108薄壳榴弹配双20mm轴炮，一轮齐射即可肢解任何王牌！",
            ai_verdict_ascii: "WT Dossier: 14.44m super-span wing (Oswald 0.96) yields absurd energy retention + 30mm MK 108 & 2x20mm.",
            tactics_zh: "推荐打法: 利用恐怖的存能优势持续高悠悠拖垮一切敌机，近距用30mm+20mm轴炮一锤定音。",
            tactics_ascii: "Tactics: Bleed every opponent dry with relentless High Yo-Yos, then erase them with 30mm+20mm.",
        }
    } else if k.contains("la-9") {
        PlaneTacticalBrief {
            nation_zh: "苏系",
            role_zh: "末代四门23mm全金属狂魔",
            role_ascii: "Rank IV Post-War 4x23mm Superprop (BR 6.0)",
            ai_verdict_zh: "战雷研判: 3吨全金属机身塞入近2000马力加力星型引擎，30.4 m/s暴烈爬升与611 km/h海平面极速睥睨中低空，机鼻四门23mm机炮拥有全场最恐怖的瞬间秒杀窗口！",
            ai_verdict_ascii: "WT Dossier: 30.4 m/s climb & 611 km/h SL speed with 4x nose 23mm NS-23 cannons for instant deletions.",
            tactics_zh: "推荐打法: 中低空加速压迫+高速480 km/h滚转切入窗口，四门23mm极短点射即可令敌机凌空解体。",
            tactics_ascii: "Tactics: Overwhelm enemies with 30 m/s climb & 480 km/h roll; quick 4x23mm bursts shatter wings.",
        }
    } else if k.contains("p-51h") {
        PlaneTacticalBrief {
            nation_zh: "美系",
            role_zh: "史上最快活塞末代野马",
            role_ascii: "Rank IV Fastest Piston Mustang Superprop (BR 6.3)",
            ai_verdict_zh: "战雷研判: 2239马力狂暴加力+0.0156超低阻力+0.95层流翼，742+ km/h极速与483 km/h抗锁舵操控全面碾压传统二战机，6挺后期型.50高初速弹幕精准致死。",
            ai_verdict_ascii: "WT Dossier: 2239 hp WEP, 742+ km/h speed, 483 km/h crisp roll & laser-flat 6x late .50 cals.",
            tactics_zh: "推荐打法: 全程掌控交战节奏——想打就高速切入，想走没人追得上，用高速高悠悠与800m精确点射统治天空。",
            tactics_ascii: "Tactics: Dictate every engagement with unrivaled speed & 800m laser .50 gunnery.",
        }
    } else if k.contains("p-51") {
        PlaneTacticalBrief {
            nation_zh: "美系",
            role_zh: "高速层流翼远程能量野马",
            role_ascii: "High-Speed Laminar Mustang",
            ai_verdict_zh: "战雷研判: 层流翼低阻力配极高俯冲红线与高速抗锁舵滚转，中高速存能极强，6挺.50机枪800m弹道平直精准。",
            ai_verdict_ascii: "WT Dossier: Laminar-wing low drag, blistering Vne & crisp high-speed roll with flat .50 cal ballistics.",
            tactics_zh: "推荐打法: 发挥极速与存能掌控交战节奏，打高悠悠与中距精准点射，避免低速缠斗。",
            tactics_ascii: "Tactics: Control engagement speed; execute High Yo-Yo passes and long-range .50 bursts.",
        }
    } else if k.contains("p-47") {
        PlaneTacticalBrief {
            nation_zh: "美系",
            role_zh: "重装高空涡轮增压雷电",
            role_ascii: "Armored High-Alt Thunderbolt",
            ai_verdict_zh: "战雷研判: 2420马力涡轮增压引擎+厚重耐打机身+8挺.50机枪弹幕，高空俯冲能量极度恐怖，一轮对射即可撕碎目标。",
            ai_verdict_ascii: "WT Dossier: Turbo-supercharged Jug with armored hull and 8x .50 cal chainsaw.",
            tactics_zh: "推荐打法: 善用出击高空势能高速BZ俯冲扫射，打完即平飞/拉高脱离。",
            tactics_ascii: "Tactics: Start high and run pure Boom-and-Zoom passes with 8x .50 bursts.",
        }
    } else if k.contains("p-39") || k.contains("f2a") {
        PlaneTacticalBrief {
            nation_zh: "美系",
            role_zh: "早期美系高机动截击机",
            role_ascii: "Early Agile US Interceptor",
            ai_verdict_zh: "战雷研判: 中低空加速与滚转灵巧，大口径机炮或四挺.50近距爆发强劲，适合前期快速滚雪球。",
            ai_verdict_ascii: "WT Dossier: Agile low-alt fighter with punchy armament and brisk roll authority.",
            tactics_zh: "推荐打法: 抢占中空主动贴近400m内短点，发挥滚转切入窗口。",
            tactics_ascii: "Tactics: Close inside 400m using agile roll to land decisive bursts.",
        }
    } else if k.contains("he 100") {
        PlaneTacticalBrief {
            nation_zh: "德系",
            role_zh: "极速气动试验机",
            role_ascii: "Rank I Ultra-Fast Prototype (BR 1.7)",
            ai_verdict_zh: "战雷研判: I级最极端的极速怪兽（820 km/h红线），能轻松甩开任何低级对手，3挺机鼻MG 17零误差持续输出。",
            ai_verdict_ascii: "WT Dossier: Fastest Rank I monoplane (820 km/h Vne) with nose-mounted 3x MG 17.",
            tactics_zh: "推荐打法: 保持高速一击脱离，绝不被双翼机拖慢速度。",
            tactics_ascii: "Tactics: Keep speed high; pure hit-and-run against slower biplanes.",
        }
    } else if k.contains("gladiator") {
        PlaneTacticalBrief {
            nation_zh: "英系",
            role_zh: "皇家末代双翼格斗机",
            role_ascii: "Rank I RAF Biplane Turnfighter (BR 1.3)",
            ai_verdict_zh: "战雷研判: 30平方米超大翼面积带来极小盘旋半径，4挺.303机枪稳定输出，近身缠斗极易咬死对手。",
            ai_verdict_ascii: "WT Dossier: 30 m^2 biplane wing turns inside every monoplane with 4x .303 guns.",
            tactics_zh: "推荐打法: 把敌人拖进低速水平绕圈，贴身持续压制座舱与机翼。",
            tactics_ascii: "Tactics: Drag opponents into low-speed turnfights.",
        }
    } else if k.contains("typhoon") || k.contains("tempest") {
        PlaneTacticalBrief {
            nation_zh: "英系",
            role_zh: "低空高速四炮重型截击机",
            role_ascii: "Low-Alt 4x20mm Speed Powerhouse",
            ai_verdict_zh: "战雷研判: 2180马力军刀引擎爆发惊人低空极速与俯冲存能，4门20mm西斯帕诺机炮瞬间撕裂任何敌机。",
            ai_verdict_ascii: "WT Dossier: Blistering Sabre-engine low-alt speed + 4x 20mm Hispano devastation.",
            tactics_zh: "推荐打法: 发挥极速直线压迫与高速俯冲截射，四炮短点即分胜负。",
            tactics_ascii: "Tactics: High-speed slashing passes with 4x 20mm cannons.",
        }
    } else if k.contains("i-16") {
        PlaneTacticalBrief {
            nation_zh: "苏系",
            role_zh: "超强滚转伊沙克格斗机",
            role_ascii: "Rank I High-Roll Ishak Acrobat (BR 2.0)",
            ai_verdict_zh: "战雷研判: 1.6吨轻巧机身配极快滚转率与4挺30发/秒施卡斯机枪，近战桶滚反杀能力惊人。",
            ai_verdict_ascii: "WT Dossier: Ultralight acrobat with blazing roll & 4x 30rps ShKAS machine guns.",
            tactics_zh: "推荐打法: 近距积极做滚转剪刀与急转反打，短距弹幕瞬间灌伤。",
            tactics_ascii: "Tactics: Force rolling scissors and unload high-RoF ShKAS bursts.",
        }
    } else if k.contains("la-5") || k.contains("la-7") || k.contains("lagg") {
        PlaneTacticalBrief {
            nation_zh: "苏系",
            role_zh: "低空强劲加速拉沃契金战机",
            role_ascii: "Low-Alt Radial Lavochkin Energy Fighter",
            ai_verdict_zh: "战雷研判: 中低空加速、爬升与滚转全面出色，机鼻同轴20mm施瓦克精准致命，适合快节奏能量狗斗。",
            ai_verdict_ascii: "WT Dossier: Fierce low-alt acceleration & roll with nose-mounted 20mm ShVAKs.",
            tactics_zh: "推荐打法: 占据中低空主动进攻，善用高速滚转修正提前量精准点射。",
            tactics_ascii: "Tactics: Dominate low-to-mid altitudes with rapid energy recovery and nose 20mm.",
        }
    } else if k.contains("yak") {
        PlaneTacticalBrief {
            nation_zh: "苏系",
            role_zh: "轻量化全能能量手术刀雅克",
            role_ascii: "Lightweight Soviet Energy Scalpel",
            ai_verdict_zh: "战雷研判: 极高升阻效率与轻盈推重比让雅克在持续能量缠斗中所向披靡，机鼻轴炮零交汇误差。",
            ai_verdict_ascii: "WT Dossier: Superb Oswald efficiency & thrust-to-weight with pinpoint nose cannon.",
            tactics_zh: "推荐打法: 把敌机拖入中低空持续回转能耗战，稳健咬尾点射座舱。",
            tactics_ascii: "Tactics: Bleed enemies in sustained low-alt energy turns.",
        }
    } else if k.contains("ki-43") || k.contains("ki-44") || k.contains("j2m") || k.contains("n1k") {
        PlaneTacticalBrief {
            nation_zh: "日系",
            role_zh: "日系高速爬升/格斗王牌机",
            role_ascii: "Japanese High-Climb / Agile Ace Fighter",
            ai_verdict_zh: "战雷研判: 兼具日系轻盈机动与强化爬升/机炮火力，中近距空战与高空截击均可压制对手。",
            ai_verdict_ascii: "WT Dossier: Blends fierce Japanese climb & agility with upgraded cannon/HMG punch.",
            tactics_zh: "推荐打法: 善用爬升先手抢高，切入后凭机动优势死死咬住六点。",
            tactics_ascii: "Tactics: Seize altitude advantage early, then out-maneuver inside knife-fight range.",
        }
    } else if k.contains("ki-84") {
        PlaneTacticalBrief {
            nation_zh: "日系",
            role_zh: "疾风双30mm末代格斗王",
            role_ascii: "Rank IV Hayate Twin-30mm Superprop Ace (BR 6.3)",
            ai_verdict_zh: "战雷研判: 告别零战的脆皮慢速！疾风丙兼具27.5 m/s爬升、695 km/h高速、837 km/h红线与148 kg/m2灵巧盘旋，更搭载双30mm+双20mm毁灭性炮组！",
            ai_verdict_ascii: "WT Dossier: True Japanese superprop: 27.5 m/s climb, 695 km/h speed, agile turn & 2x30mm + 2x20mm.",
            tactics_zh: "推荐打法: 攻守全能无短板——中高速打能量压制，拉近后照样压盘旋，双30mm一发入魂。",
            tactics_ascii: "Tactics: Zero weaknesses — energy-fight fast or turn-fight close; twin 30mm erases bosses.",
        }
    } else if k.contains("spitfire f mk 24") || k.contains("mk 24") || k.contains("f24") {
        PlaneTacticalBrief {
            nation_zh: "英系",
            role_zh: "格里芬终极末代喷火",
            role_ascii: "Rank IV Griffon Ultimate Spitfire Superprop (BR 6.7)",
            ai_verdict_zh: "战雷研判: 战雷螺旋桨之王（BR 6.7）！格里芬引擎1918马力推动751 km/h极速、875 km/h俯冲红线与482 km/h无锁舵滚转，配4门高射速西斯帕诺Mk V（640发）横扫苍穹！",
            ai_verdict_ascii: "WT Dossier: BR 6.7 King of Props! Griffon power (751 km/h, 482 km/h roll) + 4x 20mm Hispano Mk V (640 rds).",
            tactics_zh: "推荐打法: 极速、爬升、盘旋、火力四维全满，高空能量战与近距狗斗全面碾压终局大Boss联队！",
            tactics_ascii: "Tactics: Dominates speed, climb, turn & firepower simultaneously; built to crush Final Boss wings.",
        }
    } else if k.contains("f4u") || k.contains("corsair") {
        PlaneTacticalBrief {
            nation_zh: "美系",
            role_zh: "重型高速能量海盗",
            role_ascii: "Rank III Heavy High-Speed BnZ Corsair (BR 4.3)",
            ai_verdict_zh: "冠军AI研判: 自博弈进化出高拐点速度(462 km/h)与高拉起速度(591 km/h)，靠高速脱离重整与807m远距6挺.50火力压制敌机；但切忌被轻战拖入低速绕圈。",
            ai_verdict_ascii: "Champion AI Verdict: High corner IAS (462 km/h) & zoom exit (591 km/h), dominates with BnZ & 807m .50 bursts.",
            tactics_zh: "推荐打法: 严格执行高速俯冲截击->拉起抢高，发挥885 km/h红线与450+ km/h高速滚转优势。",
            tactics_ascii: "Tactics: Strict Boom-and-Zoom; leverage 885 km/h Vne & high-speed roll; avoid slow turnfights.",
        }
    } else if k.contains("109") {
        PlaneTacticalBrief {
            nation_zh: "德系",
            role_zh: "垂直能量爬升斗士",
            role_ascii: "Rank III Vertical Energy & Climb Ace (BR 4.7)",
            ai_verdict_zh: "冠军AI研判: 高翼载(185 kg/m2)配MW-50加力强爬升(27 m/s)，冠军模型将持续迎角压至60%，凭高悠悠与机鼻20mm轴炮精确短点(2.35度容差)杀伤。",
            ai_verdict_ascii: "Champion AI Verdict: MW-50 vertical climber with 60% AoA discipline and pinpoint nose 20mm sniping.",
            tactics_zh: "推荐打法: 善用爬升优势打垂直高悠悠与能量陷阱，发挥机鼻20mm轴炮无交汇误差优势精准短点。",
            tactics_ascii: "Tactics: Fight vertically with High Yo-Yo & climb superiority; snipe with nose 20mm.",
        }
    } else if k.contains("spitfire") {
        PlaneTacticalBrief {
            nation_zh: "英系",
            role_zh: "梅林全能盘旋格斗王",
            role_ascii: "Rank III Merlin Apex All-Round Dogfighter (BR 4.7)",
            ai_verdict_zh: "冠军AI研判: 椭圆机翼兼顾28 m/s强爬升与低翼载盘旋，跨机型以60%-70%压制Bf 109并力克F4U-4；高速副翼锁舵(321 km/h)较早，近距双20mm爆发力极强。",
            ai_verdict_ascii: "Champion AI Verdict: Elliptical wing blends 28 m/s climb & agile turning; lethal close 20mm guns.",
            tactics_zh: "推荐打法: 中低速攻防全能，对美德重机拉近盘旋与桶滚诱超，对零战利用速度与高空爬升打能量压制。",
            tactics_ascii: "Tactics: Out-turn US/German heavies at medium/low speeds; against Zero, use superior speed & climb.",
        }
    } else if k.contains("a6m") || k.contains("zero") {
        PlaneTacticalBrief {
            nation_zh: "日系",
            role_zh: "极致低速盘旋鬼魅",
            role_ascii: "Rank III Ultralight Pure Turnfighter (BR 4.3)",
            ai_verdict_zh: "冠军AI研判: 108 kg/m2超低翼载让冠军模型敢拉91%持续迎角，近距格斗横扫所有重机；但280 km/h以上副翼严重锁舵、红线仅660 km/h且机身较脆。",
            ai_verdict_ascii: "Champion AI Verdict: 108 kg/m2 wing loading dominates close dogfights; severe roll lock >280 km/h.",
            tactics_zh: "推荐打法: 主动把对手拖入300 km/h以下近距盘旋与滚转剪刀，用双20mm机炮近身终结。",
            tactics_ascii: "Tactics: Drag enemies below 300 km/h into tight turns & scissors; finish with twin 20mm.",
        }
    } else {
        PlaneTacticalBrief {
            nation_zh: "美系",
            role_zh: "稳健中低空能量全能机",
            role_ascii: "Rank II Sturdy Early-War All-Rounder (BR 2.7)",
            ai_verdict_zh: "冠军AI研判: 自博弈进化出919m远射与2.32度极严点射精度，依靠高悠悠切弯与6挺.50机枪强持续火力，中低空稳健全能，耐打且备弹充足。",
            ai_verdict_ascii: "Champion AI Verdict: Evolved 919m firing reach & 2.32 deg precision; sturdy 6x.50 energy all-rounder.",
            tactics_zh: "推荐打法: 保持320-420 km/h能量打高悠悠与中距.50点射，善用400m交汇点稳健收割。",
            tactics_ascii: "Tactics: Keep 320-420 km/h energy, use steep High Yo-Yo & 400m converged 6x.50 bursts.",
        }
    }
}

pub struct SpawnMenuPlugin;

impl Plugin for SpawnMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SpawnState>()
            .init_resource::<PendingPlaneSwitch>()
            .add_systems(Startup,init_spawn)
            .add_systems(PostStartup,spawn_menu_ui)
            .add_systems(Update, (
                spawn_menu_input.before(crate::roguelike_ui::PreparePage),
                update_spawn_ui.after(crate::roguelike_ui::PreparePage)
                    .run_if(crate::roguelike_ui::page_ready),
            ));
    }
}

/// Pick initial aircraft from `--plane` / settings. In default instant-combat
/// mode (P1-01), start immediately in combat without showing this picker!
fn init_spawn(mut state: ResMut<SpawnState>, registry: Res<AircraftRegistry>) {
    let requested = plane_arg().unwrap_or_else(|| {
        if crate::p0_probe::instant_combat_enabled() {
            let saved = Settings::load_or_create().plane;
            if registry.get(&saved).is_some() {
                saved
            } else {
                "P-40E Warhawk".to_string()
            }
        } else {
            Settings::load_or_create().plane
        }
    });
    state.selected = registry
        .specs
        .iter()
        .position(|spec| spec.name == requested)
        .unwrap_or(0);
    state.choosing = !crate::p0_probe::instant_combat_enabled();
}

fn spawn_menu_ui(mut commands: Commands, art: Res<Stationery>) {
    commands
        .spawn((
            Node {
                display: Display::None,
                ..at(0., 0., 100., 100.)
            },
            BackgroundColor(INK),
            GlobalZIndex(20),
            SpawnRoot,
        ))
        .with_children(|p| {
            p.spawn((at(0., 0., 100., 100.), art.scene(1)));
            block(p, at(0., 0., 100., 100.), BG_OVERLAY_DARK);
            p.spawn((at(3.6, 1.4, 10.4, 7.2), sprite(&art.title, Color::WHITE)));
            p.spawn((
                at(16.45, 2.3, 78., 6.),
                Text::new(""),
                TextFont {
                    font_size: FontSize::Vw(1.82),
                    ..default()
                },
                TextColor(PAPER),
                SpawnTitle,
            ));
            p.spawn((
                at(4., 92., 92., 6.5),
                Text::new(""),
                TextFont {
                    font_size: FontSize::Vw(1.14),
                    ..default()
                },
                TextColor(PAPER),
                SpawnSubtitle,
            ));
            poster::inset(p, 0.9, |p| {
                for row in 0..9usize {
                    p.spawn((
                        Button,
                        Node {
                            border: UiRect::bottom(px(1.)),
                            ..at(2., 16. + 8. * row as f32, 32., 7.9)
                        },
                        BorderColor::all(BORDER_SUBTLE),
                        BackgroundColor(INK),
                        crate::roguelike_ui::poster::Tint(INK),
                        SpawnRow(row),
                    )).with_children(|button| {
                        button.spawn((
                            at(6., 27., 93., 70.),
                            Text::new(""),
                            TextFont {
                                font_size: FontSize::Vw(1.25),
                                ..default()
                            },
                            TextColor(PAPER),
                            SpawnItem,
                        ));
                    });
                }
                block(p, at(36., 15., 61.5, 73.), PANEL_BG);
                p.spawn((
                    at(38., 17., 30., 30.),
                    painting(crate::roguelike::STARTER_PLANES[0]),
                    DossierPrint,
                ));
                p.spawn((
                    at(70., 24., 25., 19.),
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Vw(1.88),
                        ..default()
                    },
                    TextColor(ACCENT_GOLD),
                    SpawnDossierHeader,
                ));
                p.spawn((
                    at(38., 48., 57., 14.),
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Vw(1.11),
                        ..default()
                    },
                    TextColor(TEXT_SECONDARY),
                    SpawnDossierStats,
                ));
                p.spawn((
                    at(38., 63., 57., 12.),
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Vw(1.17),
                        ..default()
                    },
                    TextColor(PAPER),
                    SpawnDossierAiVerdict,
                ));
                p.spawn((
                    at(38., 75., 57., 12.),
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Vw(1.17),
                        ..default()
                    },
                    TextColor(ACCENT_CYAN),
                    SpawnDossierTactics,
                ));
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn spawn_menu_input(
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    registry: Res<AircraftRegistry>,
    client: Res<NetClient>,
    world: Res<crate::world::Ground>,
    mut state: ResMut<SpawnState>,
    mut pending_switch: ResMut<PendingPlaneSwitch>,
    mut mouse_aim: ResMut<MouseAim>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    existing: Query<Entity, With<PlayerControlled>>,
    row_clicks: Query<(&Interaction, &SpawnRow), Changed<Interaction>>,
) {
    if !state.choosing {
        return;
    }
    if let Ok(window) = windows.single() {
        if !window.focused {
            return;
        }
    }
    if registry.specs.is_empty() {
        return;
    }

    // Switch nation filter tabs with A/D or Left/Right!
    let mut filter_changed = false;
    if keys.just_pressed(KeyCode::KeyA) || keys.just_pressed(KeyCode::ArrowLeft) {
        state.nation_filter = (state.nation_filter + NATION_FILTERS.len() - 1) % NATION_FILTERS.len();
        filter_changed = true;
    }
    if keys.just_pressed(KeyCode::KeyD) || keys.just_pressed(KeyCode::ArrowRight) {
        state.nation_filter = (state.nation_filter + 1) % NATION_FILTERS.len();
        filter_changed = true;
    }

    let list = filtered_indices(&registry, state.nation_filter);
    if list.is_empty() {
        return;
    }
    if filter_changed || !list.contains(&state.selected) {
        state.selected = list[0];
    }
    let mut pos = list.iter().position(|&idx| idx == state.selected).unwrap_or(0);

    if keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::KeyW) {
        pos = pos.saturating_sub(1);
    }
    if keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::KeyS) {
        pos = (pos + 1).min(list.len() - 1);
    }
    if keys.just_pressed(KeyCode::PageUp) {
        pos = pos.saturating_sub(9);
    }
    if keys.just_pressed(KeyCode::PageDown) {
        pos = (pos + 9).min(list.len() - 1);
    }

    let page_start = (pos / 9) * 9;
    let mut clicked_confirm = false;
    for (inter, item) in &row_clicks {
        if *inter == Interaction::Pressed {
            let target_pos = page_start + item.0;
            if target_pos < list.len() {
                if target_pos == pos {
                    clicked_confirm = true;
                } else {
                    pos = target_pos;
                }
            }
        }
    }
    state.selected = list[pos];

    if keys.just_pressed(KeyCode::Escape) && !existing.is_empty() {
        state.choosing = false;
        return;
    }
    if !(clicked_confirm || keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space)) {
        return;
    }

    let spec = registry.specs[state.selected].clone();
    // Persist the player's chosen aircraft for subsequent launches.
    let mut settings = Settings::load_or_create();
    settings.plane = spec.name.clone();
    let _ = settings.save();

    // In instant-combat mode, hand off to the encounter manager so both player
    // and enemy spawn cleanly in a fresh airborne 1v1 combat encounter!
    if crate::p0_probe::instant_combat_enabled() {
        pending_switch.0 = Some(spec.name.clone());
        state.choosing = false;
        return;
    }

    // Free-flight / multiplayer fallback: replace player aircraft on the runway.
    for entity in &existing {
        commands.entity(entity).despawn();
    }

    let mut aircraft = Aircraft::new(spec.clone());
    let mut transform = Transform::IDENTITY;
    let mut damage = DamageModel::new(spec.max_health);
    let ground = world.ground_level();
    crate::flight::respawn_on_runway(&mut transform, &mut aircraft, &mut damage, ground);
    let entity = spawn_aircraft(
        &mut commands,
        &mut meshes,
        &mut materials,
        aircraft,
        transform,
    );
    commands.entity(entity).insert(PlayerControlled);
    mouse_aim.engage_along(transform.rotation * Vec3::NEG_Z);
    info!("Spawning {}", spec.name);

    if let Some(outgoing) = &client.outgoing {
        let name = settings.player_name;
        let _ = outgoing.send(ClientMessage::Join {
            name,
            plane: spec.name.clone(),
        });
    }

    state.choosing = false;
}

fn format_stats(spec: &AircraftSpec, cjk: bool) -> String {
    let wing_load = spec.mass / spec.wing_area.max(1.0);
    let vne_kmh = spec.max_ias * 3.6;
    let roll_lock = spec.aileron_effective_speed * 3.6;
    let guns = spec
        .guns
        .iter()
        .map(|g| {
            format!(
                "{}x{}({:.0}mm/{})",
                g.muzzles.len(),
                g.name,
                g.caliber_mm,
                g.ammo
            )
        })
        .collect::<Vec<_>>()
        .join(" + ");
    if spec.is_jet {
        let dry_kn = spec.static_thrust / 1000.0;
        let wet_kn = dry_kn * if spec.has_wep { spec.wep_multiplier } else { 1.0 };
        if cjk {
            format!(
                "战雷喷气实测参数:\n空战质量 {:.0} kg  |  翼面积 {:.1} m2  |  翼载荷 {:.0} kg/m2\n军用推力 {:.1} kN (加力 {:.1} kN)  |  极限表速 {:.0} km/h  |  最大马赫 M{:.2}\n机载武装: {guns}",
                spec.mass, spec.wing_area, wing_load, dry_kn, wet_kn, vne_kmh, spec.stiffening_mach
            )
        } else {
            format!(
                "WT Jet Specs:\nMass {:.0} kg | Wing {:.1} m2 | Loading {:.0} kg/m2\nThrust {:.1} kN (AB {:.1} kN) | Vne {:.0} km/h | Max M{:.2}\nGuns: {guns}",
                spec.mass, spec.wing_area, wing_load, dry_kn, wet_kn, vne_kmh, spec.stiffening_mach
            )
        }
    } else {
        let wep_hp = (spec.max_power
            * if spec.has_wep {
                spec.wep_multiplier
            } else {
                1.0
            })
            / 745.7;
        if cjk {
            format!(
                "战雷实测参数:\n空战质量 {:.0} kg  |  翼面积 {:.1} m2  |  翼载荷 {:.0} kg/m2\n加力功率 {:.0} hp  |  极限速度 Vne {:.0} km/h  |  副翼锁舵 {:.0} km/h\n机载武装: {guns}",
                spec.mass, spec.wing_area, wing_load, wep_hp, vne_kmh, roll_lock
            )
        } else {
            format!(
                "WT Flight Specs:\nMass {:.0} kg | Wing {:.1} m2 | Loading {:.0} kg/m2\nWEP {:.0} hp | Vne {:.0} km/h | Aileron lock {:.0} km/h\nGuns: {guns}",
                spec.mass, spec.wing_area, wing_load, wep_hp, vne_kmh, roll_lock
            )
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_spawn_ui(
    state: Res<SpawnState>,
    registry: Res<AircraftRegistry>,
    font: Res<NameplateFont>,
    mut root: Query<&mut Node, With<SpawnRoot>>,
    mut title: Query<
        (&mut Text, &mut TextFont),
        (
            With<SpawnTitle>,
            Without<SpawnSubtitle>,
            Without<SpawnItem>,
            Without<SpawnDossierHeader>,
            Without<SpawnDossierStats>,
            Without<SpawnDossierAiVerdict>,
            Without<SpawnDossierTactics>,
        ),
    >,
    mut subtitle: Query<
        (&mut Text, &mut TextFont),
        (
            With<SpawnSubtitle>,
            Without<SpawnTitle>,
            Without<SpawnItem>,
            Without<SpawnDossierHeader>,
            Without<SpawnDossierStats>,
            Without<SpawnDossierAiVerdict>,
            Without<SpawnDossierTactics>,
        ),
    >,
    mut photo: Query<&mut Print, With<DossierPrint>>,
    mut rows: Query<(&SpawnRow, &mut Node, &mut BackgroundColor), Without<SpawnRoot>>,
    mut items: Query<
        (&ChildOf, &mut Text, &mut TextColor, &mut TextFont),
        (
            With<SpawnItem>,
            Without<SpawnTitle>,
            Without<SpawnSubtitle>,
            Without<SpawnDossierHeader>,
            Without<SpawnDossierStats>,
            Without<SpawnDossierAiVerdict>,
            Without<SpawnDossierTactics>,
        ),
    >,
    mut header: Query<
        (&mut Text, &mut TextFont),
        (
            With<SpawnDossierHeader>,
            Without<SpawnTitle>,
            Without<SpawnSubtitle>,
            Without<SpawnItem>,
            Without<SpawnDossierStats>,
            Without<SpawnDossierAiVerdict>,
            Without<SpawnDossierTactics>,
        ),
    >,
    mut stats: Query<
        (&mut Text, &mut TextFont),
        (
            With<SpawnDossierStats>,
            Without<SpawnTitle>,
            Without<SpawnSubtitle>,
            Without<SpawnItem>,
            Without<SpawnDossierHeader>,
            Without<SpawnDossierAiVerdict>,
            Without<SpawnDossierTactics>,
        ),
    >,
    mut verdict: Query<
        (&mut Text, &mut TextFont),
        (
            With<SpawnDossierAiVerdict>,
            Without<SpawnTitle>,
            Without<SpawnSubtitle>,
            Without<SpawnItem>,
            Without<SpawnDossierHeader>,
            Without<SpawnDossierStats>,
            Without<SpawnDossierTactics>,
        ),
    >,
    mut tactics: Query<
        (&mut Text, &mut TextFont),
        (
            With<SpawnDossierTactics>,
            Without<SpawnTitle>,
            Without<SpawnSubtitle>,
            Without<SpawnItem>,
            Without<SpawnDossierHeader>,
            Without<SpawnDossierStats>,
            Without<SpawnDossierAiVerdict>,
        ),
    >,
) {
    if let Ok(mut node) = root.single_mut() {
        node.display = if state.choosing {
            Display::Flex
        } else {
            Display::None
        };
    }
    if !state.choosing {
        return;
    }

    let cjk = font.supports_cjk;
    let list = filtered_indices(&registry, state.nation_filter);
    let pos = list.iter().position(|&idx| idx == state.selected).unwrap_or(0);
    let page_start = (pos / 9) * 9;
    let (nf_zh, nf_en, _) = NATION_FILTERS[state.nation_filter.min(NATION_FILTERS.len() - 1)];

    if let Ok((mut t, mut tf)) = title.single_mut() {
        if tf.font != font.source {
            tf.font = font.source.clone();
        }
        **t = if cjk {
            format!(
                "选择战机  [{nf_zh}]  {:03} / {:03}  (第 {}/{} 页)",
                pos + 1,
                list.len().max(1),
                pos / 9 + 1,
                (list.len().max(1) + 8) / 9
            )
        } else {
            format!(
                "AIRCRAFT [{nf_en}]  {:03} / {:03}  (Page {}/{})",
                pos + 1,
                list.len().max(1),
                pos / 9 + 1,
                (list.len().max(1) + 8) / 9
            )
        };
    }
    if let Ok((mut t, mut tf)) = subtitle.single_mut() {
        if tf.font != font.source {
            tf.font = font.source.clone();
        }
        **t = if cjk {
            "A/D 切换国家筛选 (全部/苏系/美系/德系/英系/日系)   W/S 选择   PgUp/PgDn 翻页   Enter 升空   Esc 返回".to_string()
        } else {
            "A/D: Nation Filter   W/S: Select   PgUp/PgDn: Page   Enter: Fly   Esc: Back".to_string()
        };
    }

    for (parent, mut text, mut color, mut tf) in &mut items {
        let Ok((item, mut node, mut bg)) = rows.get_mut(parent.parent()) else { continue; };
        let slot_pos = page_start + item.0;
        let Some(&spec_idx) = list.get(slot_pos) else {
            node.display = Display::None;
            continue;
        };
        node.display = Display::Flex;
        let is_sel = spec_idx == state.selected;
        bg.0 = if is_sel { RED } else { INK };
        if tf.font != font.source {
            tf.font = font.source.clone();
        }
        if let Some(spec) = registry.specs.get(spec_idx) {
            let brief = tactical_brief(&spec.name);
            let br = openthunder::planes::find(&spec.name).map_or(2.0, |p| p.battle_rating);
            let marker = if is_sel { "→ " } else { "  " };
            **text = if cjk {
                format!("{marker}[{} {:.1}] {}", brief.nation_zh, br, openthunder::planes::display_name(&spec.name, cjk))
            } else {
                format!("{} [{:.1}] {}", if is_sel { ">" } else { " " }, br, spec.name)
            };
        }
        *color = if is_sel {
            TextColor(PAPER)
        } else {
            TextColor(TEXT_SECONDARY)
        };
    }

    let Some(spec) = registry.specs.get(state.selected) else {
        return;
    };
    let brief = tactical_brief(&spec.name);
    if let Ok(mut img) = photo.single_mut()
        && let Some(plane) = openthunder::planes::find(&spec.name)
        && img.0 != plane.id
    {
        img.0 = plane.id;
    }

    if let Ok((mut t, mut tf)) = header.single_mut() {
        if tf.font != font.source {
            tf.font = font.source.clone();
        }
        let br = openthunder::planes::find(&spec.name).map_or(2.0, |p| p.battle_rating);
        let wr = openthunder::planes::wt_rank(&spec.name);
        let rlbl = openthunder::planes::rank_label(wr, cjk);
        **t = if cjk {
            let name = openthunder::planes::display_name(&spec.name, cjk);
            format!("{name}\n[{} · {rlbl} · BR {br:.1}]\n{}", brief.nation_zh, brief.role_zh)
        } else {
            format!("{}\n[{rlbl} · BR {br:.1} · {}]", spec.name, brief.role_ascii)
        };
    }
    if let Ok((mut t, mut tf)) = stats.single_mut() {
        if tf.font != font.source {
            tf.font = font.source.clone();
        }
        **t = format_stats(spec, cjk);
    }
    if let Ok((mut t, mut tf)) = verdict.single_mut() {
        if tf.font != font.source {
            tf.font = font.source.clone();
        }
        **t = if cjk {
            brief.ai_verdict_zh.to_string()
        } else {
            brief.ai_verdict_ascii.to_string()
        };
    }
    if let Ok((mut t, mut tf)) = tactics.single_mut() {
        if tf.font != font.source {
            tf.font = font.source.clone();
        }
        **t = if cjk {
            brief.tactics_zh.to_string()
        } else {
            brief.tactics_ascii.to_string()
        };
    }
}

fn plane_arg() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|arg| arg == "--plane")
        .and_then(|index| args.get(index + 1).cloned())
}
