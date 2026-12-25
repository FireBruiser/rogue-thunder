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

/// True while the player is choosing a plane.
#[derive(Resource, Default)]
pub struct SpawnState {
    pub choosing: bool,
    pub selected: usize,
}

/// Request raised when the player picks a plane in instant-combat mode so the
/// encounter manager spawns both player and AI cleanly in the air.
#[derive(Resource, Default)]
pub struct PendingPlaneSwitch(pub Option<String>);

#[derive(Component)]
struct SpawnRoot;

#[derive(Component)]
struct SpawnItem(usize);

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
    let k = plane_name.to_ascii_lowercase();
    if k.contains("p-36") {
        PlaneTacticalBrief {
            nation_zh: "美系",
            role_zh: "I级 均衡敏捷星型初战机 (BR 1.3)",
            role_ascii: "Rank I Balanced Radial Starter (BR 1.3)",
            ai_verdict_zh: "战雷研判: I级最均衡的入门单翼战机，25 m/s爬升与106 kg/m2轻翼载兼顾盘旋与爬升，机鼻同轴12.7mm+.30火力稳定，适合新手过渡至II级美系主力。",
            ai_verdict_ascii: "WT Dossier: Balanced Rank I monoplane (25 m/s climb, 106 kg/m2) with crisp nose .50+.30 guns.",
            tactics_zh: "推荐打法: 善用初期爬升优势抢占中空，对双翼机保持速度打高悠悠，对早期重战果断拉近盘旋。",
            tactics_ascii: "Tactics: Climb early; out-energy biplanes and out-turn heavier monoplanes.",
        }
    } else if k.contains("he 112") || k.contains("he-112") {
        PlaneTacticalBrief {
            nation_zh: "德系",
            role_zh: "I级 早期双20mm机炮轻战 (BR 2.0)",
            role_ascii: "Rank I Twin-20mm Early Cannon Fighter (BR 2.0)",
            ai_verdict_zh: "战雷研判: 早期罕见的翼载双20mm MG FF机炮平台，气动修长极速518 km/h且730 km/h俯冲红线冠绝I级，短点爆发力强但弹药偏紧、动力偏温和。",
            ai_verdict_ascii: "WT Dossier: Rare Rank I twin-20mm cannon fighter with sleek 518 km/h speed and 730 km/h dive limit.",
            tactics_zh: "推荐打法: 善用俯冲红线与双20mm近距精准点射，省着打机炮弹药，优先瞄准座舱与翼根。",
            tactics_ascii: "Tactics: Leverage 730 km/h dive speed and disciplined close 20mm bursts.",
        }
    } else if k.contains("ki-27") {
        PlaneTacticalBrief {
            nation_zh: "日系",
            role_zh: "I级 羽量级极致盘旋雏鹰 (BR 2.0)",
            role_ascii: "Rank I Featherweight Pure Turnfighter (BR 2.0)",
            ai_verdict_zh: "战雷研判: 仅1.35吨超轻机体配合73 kg/m2逆天翼载与27.8 m/s爬升，近距盘旋几乎无敌；但双7.7mm单次毁伤温和且红线仅554 km/h，需持续咬尾输出。",
            ai_verdict_ascii: "WT Dossier: 73 kg/m2 featherweight turn monster (27.8 m/s climb); gentle twin 7.7mm requires sustained six-tracking.",
            tactics_zh: "推荐打法: 粘死敌机六点持续扫射座舱与引擎，绝不高速俯冲追击，利用超高爬升把敌机拖入低速绕圈。",
            tactics_ascii: "Tactics: Glue to bandit six with nonstop turns; aim for cockpit & engine; avoid high-speed dives.",
        }
    } else if k.contains("hurricane") {
        PlaneTacticalBrief {
            nation_zh: "英系",
            role_zh: "I级 八挺机枪不列颠之盾 (BR 2.3)",
            role_ascii: "Rank I 8x .303 Bullet-Hose Stalwart (BR 2.3)",
            ai_verdict_zh: "战雷研判: 8挺.303布朗宁组成2672发密集弹幕，机身厚实抗打且370 km/h副翼仍保持顺滑滚转；极速稍慢但综合容错率位居I级前列。",
            ai_verdict_ascii: "WT Dossier: Sturdy Battle of Britain workhorse with 8x .303 bullet hose (2672 rds) & smooth 370 km/h roll.",
            tactics_zh: "推荐打法: 在400m交汇距离泼洒密集弹幕覆盖敌机翼根与座舱，稳健拉盘旋与滚转剪刀。",
            tactics_ascii: "Tactics: Hose 400m converged 8x .303 bursts into cockpit/wing roots; steady turning.",
        }
    } else if k.contains("i-153") {
        PlaneTacticalBrief {
            nation_zh: "苏系",
            role_zh: "I级 传奇双翼海鸥格斗王 (BR 2.3)",
            role_ascii: "Rank I Chaika Biplane Turn Legend (BR 2.3)",
            ai_verdict_zh: "战雷研判: 双翼海鸥以75 kg/m2翼载+21度超大失速迎角称霸原地掉头，机鼻4挺30发/秒施卡斯机枪如同激光焊枪！唯极速仅468 km/h且高速易锁舵。",
            ai_verdict_ascii: "WT Dossier: Legendary Chaika biplane with instant turn reversal & 4x 30rps ShKAS laser hose.",
            tactics_zh: "推荐打法: 强迫一切对手进入300 km/h以下近身缠斗，用高射速施卡斯瞬间融化敌机引擎与飞行员。",
            tactics_ascii: "Tactics: Force slow sub-300 km/h knife-fights; melt engines/pilots with 120 rps combined ShKAS fire.",
        }
    } else if k.contains("109 e-4") || k.contains("109e-4") {
        PlaneTacticalBrief {
            nation_zh: "德系",
            role_zh: "II级 经典垂直能量猎手 (BR 3.0)",
            role_ascii: "Rank II Classic Vertical Energy Hunter (BR 3.0)",
            ai_verdict_zh: "战雷研判: 26.5 m/s强劲爬升配790 km/h红线与双20mm薄壳弹机炮，中低空垂直能量格斗极度犀利，450 km/h高速滚转丝滑不锁舵。",
            ai_verdict_ascii: "WT Dossier: Brisk 26.5 m/s climb, 790 km/h Vne, crisp 450 km/h roll & punchy twin 20mm MG FF/M.",
            tactics_zh: "推荐打法: 抢占高度优势打垂直高悠悠与俯冲截击，机炮贴近400m内短点一击重创。",
            tactics_ascii: "Tactics: Dominate altitude with High Yo-Yo & BnZ; close inside 400m for lethal 20mm snapshots.",
        }
    } else if k.contains("yak-1b") {
        PlaneTacticalBrief {
            nation_zh: "苏系",
            role_zh: "II级 低空轻量化空战手术刀 (BR 3.0)",
            role_ascii: "Rank II Low-Alt Agile Energy Scalpel (BR 3.0)",
            ai_verdict_zh: "战雷研判: 2.6吨轻盈机身爆发609 km/h低空高速，奥斯瓦尔德效率高达0.91存能惊人，全机鼻20mm施瓦克+12.7mm别列津零交汇误差精准无比。",
            ai_verdict_ascii: "WT Dossier: 609 km/h low-alt energy retention (Oswald 0.91) with pinpoint nose-mounted 20mm+12.7mm.",
            tactics_zh: "推荐打法: 在3000m以下中低空把敌机拖入持续回转能量战，靠机鼻轴炮精准点射座舱。",
            tactics_ascii: "Tactics: Dominate below 3000m in sustained energy turns; snipe cockpits with center-mounted 20mm.",
        }
    } else if k.contains("spitfire mk vb") || k.contains("mk5b") {
        PlaneTacticalBrief {
            nation_zh: "英系",
            role_zh: "II级 经典椭圆翼双炮喷火 (BR 3.7)",
            role_ascii: "Rank II Elliptical-Wing Cannon Spitfire (BR 3.7)",
            ai_verdict_zh: "战雷研判: 125 kg/m2低翼载与0.90椭圆翼效率使其在II级空战中攻守兼备，双20mm西斯帕诺高速弹道平直精准，四挺.303补伤稳定。",
            ai_verdict_ascii: "WT Dossier: 125 kg/m2 elliptical turn agility paired with flat-shooting twin 20mm Hispanos.",
            tactics_zh: "推荐打法: 中低速切内弯压制德美能量机，利用西斯帕诺880 m/s高速炮弹中距截射。",
            tactics_ascii: "Tactics: Out-turn energy fighters at medium speed; leverage 880 m/s Hispano lead accuracy.",
        }
    } else if k.contains("190") {
        PlaneTacticalBrief {
            nation_zh: "德系",
            role_zh: "III级 极速滚转屠夫鸟 (BR 4.3)",
            role_ascii: "Rank III High-Roll Butcher Bird (BR 4.3)",
            ai_verdict_zh: "战雷研判: 全场最强滚转率配912 km/h恐怖俯冲红线与翼根双20mm MG 151（500发备弹），滚转防御剪刀与高速BZ俯冲截击堪称艺术，唯不可平盘硬拉。",
            ai_verdict_ascii: "WT Dossier: Unmatched roll authority, 912 km/h Vne & twin MG 151/20 (500 rds); king of rolling scissors & BnZ.",
            tactics_zh: "推荐打法: 严守高速俯冲扫射与滚转桶滚诱超，绝不和喷火/零战拼水平盘旋半径。",
            tactics_ascii: "Tactics: Strict BnZ & rolling defensive reversals; never flat-turn with Spitfires or Zeros.",
        }
    } else if k.contains("ta 152") || k.contains("ta-152") {
        PlaneTacticalBrief {
            nation_zh: "德系",
            role_zh: "IV级 末代高展弦比超长翼怪兽 (BR 6.0)",
            role_ascii: "Rank IV High-Aspect Superprop Monster (BR 6.0)",
            ai_verdict_zh: "战雷研判: 14.44米超长高展弦比机翼+0.96惊人奥斯瓦尔德效率，能量保持近乎无解；机鼻30mm MK 108薄壳榴弹配双20mm轴炮，一轮齐射即可肢解任何王牌！",
            ai_verdict_ascii: "WT Dossier: 14.44m super-span wing (Oswald 0.96) yields absurd energy retention + 30mm MK 108 & 2x20mm.",
            tactics_zh: "推荐打法: 利用恐怖的存能优势持续高悠悠拖垮一切敌机，近距用30mm+20mm轴炮一锤定音。",
            tactics_ascii: "Tactics: Bleed every opponent dry with relentless High Yo-Yos, then erase them with 30mm+20mm.",
        }
    } else if k.contains("la-9") {
        PlaneTacticalBrief {
            nation_zh: "苏系",
            role_zh: "IV级 末代四门23mm全金属狂魔 (BR 6.0)",
            role_ascii: "Rank IV Post-War 4x23mm Superprop (BR 6.0)",
            ai_verdict_zh: "战雷研判: 3吨全金属机身塞入近2000马力加力星型引擎，30.4 m/s暴烈爬升与611 km/h海平面极速睥睨中低空，机鼻四门23mm机炮拥有全场最恐怖的瞬间秒杀窗口！",
            ai_verdict_ascii: "WT Dossier: 30.4 m/s climb & 611 km/h SL speed with 4x nose 23mm NS-23 cannons for instant deletions.",
            tactics_zh: "推荐打法: 中低空加速压迫+高速480 km/h滚转切入窗口，四门23mm极短点射即可令敌机凌空解体。",
            tactics_ascii: "Tactics: Overwhelm enemies with 30 m/s climb & 480 km/h roll; quick 4x23mm bursts shatter wings.",
        }
    } else if k.contains("p-51h") {
        PlaneTacticalBrief {
            nation_zh: "美系",
            role_zh: "IV级 史上最快活塞末代野马 (BR 6.3)",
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
            role_zh: "I级 极速气动试验机 (BR 1.7)",
            role_ascii: "Rank I Ultra-Fast Prototype (BR 1.7)",
            ai_verdict_zh: "战雷研判: I级最极端的极速怪兽（820 km/h红线），能轻松甩开任何低级对手，3挺机鼻MG 17零误差持续输出。",
            ai_verdict_ascii: "WT Dossier: Fastest Rank I monoplane (820 km/h Vne) with nose-mounted 3x MG 17.",
            tactics_zh: "推荐打法: 保持高速一击脱离，绝不被双翼机拖慢速度。",
            tactics_ascii: "Tactics: Keep speed high; pure hit-and-run against slower biplanes.",
        }
    } else if k.contains("gladiator") {
        PlaneTacticalBrief {
            nation_zh: "英系",
            role_zh: "I级 皇家末代双翼格斗机 (BR 1.3)",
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
            role_zh: "I级 超强滚转伊沙克格斗机 (BR 2.0)",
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
            role_zh: "IV级 疾风双30mm末代格斗王 (BR 6.3)",
            role_ascii: "Rank IV Hayate Twin-30mm Superprop Ace (BR 6.3)",
            ai_verdict_zh: "战雷研判: 告别零战的脆皮慢速！疾风丙兼具27.5 m/s爬升、695 km/h高速、837 km/h红线与148 kg/m2灵巧盘旋，更搭载双30mm+双20mm毁灭性炮组！",
            ai_verdict_ascii: "WT Dossier: True Japanese superprop: 27.5 m/s climb, 695 km/h speed, agile turn & 2x30mm + 2x20mm.",
            tactics_zh: "推荐打法: 攻守全能无短板——中高速打能量压制，拉近后照样压盘旋，双30mm一发入魂。",
            tactics_ascii: "Tactics: Zero weaknesses — energy-fight fast or turn-fight close; twin 30mm erases bosses.",
        }
    } else if k.contains("spitfire f mk 24") || k.contains("mk 24") || k.contains("f24") {
        PlaneTacticalBrief {
            nation_zh: "英系",
            role_zh: "IV级 格里芬终极末代喷火 (BR 6.7)",
            role_ascii: "Rank IV Griffon Ultimate Spitfire Superprop (BR 6.7)",
            ai_verdict_zh: "战雷研判: 战雷螺旋桨之王（BR 6.7）！格里芬引擎1918马力推动751 km/h极速、875 km/h俯冲红线与482 km/h无锁舵滚转，配4门高射速西斯帕诺Mk V（640发）横扫苍穹！",
            ai_verdict_ascii: "WT Dossier: BR 6.7 King of Props! Griffon power (751 km/h, 482 km/h roll) + 4x 20mm Hispano Mk V (640 rds).",
            tactics_zh: "推荐打法: 极速、爬升、盘旋、火力四维全满，高空能量战与近距狗斗全面碾压终局大Boss联队！",
            tactics_ascii: "Tactics: Dominates speed, climb, turn & firepower simultaneously; built to crush Final Boss wings.",
        }
    } else if k.contains("f4u") || k.contains("corsair") {
        PlaneTacticalBrief {
            nation_zh: "美系",
            role_zh: "III级 重型高速能量海盗 (BR 4.3)",
            role_ascii: "Rank III Heavy High-Speed BnZ Corsair (BR 4.3)",
            ai_verdict_zh: "冠军AI研判: 自博弈进化出高拐点速度(462 km/h)与高拉起速度(591 km/h)，靠高速脱离重整与807m远距6挺.50火力压制敌机；但切忌被轻战拖入低速绕圈。",
            ai_verdict_ascii: "Champion AI Verdict: High corner IAS (462 km/h) & zoom exit (591 km/h), dominates with BnZ & 807m .50 bursts.",
            tactics_zh: "推荐打法: 严格执行高速俯冲截击->拉起抢高，发挥885 km/h红线与450+ km/h高速滚转优势。",
            tactics_ascii: "Tactics: Strict Boom-and-Zoom; leverage 885 km/h Vne & high-speed roll; avoid slow turnfights.",
        }
    } else if k.contains("109") {
        PlaneTacticalBrief {
            nation_zh: "德系",
            role_zh: "III级 垂直能量爬升斗士 (BR 4.7)",
            role_ascii: "Rank III Vertical Energy & Climb Ace (BR 4.7)",
            ai_verdict_zh: "冠军AI研判: 高翼载(185 kg/m2)配MW-50加力强爬升(27 m/s)，冠军模型将持续迎角压至60%，凭高悠悠与机鼻20mm轴炮精确短点(2.35度容差)杀伤。",
            ai_verdict_ascii: "Champion AI Verdict: MW-50 vertical climber with 60% AoA discipline and pinpoint nose 20mm sniping.",
            tactics_zh: "推荐打法: 善用爬升优势打垂直高悠悠与能量陷阱，发挥机鼻20mm轴炮无交汇误差优势精准短点。",
            tactics_ascii: "Tactics: Fight vertically with High Yo-Yo & climb superiority; snipe with nose 20mm.",
        }
    } else if k.contains("spitfire") {
        PlaneTacticalBrief {
            nation_zh: "英系",
            role_zh: "III级 梅林全能盘旋格斗王 (BR 4.7)",
            role_ascii: "Rank III Merlin Apex All-Round Dogfighter (BR 4.7)",
            ai_verdict_zh: "冠军AI研判: 椭圆机翼兼顾28 m/s强爬升与低翼载盘旋，跨机型以60%-70%压制Bf 109并力克F4U-4；高速副翼锁舵(321 km/h)较早，近距双20mm爆发力极强。",
            ai_verdict_ascii: "Champion AI Verdict: Elliptical wing blends 28 m/s climb & agile turning; lethal close 20mm guns.",
            tactics_zh: "推荐打法: 中低速攻防全能，对美德重机拉近盘旋与桶滚诱超，对零战利用速度与高空爬升打能量压制。",
            tactics_ascii: "Tactics: Out-turn US/German heavies at medium/low speeds; against Zero, use superior speed & climb.",
        }
    } else if k.contains("a6m") || k.contains("zero") {
        PlaneTacticalBrief {
            nation_zh: "日系",
            role_zh: "III级 极致低速盘旋鬼魅 (BR 4.3)",
            role_ascii: "Rank III Ultralight Pure Turnfighter (BR 4.3)",
            ai_verdict_zh: "冠军AI研判: 108 kg/m2超低翼载让冠军模型敢拉91%持续迎角，近距格斗横扫所有重机；但280 km/h以上副翼严重锁舵、红线仅660 km/h且机身较脆。",
            ai_verdict_ascii: "Champion AI Verdict: 108 kg/m2 wing loading dominates close dogfights; severe roll lock >280 km/h.",
            tactics_zh: "推荐打法: 主动把对手拖入300 km/h以下近距盘旋与滚转剪刀，用双20mm机炮近身终结。",
            tactics_ascii: "Tactics: Drag enemies below 300 km/h into tight turns & scissors; finish with twin 20mm.",
        }
    } else {
        PlaneTacticalBrief {
            nation_zh: "美系",
            role_zh: "II级 稳健中低空能量全能机 (BR 2.7)",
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
            .add_systems(Startup, (init_spawn, spawn_menu_ui).chain())
            .add_systems(Update, (spawn_menu_input, update_spawn_ui));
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

fn spawn_menu_ui(mut commands: Commands, registry: Res<AircraftRegistry>) {
    let show = !crate::p0_probe::instant_combat_enabled();
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                display: if show { Display::Flex } else { Display::None },
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                padding: UiRect::all(px(32)),
                row_gap: px(16),
                ..default()
            },
            BackgroundColor(Color::srgba(0.04, 0.06, 0.09, 0.94)),
            GlobalZIndex(20),
            SpawnRoot,
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new("选择战机 · 冠军AI试飞档案"),
                TextFont {
                    font_size: FontSize::Px(30.0),
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.97, 1.0)),
                SpawnTitle,
            ));
            parent.spawn((
                Text::new("↑/↓ 或 W/S 切换机型    Enter 立即升空接战    Esc 返回"),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(Color::srgb(0.66, 0.72, 0.80)),
                SpawnSubtitle,
            ));

            // Two-column layout: Left = aircraft roster, Right = live tactical dossier.
            parent
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::FlexStart,
                    justify_content: JustifyContent::Center,
                    column_gap: px(28),
                    width: percent(90),
                    max_width: px(1080.0),
                    ..default()
                })
                .with_children(|row| {
                    // Left column: aircraft list.
                    row.spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: px(10),
                            padding: UiRect::all(px(18)),
                            min_width: px(320.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.08, 0.11, 0.16, 0.90)),
                    ))
                    .with_children(|list| {
                        for (index, spec) in registry.specs.iter().enumerate() {
                            list.spawn((
                                Text::new(spec.name.clone()),
                                TextFont {
                                    font_size: FontSize::Px(21.0),
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                                SpawnItem(index),
                            ));
                        }
                    });

                    // Right column: WT specs + Champion AI tactical verdict.
                    row.spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: px(12),
                            padding: UiRect::all(px(22)),
                            flex_grow: 1.0,
                            max_width: px(680.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.08, 0.11, 0.16, 0.90)),
                    ))
                    .with_children(|card| {
                        card.spawn((
                            Text::new(""),
                            TextFont {
                                font_size: FontSize::Px(23.0),
                                ..default()
                            },
                            TextColor(Color::srgb(1.0, 0.86, 0.36)),
                            SpawnDossierHeader,
                        ));
                        card.spawn((
                            Text::new(""),
                            TextFont {
                                font_size: FontSize::Px(16.0),
                                ..default()
                            },
                            TextColor(Color::srgb(0.78, 0.92, 1.0)),
                            SpawnDossierStats,
                        ));
                        card.spawn((
                            Text::new(""),
                            TextFont {
                                font_size: FontSize::Px(16.0),
                                ..default()
                            },
                            TextColor(Color::srgb(0.96, 0.94, 0.88)),
                            SpawnDossierAiVerdict,
                        ));
                        card.spawn((
                            Text::new(""),
                            TextFont {
                                font_size: FontSize::Px(16.0),
                                ..default()
                            },
                            TextColor(Color::srgb(0.62, 0.96, 0.68)),
                            SpawnDossierTactics,
                        ));
                    });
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
) {
    if !state.choosing {
        return;
    }
    if let Ok(window) = windows.single() {
        if !window.focused {
            return;
        }
    }
    let count = registry.specs.len();
    if count == 0 {
        return;
    }

    if keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::KeyW) {
        state.selected = state.selected.saturating_sub(1);
    }
    if keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::KeyS) {
        state.selected = (state.selected + 1).min(count - 1);
    }
    if keys.just_pressed(KeyCode::Escape) && !existing.is_empty() {
        state.choosing = false;
        return;
    }
    if !(keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space)) {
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
    let wep_hp = (spec.max_power * if spec.has_wep { spec.wep_multiplier } else { 1.0 }) / 745.7;
    let vne_kmh = spec.max_ias * 3.6;
    let roll_lock = spec.aileron_effective_speed * 3.6;
    let guns = spec
        .guns
        .iter()
        .map(|g| format!("{}x{}({:.0}mm/{})", g.muzzles.len(), g.name, g.caliber_mm, g.ammo))
        .collect::<Vec<_>>()
        .join(" + ");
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

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_spawn_ui(
    state: Res<SpawnState>,
    registry: Res<AircraftRegistry>,
    font: Res<NameplateFont>,
    mut root: Query<&mut Node, With<SpawnRoot>>,
    mut title: Query<(&mut Text, &mut TextFont), (With<SpawnTitle>, Without<SpawnSubtitle>, Without<SpawnItem>, Without<SpawnDossierHeader>, Without<SpawnDossierStats>, Without<SpawnDossierAiVerdict>, Without<SpawnDossierTactics>)>,
    mut subtitle: Query<(&mut Text, &mut TextFont), (With<SpawnSubtitle>, Without<SpawnTitle>, Without<SpawnItem>, Without<SpawnDossierHeader>, Without<SpawnDossierStats>, Without<SpawnDossierAiVerdict>, Without<SpawnDossierTactics>)>,
    mut items: Query<(&SpawnItem, &mut Text, &mut TextColor, &mut TextFont), (Without<SpawnTitle>, Without<SpawnSubtitle>, Without<SpawnDossierHeader>, Without<SpawnDossierStats>, Without<SpawnDossierAiVerdict>, Without<SpawnDossierTactics>)>,
    mut header: Query<(&mut Text, &mut TextFont), (With<SpawnDossierHeader>, Without<SpawnTitle>, Without<SpawnSubtitle>, Without<SpawnItem>, Without<SpawnDossierStats>, Without<SpawnDossierAiVerdict>, Without<SpawnDossierTactics>)>,
    mut stats: Query<(&mut Text, &mut TextFont), (With<SpawnDossierStats>, Without<SpawnTitle>, Without<SpawnSubtitle>, Without<SpawnItem>, Without<SpawnDossierHeader>, Without<SpawnDossierAiVerdict>, Without<SpawnDossierTactics>)>,
    mut verdict: Query<(&mut Text, &mut TextFont), (With<SpawnDossierAiVerdict>, Without<SpawnTitle>, Without<SpawnSubtitle>, Without<SpawnItem>, Without<SpawnDossierHeader>, Without<SpawnDossierStats>, Without<SpawnDossierTactics>)>,
    mut tactics: Query<(&mut Text, &mut TextFont), (With<SpawnDossierTactics>, Without<SpawnTitle>, Without<SpawnSubtitle>, Without<SpawnItem>, Without<SpawnDossierHeader>, Without<SpawnDossierStats>, Without<SpawnDossierAiVerdict>)>,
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
    if let Ok((mut t, mut tf)) = title.single_mut() {
        if tf.font != font.source {
            tf.font = font.source.clone();
        }
        **t = if cjk {
            "选择战机 · 冠军AI试飞档案".to_string()
        } else {
            "Select Aircraft - Champion AI Dossier".to_string()
        };
    }
    if let Ok((mut t, mut tf)) = subtitle.single_mut() {
        if tf.font != font.source {
            tf.font = font.source.clone();
        }
        **t = if cjk {
            "↑/↓ 或 W/S 切换机型    Enter 立即升空接战    Esc 返回".to_string()
        } else {
            "Up/Down or W/S: select    Enter: deploy into combat    Esc: back".to_string()
        };
    }

    for (item, mut text, mut color, mut tf) in &mut items {
        if tf.font != font.source {
            tf.font = font.source.clone();
        }
        if let Some(spec) = registry.specs.get(item.0) {
            let brief = tactical_brief(&spec.name);
            let marker = if item.0 == state.selected { "→ " } else { "  " };
            **text = if cjk {
                format!("{marker}[{}] {}", brief.nation_zh, spec.name)
            } else {
                format!("{} {}", if item.0 == state.selected { ">" } else { " " }, spec.name)
            };
        }
        *color = if item.0 == state.selected {
            TextColor(Color::srgb(1.0, 0.86, 0.30))
        } else {
            TextColor(Color::srgb(0.86, 0.90, 0.95))
        };
    }

    let Some(spec) = registry.specs.get(state.selected) else {
        return;
    };
    let brief = tactical_brief(&spec.name);

    if let Ok((mut t, mut tf)) = header.single_mut() {
        if tf.font != font.source {
            tf.font = font.source.clone();
        }
        **t = if cjk {
            format!("{}  [{} · {}]", spec.name, brief.nation_zh, brief.role_zh)
        } else {
            format!("{}  [{}]", spec.name, brief.role_ascii)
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
