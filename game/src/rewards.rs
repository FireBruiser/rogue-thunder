//! Run-specific rewards. Airframes own modifications, pods own their charge,
//! and the current aviator follows the player between sorties.
use crate::aircraft::{AircraftSpec, GunSpec};
use crate::roguelike::{EventChoice, EventEffect, OwnedAircraft, RoguelikeRun, RunPhase};
use bevy::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Airframe,
    Pod,
    Pilot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Perk {
    // --- Sheet 1 (rewards.png, slots 0..11) ---
    Alpha,
    Carbon,
    Tunnel,
    Fuel,
    Booster,
    Shield,
    Missile,
    Magic,
    Star,
    Engineer,
    Bvvd,
    Mavrick,
    // --- Sheet 2 (rewards_ext.png, slots 12..23) ---
    Proximity,
    Stalinium,
    Cryo,
    Alloy,
    Turret,
    Rockets,
    Chaff,
    NanoRepair,
    RedBaron,
    Quartermaster,
    RedComet,
    MartinBaker,
}

pub struct Entry {
    pub perk: Perk,
    pub kind: Kind,
    pub name: &'static str,
    pub en: &'static str,
    pub summary: &'static str,
    pub details: &'static str,
    pub english: &'static str,
}

use Kind::*;
use Perk::*;

// Order matches the two 4 × 3 illustration atlases (`rewards.png` & `rewards_ext.png`).
pub const BOOK: [Entry; 24] = [
    Entry {
        perk: Alpha,
        kind: Airframe,
        name: "攻角解除",
        en: "Alpha override",
        summary: "Y  解锁攻角限制，快速指向",
        details: "“教官已退出群聊。”按 Y 后移重心解除正负攻角限制，俯仰指哪打哪，再按 Y 把教官请回来。至于失速和过载解体，请自行联系牛顿。",
        english: "Instructor left the chat. Y toggles AoA limits and relaxed stability; stalls and G-rips are on Newton.",
    },
    Entry {
        perk: Carbon,
        kind: Airframe,
        name: "碳纤维机身",
        en: "Carbon fiber",
        summary: "机体空重 -50%",
        details: "地勤把铁皮机身偷轻换成碳纤维，机体空重直接砍半，轻得连零战看了都沉默。但外挂不享优惠，挂载重量一克不减。",
        english: "Crew swapped the airframe for carbon fiber, halving empty mass. External stores stay heavy iron.",
    },
    Entry {
        perk: Tunnel,
        kind: Airframe,
        name: "超级风洞分析",
        en: "Wind tunnel",
        summary: "机翼升力系数 +30%",
        details: "气动组拿着翼型和襟翼进风洞一顿猛吹，全攻角机翼升力系数暴涨 30%。俗话说得好，只要升力给够，铁板砖也能原地狗斗。",
        english: "Wind-tunnel wizardry boosts wing lift +30% across every AoA. With enough lift, even a brick dogfights.",
    },
    Entry {
        perk: Fuel,
        kind: Airframe,
        name: "精炼航空燃油",
        en: "Refined fuel",
        summary: "引擎出力 +50%",
        details: "油桶上连标号都不敢印的秘制神油，发动机功率和最大静推力直接 +50%，螺旋桨喷气通吃。别管排气管冒啥火，飞得快就完事了。",
        english: "Unlabeled mystery brew: +50% engine power and static thrust for props and jets alike. Don't ask what's in it.",
    },
    Entry {
        perk: Booster,
        kind: Pod,
        name: "试验性喷气装置",
        en: "Jet booster",
        summary: "空格启动或抛弃  +2000 kgf",
        details: "250 磅土法大窜天猴。空格点火白嫖 60 秒 +2000 kgf 推力，可惜地勤忘了装熄火键，到点自爆原地升天——记得提前再按空格扔了。",
        english: "250 lb strap-on skyrocket. Space ignites +2000 kgf for 60 s with no off switch; press Space to ditch before it blows.",
    },
    Entry {
        perk: Shield,
        kind: Pod,
        name: "I 立场吊舱",
        en: "I-field",
        summary: "空格  无敌开关   共 30 秒",
        details: "500 磅重的高达同款大铁砣。空格开关无敌护盾，共 30 秒且开启才耗能，剩余电量随吊舱跨场结转。拿它挡二战实弹，纯属降维打击。",
        english: "500 lb sci-fi brick. Space toggles invulnerability; 30 s total carried across sorties. Pure overkill vs WWII guns.",
    },
    Entry {
        perk: Missile,
        kind: Pod,
        name: "超时空导弹",
        en: "Time slip",
        summary: "空格  发射一枚 AIM-9M",
        details: "二战房喜提冷战黑科技，大人，时代变了！无头瞄，用机头对准正前方敌机锁定，按空格射出这唯一一发 AIM-9M，打空了请自觉当没带过。",
        english: "Cold War tech in a prop lobby. No helmet sight: point the nose, lock up, press Space for your one AIM-9M.",
    },
    Entry {
        perk: Magic,
        kind: Pod,
        name: "魔法子弹",
        en: "Magic bullets",
        summary: "随主炮开火   前方 10° 自动追踪",
        details: "500 磅重的合法“科技锁”。开火时附加机炮的炮弹自己长眼，自动追踪机头前方 10° 内的敌机，人体描边大师的终极救星。",
        english: "500 lb legal aimbot pod. Extra cannon rounds home in within a 10 deg forward cone; a blessing for stormtrooper aim.",
    },
    Entry {
        perk: Star,
        kind: Pilot,
        name: "白金之星",
        en: "Platinum star",
        summary: "驾驶员免伤   X  停时 10 秒",
        details: "空调橙太郎亲自坐镇，驾驶员铁打免伤！每场按 X 喊停一次世界，冻结敌机和敌弹 10 秒——“一秒过去了，两秒过去了”，趁对面罚站赶紧欧拉！",
        english: "Pilot takes zero damage. Press X once per sortie to freeze hostiles and shells for 10 s while you unload.",
    },
    Entry {
        perk: Engineer,
        kind: Pilot,
        name: "摸你穷",
        en: "Field engineer",
        summary: "长按减油门修理   机炮弹药无限",
        details: "战地神医“摸你穷”亲自上机！长按降低油门键边飞边掏扳手硬修机体，机炮机枪弹药管够随便泼水，唯独枪管该过热还是会卡壳。",
        english: "Hold throttle down to wrench the plane mid-flight. Endless gun ammo, though barrels still overheat.",
    },
    Entry {
        perk: Bvvd,
        kind: Pilot,
        name: "BVVD",
        en: "BVVD",
        summary: "战后金币 ×5   苏系专属击落播报",
        details: "安东星最高指示：战后金币直接 ×5，且不附带开 500% 卡必坠机的诅咒。开苏系击落敌机，额外触发“俄罗斯是世界上最伟大的国家”红字播报。",
        english: "5x combat pay with zero 500% booster curse. Soviet kills flash a special red banner across the sky.",
    },
    Entry {
        perk: Mavrick,
        kind: Pilot,
        name: "Mavrick",
        en: "Mavrick",
        summary: "免疫正负 G 生理影响",
        details: "飞行员比机身还抗造！免疫一切正负 G 黑红视与体力耗尽——就算把翅膀拉断，你也能清醒着看完。战役中循环播放《Danger Zone》，小 Boss 战静音，柏林决战由敌方旗舰选曲。",
        english: "Zero G-LOC, blackout, or redout. Loops Danger Zone throughout the campaign. Ace battles are silent and the final boss has its own theme.",
    },
    // ==================== 12 NEW INSURANCE PERKS ====================
    Entry {
        perk: Proximity,
        kind: Airframe,
        name: "VT 近炸引信弹链",
        en: "Proximity fuse",
        summary: "主炮 14m 近炸引信   擦边即爆",
        details: "把海军高射炮的无线电近炸引信塞进了机炮弹链。炮弹从敌机 14 米内擦身而过照样凌空引爆，专门拯救人体描边和追不上喷气机提前量的痛苦。",
        english: "Radio proximity fuses in every cannon round. Near-misses within 14 m airburst into shrapnel—a cure for stormtrooper aim.",
    },
    Entry {
        perk: Stalinium,
        kind: Airframe,
        name: "斯大林木骨架",
        en: "Stalinium frame",
        summary: "结构 +50% · 绝不断翼 · 自动灭火 · 每场免死 1 次",
        details: "西伯利亚百年寒铁木混合不知名外星钢梁。免疫拉过载与超速断翼、起火 1.5 秒自灭，每场还能硬抗一次致命解体并锁血反打——就算只剩半边翼也能飞回柏林。",
        english: "+50% structural HP, zero over-G wing rips, auto-extinguish fire, and survives one fatal structural hit per sortie with brief grace invulnerability.",
    },
    Entry {
        perk: Cryo,
        kind: Airframe,
        name: "液氮循环枪管",
        en: "Cryo barrels",
        summary: "主炮射速 +45% · 备弹 +50% · 永不过热",
        details: "地勤把制冷管直接缠在了枪管上，开火冒出的不是硝烟是白雾。射速暴涨 45%、备弹扩充 50% 且永不过热卡壳，1.0 小机枪也能泼出加特林的压迫感。",
        english: "Liquid-nitrogen jacketed barrels: +45% fire rate, +50% ammo capacity, and zero overheating. Turns reserve pea-shooters into bullet hoses.",
    },
    Entry {
        perk: Alloy,
        kind: Airframe,
        name: "记忆合金蒙皮",
        en: "Memory alloy",
        summary: "战后自愈 45% · 战损气动衰减减半",
        details: "受热就会自动弹回原形的神秘合金蒙皮。每次打完仗自动修复本机 45% 战损，而且战斗里就算机翼被打成筛子，滚转偏斜与升力损失也只剩一半。",
        english: "Shape-memory skin automatically repairs 45% hull damage after every sortie and halves aerodynamic control loss from battle damage.",
    },
    Entry {
        perk: Turret,
        kind: Pod,
        name: "自动尾炮吊舱",
        en: "Tail turret",
        summary: "后方 60° / 750m 自动双联尾炮防卫",
        details: "300 磅机腹后射无人炮塔，轰炸机尾炮手精神续作。谁敢咬你六点钟 750 米内，双联 12.7mm 机枪自动锁头还击——就算开 1.0 龟速玩具也能靠屁股把追兵点着火。",
        english: "300 lb ventral robotic twin-.50 tail turret. Automatically engages any pursuer within 750 m in your rear 60 deg arc.",
    },
    Entry {
        perk: Rockets,
        kind: Pod,
        name: "蜂巢火箭巢",
        en: "Rocket pod",
        summary: "空格  齐射 8 枚近炸高爆火箭   共 3 轮",
        details: "250 磅多管火箭发射巢，共 3 轮齐射跨场结转。按空格一口气糊出 8 发 70mm 近炸高爆火箭，专治迎头硬刚铁头娃和低级机火力贫弱症，打光自动抛弃。",
        english: "250 lb multi-tube pod with 3 salvos carried across sorties. Space unleashes 8 proximity-fuzed HE rockets straight ahead.",
    },
    Entry {
        perk: Chaff,
        kind: Pod,
        name: "闪光干扰箔条仓",
        en: "Flare & chaff",
        summary: "空格  致盲 850m 内敌机 5 秒   共 5 次",
        details: "150 磅轻量电子对抗仓，5 次额度跨场保留。按空格抛洒大功率镁光闪光弹与铝箔云，瞬间让周围 850 米内的二战肉眼飞行员集体致盲脱锁 5 秒，保命脱身神技。",
        english: "150 lb countermeasure pod (5 charges across sorties). Space dumps blinding flares and chaff, forcing nearby enemies to break off for 5 s.",
    },
    Entry {
        perk: NanoRepair,
        kind: Pod,
        name: "战地纳米修复舱",
        en: "Repair pod",
        summary: "空格  立即灭火并恢复 60% 全机与飞行员耐久   共 2 次",
        details: "220 磅应急修补罐，装满不该出现在 1944 年的纳米修复雾。按空格当场灭火并恢复全机及飞行员 60% 耐久，共 2 次跨场保留——残血进柏林也能瞬间奶回满状态。",
        english: "220 lb emergency nanite canister (2 charges across sorties). Space extinguishes fires and restores 60% health to all airframe parts and pilot.",
    },
    Entry {
        perk: RedBaron,
        kind: Pilot,
        name: "红男爵",
        en: "Red Baron",
        summary: "座机 BR 越落后越强（每差 1.0：出力+18% 火力+30% 滚转+12%）",
        details: "“开喷气机算什么本事？真王牌就该开老古董越级屠杀！”当前座机 BR 每落后敌方最高 BR 1.0，立刻暴涨出力、火力、滚转与极速上限——抽到 1.0 小玩具？那正是他发力的时刻。",
        english: "Thrives in underdogs. For every 1.0 BR below the strongest enemy, gains +18% engine power, +30% gun damage, +12% roll rate, and higher structural limits.",
    },
    Entry {
        perk: Quartermaster,
        kind: Pilot,
        name: "老地勤总管",
        en: "Crew chief",
        summary: "战后全机库修 30% · 维修机库修改双享 · 黑市拆机半价",
        details: "“你只管往前冲，铁皮交给我们连夜敲！”每场胜利后全机库所有战机自动恢复 30% 耐久，进维修机库能免费修完再免费改一次，黑市拆机也直接对折。",
        english: "Repairs your entire hangar by 30% after every victory, grants both a free repair and a free tier upgrade at Repair Hangars, and halves Black Market scrap costs.",
    },
    Entry {
        perk: RedComet,
        kind: Pilot,
        name: "红色有角",
        en: "Red Comet",
        summary: "35% 概率闪避敌弹 · 每场 2 次防坠地自动改出 · 无限加力",
        details: "刻在 DNA 里的新人类直觉：“只要打不中就没什么大不了的！”35% 概率直觉闪避致命敌弹，快撞地或深失速时每场自动拉起救命 2 次，而且加力 WEP 永不过热。",
        english: "Newtype reflexes: 35% chance to evade incoming enemy bullets, 2 automatic crash/stall recoveries per sortie, and WEP never overheats.",
    },
    Entry {
        perk: MartinBaker,
        kind: Pilot,
        name: "马丁-贝克试飞员",
        en: "Ejection ace",
        summary: "坠机不结束！华丽弹射并当场空中换乘下一架备用机继续战斗",
        details: "把整个机库变成你的复活币！座机被击落、起火或跳伞时，只要机库里还有备用机，立刻火箭弹射并伴随高能闪光当场空中换乘下一架战机续战，未耗尽的挂载还会自动保全。",
        english: "Turns every reserve aircraft into an extra life! When shot down with a reserve in your hangar, rocket-eject and seamlessly hot-swap mid-air into your next fighter.",
    },
];

impl Perk {
    pub fn entry(self) -> &'static Entry {
        &BOOK[self as usize]
    }

    pub fn choice(self) -> EventChoice {
        let info = self.entry();
        EventChoice {
            title_zh: info.name.into(),
            title_ascii: info.en.into(),
            effect_zh: info.summary.into(),
            effect_ascii: info.english.into(),
            flavor_zh: info.kind.binding().into(),
            is_risky: false,
            is_blue: false,
            effect: EventEffect::AcquirePerk {
                perk: self,
                gold_cost: 0,
                hull_cost: 0.0,
                scrap_lowest_plane: false,
            },
        }
    }

    pub fn full_charge(self) -> f32 {
        match self {
            Booster => 60.,
            Shield => 30.,
            Missile => 1.,
            Rockets => 3.,
            Chaff => 5.,
            NanoRepair => 2.,
            _ => 0.,
        }
    }

    pub fn is_consumable_pod(self) -> bool {
        self.full_charge() > 0.
    }

    /// Store mass (kg) and equivalent drag area (m²), converted to Cd0 per wing area.
    pub fn load(self) -> (f32, f32) {
        match self {
            Booster => (250. * 0.45359237, 0.032),
            Shield | Magic => (500. * 0.45359237, 0.064),
            Missile => (86., 0.018),
            Turret => (300. * 0.45359237, 0.044),
            Rockets => (250. * 0.45359237, 0.042),
            Chaff => (150. * 0.45359237, 0.024),
            NanoRepair => (220. * 0.45359237, 0.036),
            _ => (0., 0.),
        }
    }

    pub fn change_load(self, spec: &mut AircraftSpec, sign: f32) {
        let (mass, drag) = self.load();
        spec.mass += sign * mass;
        spec.cd0 += sign * drag / spec.wing_area.max(1.);
    }
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Airframe => "神奇机体改装",
            Pod => "神奇挂载",
            Pilot => "神奇驾驶员",
        }
    }
    pub fn binding(self) -> &'static str {
        match self {
            Airframe => "仅限获得时的座机",
            Pod => "机腹挂点  /  可转挂",
            Pilot => "随玩家换机  /  替换现役驾驶员",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Store {
    pub perk: Perk,
    pub seconds: f32,
}

impl Store {
    pub fn full(perk: Perk) -> Self {
        Self {
            perk,
            seconds: perk.full_charge(),
        }
    }

    pub fn is_depleted_or_partial(&self) -> bool {
        let cap = self.perk.full_charge();
        cap > 0. && self.seconds < cap - 0.05
    }

    pub fn amount_label(&self, cjk: bool) -> String {
        match self.perk {
            Booster | Shield => format!("{:.1} s", self.seconds),
            Missile => if cjk { "1 发".into() } else { "1 round".into() },
            Magic => if cjk { "机炮".into() } else { "Cannon".into() },
            Turret => if cjk { "尾炮".into() } else { "Turret".into() },
            Rockets => {
                let n = self.seconds.round().max(0.) as u32;
                if cjk { format!("{n} 轮") } else { format!("{n} salvos") }
            }
            Chaff | NanoRepair => {
                let n = self.seconds.round().max(0.) as u32;
                if cjk { format!("{n} 次") } else { format!("{n}x") }
            }
            _ => String::new(),
        }
    }
}

#[derive(Clone, Default, Debug)]
pub struct Loadout {
    pub mods: Vec<Perk>,
    pub pod: Option<Store>,
}

impl Loadout {
    pub fn apply(&self, spec: &mut AircraftSpec) {
        if self.mods.contains(&Carbon) {
            spec.mass *= 0.5;
        }
        if self.mods.contains(&Tunnel) {
            spec.cl0 *= 1.3;
            spec.cl_slope *= 1.3;
            spec.cl_max *= 1.3;
            spec.cl_min *= 1.3;
            spec.cl_flap *= 1.3;
        }
        if self.mods.contains(&Fuel) {
            spec.max_power *= 1.5;
            spec.static_thrust *= 1.5;
        }
        if self.mods.contains(&Stalinium) {
            spec.max_health *= 1.5;
        }
        if self.mods.contains(&Cryo) {
            for gun in &mut spec.guns {
                gun.rounds_per_second *= 1.45;
                gun.ammo = ((gun.ammo as f32) * 1.50).round() as u32;
            }
        }
        if let Some(store) = self.pod {
            store.perk.change_load(spec, 1.);
            if store.perk == Magic {
                spec.guns.push(GunSpec {
                    name: MAGIC_GUN.into(),
                    caliber_mm: 20.,
                    rounds_per_second: 12.,
                    muzzle_velocity: 870.,
                    damage: 24.,
                    spread: 0.002,
                    ammo: 300,
                    muzzles: vec![Vec3::new(0., -pod_drop(spec), -1.55)],
                });
            }
        }
    }
}

pub const MAGIC_GUN: &str = "Arc-20";
pub fn pod_drop(spec: &AircraftSpec) -> f32 {
    (spec.length * 0.113).clamp(1., 2.4)
}

/// One entry per acquisition. A later copy of a consumed store is a new entry.
#[derive(Debug, Clone)]
pub enum Award {
    Perk {
        perk: Perk,
        aircraft: u64,
    },
    Plane {
        uid: u64,
        name: &'static str,
    },
    Upgrade {
        uid: u64,
        name: &'static str,
        tier: u8,
    },
    Event {
        choice: Box<EventChoice>,
        aces: u32,
    },
    SpecialSpoils {
        title_zh: String,
        title_ascii: String,
        detail_zh: String,
        detail_ascii: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AwardState {
    Active,
    Used,
    Replaced,
    Removed,
}

#[derive(Debug, Clone, Default)]
pub struct Inventory {
    pub history: Vec<Award>,
    pub pilot: Option<Perk>,
    pub hired: bool,
    pub rack: Vec<Store>,
    pub stop: f32,
    pub stop_used: bool,
    /// Remaining seconds nearby enemy AI are blinded by Chaff & Flares.
    pub chaff_blind: f32,
    /// Most recently fully-consumed pod, eligible for re-issue at ordnance supply events.
    pub last_spent_pod: Option<Perk>,
    /// Live in-combat perk event alert banner (Stalinium save, Red Comet dodge, Martin-Baker swap).
    pub combat_toast_zh: String,
    pub combat_toast_ascii: String,
    pub combat_toast_timer: f32,
}

impl RoguelikeRun {
    pub fn set_combat_toast(&mut self, zh: impl Into<String>, en: impl Into<String>, secs: f32) {
        self.inventory.combat_toast_zh = zh.into();
        self.inventory.combat_toast_ascii = en.into();
        self.inventory.combat_toast_timer = secs;
    }

    pub fn award_state(&self, index: usize) -> AwardState {
        use crate::roguelike::EventEffect;
        use AwardState::*;
        let log = &self.inventory.history;
        let owns = |uid| self.squadron.iter().any(|a| a.uid == uid);
        match &log[index] {
            Award::Perk { perk, aircraft } => {
                let later = &log[index + 1..];
                match perk.entry().kind {
                    Airframe if !owns(*aircraft) => Removed,
                    Pod if !self.has_pod(*perk)
                        || later
                            .iter()
                            .any(|e| matches!(e, Award::Perk { perk: p, .. } if p == perk)) =>
                    {
                        Used
                    }
                    Pilot
                        if later.iter().any(
                            |e| matches!(e, Award::Perk { perk: p, .. } if p.entry().kind == Pilot),
                        ) =>
                    {
                        Replaced
                    }
                    _ => Active,
                }
            }
            Award::Plane { uid, .. } | Award::Upgrade { uid, .. } if !owns(*uid) => Removed,
            Award::Event { choice, aces, .. } => match choice.effect {
                EventEffect::JamAceEscort { .. }
                    if self.mini_bosses_defeated > *aces || !self.jammed_escort =>
                {
                    Used
                }
                EventEffect::JamAceEscort { .. } => Active,
                _ => Used,
            },
            Award::SpecialSpoils { .. } => Used,
            _ => Active,
        }
    }

    pub fn can_take(&self, perk: Perk) -> bool {
        self.can_take_on(self.active_aircraft(), perk)
    }

    pub fn can_take_on(&self, aircraft: &OwnedAircraft, perk: Perk) -> bool {
        match perk.entry().kind {
            Airframe => !aircraft.loadout.mods.contains(&perk),
            Pilot => !self.inventory.hired && self.inventory.pilot != Some(perk),
            Pod => !self.has_pod(perk),
        }
    }

    pub fn has_pod(&self, perk: Perk) -> bool {
        self.stores().any(|(s, _)| s.perk == perk)
    }

    /// Physical stores only. A missing bay number means the store is on the rack.
    pub fn stores(&self) -> impl Iterator<Item = (Store, Option<usize>)> + '_ {
        self.inventory
            .rack
            .iter()
            .copied()
            .map(|s| (s, None))
            .chain(
                self.squadron
                    .iter()
                    .enumerate()
                    .filter_map(|(i, ac)| ac.loadout.pod.map(|s| (s, Some(i)))),
            )
    }

    pub fn can_manage_stores(&self) -> bool {
        matches!(
            self.phase,
            RunPhase::OpeningEvent
                | RunPhase::RouteMap
                | RunPhase::RandomEvent
                | RunPhase::Briefing
                | RunPhase::PostCombatReward
                | RunPhase::RepairHangar
                | RunPhase::BlackMarket
        )
    }

    pub fn grant_perk(&mut self, perk: Perk) -> bool {
        self.grant_perk_to(self.active_aircraft_idx, perk)
    }

    // Shop purchases may target a reserve aircraft. Keep the sortie selection intact.
    pub(crate) fn grant_perk_to(&mut self, index: usize, perk: Perk) -> bool {
        let Some(aircraft) = self.squadron.get(index) else {
            return false;
        };
        if !self.can_take_on(aircraft, perk) {
            return false;
        }
        self.inventory.history.push(Award::Perk {
            perk,
            aircraft: aircraft.uid,
        });
        match perk.entry().kind {
            Airframe => self.squadron[index].loadout.mods.push(perk),
            Pilot => {
                self.inventory.pilot = Some(perk);
                self.inventory.hired = true;
            }
            Pod => {
                let old = self.squadron[index]
                    .loadout
                    .pod
                    .replace(Store::full(perk));
                if let Some(p) = old {
                    self.inventory.rack.push(p);
                }
                if self.inventory.last_spent_pod == Some(perk) {
                    self.inventory.last_spent_pod = None;
                }
            }
        }
        true
    }

    pub fn can_refill_any_pod(&self) -> bool {
        self.stores().any(|(s, _)| s.is_depleted_or_partial())
            || self
                .inventory
                .last_spent_pod
                .is_some_and(|p| p.is_consumable_pod() && !self.has_pod(p))
    }

    /// Top up every partially-spent consumable pod and re-issue the last spent pod if missing.
    pub fn refill_all_pods(&mut self) -> Vec<Perk> {
        let mut refilled = Vec::new();
        for store in &mut self.inventory.rack {
            if store.is_depleted_or_partial() {
                store.seconds = store.perk.full_charge();
                refilled.push(store.perk);
            }
        }
        for ac in &mut self.squadron {
            if let Some(ref mut store) = ac.loadout.pod
                && store.is_depleted_or_partial()
            {
                store.seconds = store.perk.full_charge();
                refilled.push(store.perk);
            }
        }
        if let Some(spent) = self.inventory.last_spent_pod.take()
            && spent.is_consumable_pod()
            && !self.has_pod(spent)
        {
            if self.active_aircraft().loadout.pod.is_none() {
                self.active_aircraft_mut().loadout.pod = Some(Store::full(spent));
            } else {
                self.inventory.rack.push(Store::full(spent));
            }
            self.inventory.history.push(Award::Perk {
                perk: spent,
                aircraft: self.active_aircraft().uid,
            });
            refilled.push(spent);
        }
        refilled
    }

    /// Move an actual store, never clone it or reset the charge on reattachment.
    pub fn fit_pod(&mut self, uid: u64, perk: Perk) {
        if !self.can_manage_stores() || perk.entry().kind != Pod {
            return;
        }
        let Some(idx) = self.squadron.iter().position(|a| a.uid == uid) else {
            return;
        };
        let holder = self
            .squadron
            .iter()
            .position(|a| a.loadout.pod.is_some_and(|s| s.perk == perk));
        let incoming = if let Some(i) = holder {
            let store = self.squadron[i].loadout.pod.take().unwrap();
            if i == idx {
                self.inventory.rack.push(store);
                return;
            }
            store
        } else if let Some(i) = self.inventory.rack.iter().position(|s| s.perk == perk) {
            self.inventory.rack.remove(i)
        } else {
            return;
        };
        if let Some(old) = self.squadron[idx].loadout.pod.replace(incoming) {
            self.inventory.rack.push(old);
        }
    }

    pub fn time_stopped(&self) -> bool {
        self.active && self.phase == RunPhase::InCombat && self.inventory.stop > 0.
    }

    pub fn equipped(&self, ac: &OwnedAircraft, perk: Perk) -> bool {
        ac.loadout.mods.contains(&perk)
            || ac.loadout.pod.is_some_and(|s| s.perk == perk)
            || self.inventory.pilot == Some(perk)
    }
}

use crate::{
    aircraft::{Aircraft, PlayerControlled},
    combat::Projectile,
    damage::{AircraftPart, DamageModel},
    flight::{Bindings, FlightSet},
    menu::GameMenu,
    p0_probe::AiControlled,
};

#[derive(Default, Clone, Debug)]
pub struct FlightKit {
    pub pod: Option<Store>,
    pub pilot: Option<Perk>,
    pub unlocked: bool,
    pub running: bool,
    pub target: Option<Entity>,
    pub repair_hold: f32,
    pub released: bool,
    // --- Expanded perk flags & live counters ---
    pub proximity: bool,
    pub stalinium: bool,
    pub cryo: bool,
    pub alloy: bool,
    /// Brief invulnerability window from Stalinium fatal-save or Martin-Baker hot-swap arrival.
    pub grace_invuln: f32,
    pub turret_cd: f32,
    pub turret_active: bool,
    pub pod_cd: f32,
    pub comet_saves: u8,
    pub red_baron_gap: f32,
    pub dodge_rng: u64,
}

impl FlightKit {
    pub fn kind(&self) -> Option<Perk> {
        self.pod.map(|s| s.perk)
    }
    pub fn space(&self) -> bool {
        matches!(
            self.kind(),
            Some(Booster | Shield | Missile | Rockets | Chaff | NanoRepair)
        ) || self.released
    }
    pub fn boosting(&self) -> bool {
        self.running && self.kind() == Some(Booster)
    }
    pub fn roll_newtype_dodge(&mut self) -> bool {
        if self.pilot != Some(RedComet) {
            return false;
        }
        let mut x = if self.dodge_rng == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            self.dodge_rng
        };
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.dodge_rng = x;
        ((x >> 40) as f32 / (1u64 << 24) as f32) < 0.35
    }
}

impl RoguelikeRun {
    pub fn finish_pod(&mut self, player: &Aircraft) {
        // The flight owns its remaining charge. Burned, fired and dropped stores never respawn.
        let slot = &mut self.active_aircraft_mut().loadout.pod;
        if let Some(prev) = *slot {
            *slot = player.kit.pod;
            if player.kit.pod.is_none() && prev.perk.is_consumable_pod() {
                self.inventory.last_spent_pod = Some(prev.perk);
            }
        }
    }
}

#[derive(Component)]
pub struct Track {
    pub target: Entity,
    pub missile: bool,
}

/// Proximity airburst fuse attached to VT main-gun shells and Hydra HE rockets.
#[derive(Component, Clone, Copy, Debug)]
pub struct ProximityFuse {
    pub radius: f32,
    pub damage_scale: f32,
    pub blast_scale: f32,
}

fn pick_target(
    origin: Vec3,
    fwd: Vec3,
    cone: f32,
    candidates: impl Iterator<Item = (Entity, Vec3)>,
) -> Option<Entity> {
    let threshold = cone.to_radians().cos();
    candidates
        .filter_map(|(id, pos)| {
            let offset = pos - origin;
            let alignment = offset.normalize_or_zero().dot(fwd);
            (alignment >= threshold).then_some((id, alignment, offset.length_squared()))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.2.total_cmp(&a.2)))
        .map(|v| v.0)
}

fn pick_rear_target(
    origin: Vec3,
    rear_dir: Vec3,
    cone_deg: f32,
    max_range: f32,
    candidates: impl Iterator<Item = (Entity, Vec3, Vec3)>,
) -> Option<(Entity, Vec3, Vec3)> {
    let threshold = cone_deg.to_radians().cos();
    let max_sq = max_range * max_range;
    candidates
        .filter_map(|(id, pos, vel)| {
            let offset = pos - origin;
            let dist_sq = offset.length_squared();
            if dist_sq > max_sq || dist_sq < 9.0 {
                return None;
            }
            let alignment = offset.normalize_or_zero().dot(rear_dir);
            (alignment >= threshold).then_some((id, pos, vel, dist_sq))
        })
        .min_by(|a, b| a.3.total_cmp(&b.3))
        .map(|(id, pos, vel, _)| (id, pos, vel))
}

#[derive(PartialEq, Debug)]
enum Release {
    Drop,
    Detonate,
    Launch(Entity),
    Salvo { drop_after: bool },
    Chaff { drop_after: bool },
    Heal { drop_after: bool },
}

fn tick_store(kit: &mut FlightKit, dt: f32, pressed: bool) -> Option<Release> {
    kit.pod_cd = (kit.pod_cd - dt).max(0.);
    let store = kit.pod.as_mut()?;
    if pressed {
        match store.perk {
            Booster if kit.running => return Some(Release::Drop),
            Booster => kit.running = true,
            Shield => kit.running = !kit.running,
            Missile => return kit.target.map(Release::Launch),
            Rockets if kit.pod_cd <= 0. && store.seconds >= 0.5 => {
                store.seconds = (store.seconds - 1.).max(0.);
                kit.pod_cd = 0.45;
                return Some(Release::Salvo {
                    drop_after: store.seconds < 0.5,
                });
            }
            Chaff if kit.pod_cd <= 0. && store.seconds >= 0.5 => {
                store.seconds = (store.seconds - 1.).max(0.);
                kit.pod_cd = 0.55;
                return Some(Release::Chaff {
                    drop_after: store.seconds < 0.5,
                });
            }
            NanoRepair if kit.pod_cd <= 0. && store.seconds >= 0.5 => {
                store.seconds = (store.seconds - 1.).max(0.);
                kit.pod_cd = 0.55;
                return Some(Release::Heal {
                    drop_after: store.seconds < 0.5,
                });
            }
            _ => {}
        }
    }
    if kit.running {
        store.seconds = (store.seconds - dt).max(0.);
        if store.seconds <= 0. {
            return Some(if store.perk == Booster {
                Release::Detonate
            } else {
                Release::Drop
            });
        }
    }
    None
}

fn tick_crew(
    inv: &mut Inventory,
    kit: &mut FlightKit,
    dmg: &mut DamageModel,
    dt: f32,
    stop: bool,
    reduce: bool,
) {
    inv.stop = (inv.stop - dt).max(0.);
    inv.chaff_blind = (inv.chaff_blind - dt).max(0.);
    inv.combat_toast_timer = (inv.combat_toast_timer - dt).max(0.);
    kit.grace_invuln = (kit.grace_invuln - dt).max(0.);
    if dmg.stalinium_flash > 2.9 {
        kit.grace_invuln = kit.grace_invuln.max(2.2);
        inv.combat_toast_zh = "★ 斯大林木骨架硬扛致命解体！".into();
        inv.combat_toast_ascii = "STALINIUM FRAME SAVED AIRFRAME!".into();
        inv.combat_toast_timer = 3.0;
    }
    dmg.stalinium_flash = (dmg.stalinium_flash - dt).max(0.);
    if kit.pilot == Some(Star) && stop && !inv.stop_used {
        inv.stop = 10.;
        inv.stop_used = true;
    }
    if kit.pilot == Some(Engineer) {
        kit.repair_hold = if reduce { kit.repair_hold + dt } else { 0. };
        if kit.repair_hold >= 0.5 && !dmg.is_out_of_action() {
            for part in AircraftPart::AIRFRAME {
                let p = &mut dmg.parts[part.index()];
                p.health = (p.health + p.max_health * 0.05 * dt).min(p.max_health);
            }
            if dmg.integrity(AircraftPart::Engine) > 0.65 {
                dmg.on_fire = false;
                dmg.fire_timer = 0.;
            }
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn fly(
    mut cmd: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    bindings: Res<Bindings>,
    menu: Res<GameMenu>,
    ground: Option<Res<crate::world::Ground>>,
    combat_assets: Option<Res<crate::combat::CombatAssets>>,
    mut run: ResMut<RoguelikeRun>,
    mut player: Query<
        (Entity, &mut Transform, &mut Aircraft, &mut DamageModel),
        With<PlayerControlled>,
    >,
    foes: Query<
        (Entity, &Transform, Option<&Aircraft>, &DamageModel),
        (With<AiControlled>, Without<PlayerControlled>),
    >,
    mut fx: Option<ResMut<crate::vfx::VfxQueue>>,
    mut sound: Option<ResMut<crate::audio::AudioEventQueue>>,
) {
    let dt = time.delta_secs();
    if !run.active
        || run.phase != RunPhase::InCombat
        || run.pending_launch_encounter
        || run.pending_victory.is_some()
        || dt <= 0.
        || menu.open
    {
        return;
    }
    let Ok((entity, mut tf, mut ac, mut dmg)) = player.single_mut() else {
        return;
    };
    if dmg.is_out_of_action() {
        return;
    }
    if keys.just_pressed(KeyCode::KeyY) && run.active_aircraft().loadout.mods.contains(&Alpha) {
        ac.kit.unlocked = !ac.kit.unlocked;
    }
    let reduce = bindings.pressed(&keys, &mouse, openthunder::keybinds::THROTTLE_DOWN);
    let was_stalinium_flash = dmg.stalinium_flash;
    tick_crew(
        &mut run.inventory,
        &mut ac.kit,
        &mut dmg,
        dt,
        keys.just_pressed(KeyCode::KeyX),
        reduce,
    );
    if was_stalinium_flash > 2.9 {
        if let Some(f) = fx.as_mut() {
            f.push_newtype_flash(tf.translation, ac.velocity);
        }
        if let Some(a) = sound.as_mut() {
            a.push_medal();
        }
    }

    // --- Red Comet automatic crash / deep-stall pull-up save (up to 2 per sortie) ---
    if ac.kit.pilot == Some(RedComet) && ac.kit.comet_saves > 0 && !ac.on_ground {
        let terrain_y = ground
            .as_deref()
            .map_or(0.0, |g| g.height_at(tf.translation.x, tf.translation.z));
        let agl = (tf.translation.y - terrain_y).max(0.0);
        let fast_dive_danger = agl < 115.0 && ac.velocity.y < -22.0;
        let stall_danger = agl < 155.0
            && (ac.alpha > ac.spec.stall_aoa || ac.ias < ac.spec.cruise_speed * 0.48)
            && ac.velocity.y < -12.0;
        if fast_dive_danger || stall_danger {
            ac.kit.comet_saves -= 1;
            ac.kit.grace_invuln = ac.kit.grace_invuln.max(1.5);
            let (yaw, _, _) = tf.rotation.to_euler(EulerRot::YXZ);
            tf.rotation = Quat::from_euler(EulerRot::YXZ, yaw, 0.42, 0.0);
            tf.translation.y = tf.translation.y.max(terrain_y + 155.0);
            let safe_fwd = tf.rotation * Vec3::NEG_Z;
            let safe_spd = ac.ias.max(ac.spec.cruise_speed * 0.88);
            ac.velocity = safe_fwd * safe_spd;
            ac.angular_velocity = Vec3::ZERO;
            if let Some(f) = fx.as_mut() {
                f.push_newtype_flash(tf.translation, ac.velocity);
            }
            let left = ac.kit.comet_saves;
            run.set_combat_toast(
                format!("⚡ 红色有角紧急改出！(剩余 {left} 次)"),
                format!("RED COMET AUTO-RECOVERY! ({left} left)"),
                2.8,
            );
        }
    }

    let forward = tf.rotation * Vec3::NEG_Z;
    let right = tf.rotation * Vec3::X;
    let up = tf.rotation * Vec3::Y;
    let origin = tf.translation - up * pod_drop(&ac.spec);
    let kind = ac.kit.kind();

    // --- Target acquisition for Magic Bullets & AIM-9M ---
    if matches!(kind, Some(Magic | Missile)) {
        ac.kit.target = pick_target(
            tf.translation,
            forward,
            if kind == Some(Magic) { 10. } else { 15. },
            foes.iter()
                .filter(|(_, _, _, d)| !d.is_out_of_action())
                .map(|(e, t, _, _)| (e, t.translation)),
        );
    }

    // --- Passive Automatic Rear Tail Turret Pod ---
    ac.kit.turret_cd = (ac.kit.turret_cd - dt).max(0.);
    ac.kit.turret_active = false;
    if kind == Some(Turret) {
        if let Some((_, foe_pos, foe_vel)) = pick_rear_target(
            origin,
            -forward,
            60.0,
            750.0,
            foes.iter()
                .filter(|(_, _, _, d)| !d.is_out_of_action())
                .map(|(e, t, a, _)| (e, t.translation, a.map_or(Vec3::ZERO, |x| x.velocity))),
        ) {
            ac.kit.turret_active = true;
            if ac.kit.turret_cd <= 0. {
                ac.kit.turret_cd = 0.11;
                let muzzle_vel = 860.0_f32;
                let dist = origin.distance(foe_pos);
                let tof = (dist / muzzle_vel).clamp(0.02, 1.2);
                let lead_pt = foe_pos + (foe_vel - ac.velocity) * tof;
                let dir = (lead_pt - origin).normalize_or(-forward);
                let vel = ac.velocity + dir * muzzle_vel;
                let mut shot = cmd.spawn((
                    Transform::from_translation(origin)
                        .looking_to(dir, Vec3::Y)
                        .with_scale(Vec3::new(0.32, 0.32, 8.2)),
                    Projectile {
                        owner: entity,
                        velocity: vel,
                        damage: 13.5,
                        caliber_mm: 12.7,
                        life: 2.2,
                        whizzed: false,
                        smoke_acc: 0.,
                    },
                ));
                if let Some(ca) = combat_assets.as_deref() {
                    shot.insert((
                        Mesh3d(ca.mesh.clone()),
                        MeshMaterial3d(ca.player_material.clone()),
                        bevy::light::NotShadowCaster,
                    ));
                }
                if let Some(f) = fx.as_mut() {
                    f.push_muzzle_flash(origin, dir, ac.velocity, 12.7);
                }
                if let Some(a) = sound.as_mut() {
                    a.push_gunshot(
                        12.7,
                        crate::wt_audio::WtGunBank::for_gun("M2 Browning", 12.7),
                        0.0,
                        0.42,
                        true,
                    );
                }
            }
        }
    }

    if !keys.pressed(KeyCode::Space) {
        ac.kit.released = false;
    }
    if let Some(action) = tick_store(&mut ac.kit, dt, keys.just_pressed(KeyCode::Space)) {
        let consume_pod = matches!(
            action,
            Release::Drop
                | Release::Detonate
                | Release::Launch(_)
                | Release::Salvo { drop_after: true }
                | Release::Chaff { drop_after: true }
                | Release::Heal { drop_after: true }
        );
        match action {
            Release::Launch(target) => {
                cmd.spawn((
                    Transform::from_translation(origin).with_rotation(tf.rotation),
                    Visibility::default(),
                    Track {
                        target,
                        missile: true,
                    },
                    Projectile {
                        owner: entity,
                        velocity: forward * 680.,
                        damage: 1200.,
                        caliber_mm: 127.,
                        life: 14.,
                        whizzed: false,
                        smoke_acc: 0.,
                    },
                    models::Detached(Missile),
                ));
                if let Some(a) = sound.as_mut() {
                    a.push_flyby_crack(0., 0.8);
                }
            }
            Release::Salvo { .. } => {
                // Unleash a tight 8-rocket forward fan of proximity-fuzed 70mm HE rockets!
                let offsets = [
                    (-1.4, -0.5),
                    (-0.5, -0.8),
                    (0.5, -0.8),
                    (1.4, -0.5),
                    (-1.2, 0.4),
                    (-0.4, 0.7),
                    (0.4, 0.7),
                    (1.2, 0.4),
                ];
                for (dx, dy) in offsets {
                    let spread = (forward + right * (dx * 0.022) + up * (dy * 0.022)).normalize_or(forward);
                    let launch_pos = origin + right * (dx * 0.35) + up * (dy * 0.25);
                    let mut rocket = cmd.spawn((
                        Transform::from_translation(launch_pos)
                            .looking_to(spread, up)
                            .with_scale(Vec3::new(0.75, 0.75, 13.0)),
                        ProximityFuse {
                            radius: 18.0,
                            damage_scale: 1.0,
                            blast_scale: 1.35,
                        },
                        Projectile {
                            owner: entity,
                            velocity: ac.velocity + spread * 470.,
                            damage: 155.,
                            caliber_mm: 70.,
                            life: 4.5,
                            whizzed: false,
                            smoke_acc: 0.,
                        },
                    ));
                    if let Some(ca) = combat_assets.as_deref() {
                        rocket.insert((
                            Mesh3d(ca.mesh.clone()),
                            MeshMaterial3d(ca.player_cannon_material.clone()),
                            bevy::light::NotShadowCaster,
                        ));
                    }
                }
                if let Some(f) = fx.as_mut() {
                    f.push_flak_burst(origin + forward * 3.0, 0.85);
                }
                if let Some(a) = sound.as_mut() {
                    a.push_explosion(0., 0.75, 0.8);
                }
            }
            Release::Chaff { .. } => {
                run.inventory.chaff_blind = 5.0;
                if let Some(f) = fx.as_mut() {
                    f.push_chaff_flare(origin - forward * 2.5, ac.velocity, right, up);
                }
                run.set_combat_toast(
                    "★ 闪光干扰箔条已部署！周围敌机致盲 5 秒",
                    "FLARES & CHAFF DEPLOYED — ENEMIES BLINDED 5s",
                    2.6,
                );
            }
            Release::Heal { .. } => {
                dmg.repair_fraction(0.60);
                ac.kit.grace_invuln = ac.kit.grace_invuln.max(1.0);
                if let Some(f) = fx.as_mut() {
                    f.push_nano_heal(tf.translation, ac.velocity);
                }
                run.set_combat_toast(
                    "★ 纳米修复舱启动！全机与飞行员恢复 60% 耐久",
                    "NANO REPAIR POD — +60% HULL & PILOT RESTORED",
                    2.8,
                );
            }
            Release::Detonate => {
                if let Some(f) = fx.as_mut() {
                    f.push_explosion(origin, 1.8);
                }
                if let Some(a) = sound.as_mut() {
                    a.push_explosion(0., 1., 1.8);
                }
                for part in [AircraftPart::Fuselage, AircraftPart::Engine] {
                    let loss = dmg.part(part).max_health * 0.85;
                    dmg.apply_damage(part, loss);
                }
            }
            Release::Drop => {}
        }

        if consume_pod {
            let mount = ac.kit.pod.take().unwrap().perk;
            // A spent pod must stay spent even on a defeat with no reward screen.
            run.active_aircraft_mut().loadout.pod = None;
            if mount.is_consumable_pod() {
                run.inventory.last_spent_pod = Some(mount);
            }
            ac.kit.running = false;
            ac.kit.released = true;
            mount.change_load(&mut ac.spec, -1.);
            if matches!(
                action,
                Release::Drop
                    | Release::Salvo { drop_after: true }
                    | Release::Chaff { drop_after: true }
                    | Release::Heal { drop_after: true }
            ) {
                cmd.spawn((
                    Transform::from_translation(origin).with_rotation(tf.rotation),
                    Visibility::default(),
                    models::Detached(mount),
                    models::Falling(ac.velocity - Vec3::Y * 9., 3.),
                ));
            }
        }
    }
    dmg.invulnerable =
        (ac.kit.kind() == Some(Shield) && ac.kit.running) || ac.kit.grace_invuln > 0.0;
}

#[path = "reward_models.rs"]
mod models;
pub struct RewardsPlugin;
impl Plugin for RewardsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            fly.before(FlightSet).before(crate::ai::fighter_ai_step),
        )
        .add_plugins(models::StoreModels);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run() -> RoguelikeRun {
        RoguelikeRun::new_campaign(true, "P-36A Hawk".into(), 123, RunPhase::RouteMap)
    }

    fn plane(r: &RoguelikeRun) -> (Aircraft, DamageModel) {
        let mut spec = AircraftSpec::from_config(
            &openthunder::plane_config::default_planes()
                .into_iter()
                .find(|c| c.name == r.player_plane)
                .unwrap(),
        );
        r.apply_upgrades_to_spec(&mut spec);
        let mut dmg = DamageModel::new(spec.max_health);
        let mut ac = Aircraft::new(spec);
        r.apply_carryover_to_player(&mut ac, &mut dmg);
        (ac, dmg)
    }

    #[test]
    fn acquired_rewards_keep_their_own_status_after_transfer_replacement_and_repurchase() {
        let mut r = run();
        assert!(r.grant_perk(Missile));
        let (mut ac, _) = plane(&r);
        ac.kit.pod = None;
        r.finish_pod(&ac);
        assert_eq!(r.award_state(0), AwardState::Used);
        assert!(r.grant_perk(Missile));
        assert!(!r.grant_perk(Missile));
        assert_eq!(r.inventory.history.len(), 2);
        assert_eq!(r.award_state(0), AwardState::Used);
        assert_eq!(r.award_state(1), AwardState::Active);
        let original = r.active_aircraft().uid;
        r.fit_pod(original, Missile);
        assert_eq!(r.award_state(1), AwardState::Active);
        assert!(r.grant_perk(Carbon));
        assert!(r.grant_perk(Star));
        let (ac, damage) = plane(&r);
        r.on_room_cleared(&ac, &damage, 1);
        assert!(r.grant_perk(Bvvd));
        assert_eq!(r.award_state(3), AwardState::Replaced);
        assert_eq!(r.award_state(4), AwardState::Active);
        r.add_plane_to_squadron("P-40E Warhawk").unwrap();
        r.phase = RunPhase::BlackMarket;
        assert!(r.shop_remove_plane(original));
        assert_eq!(r.award_state(2), AwardState::Removed);
        assert_eq!(r.award_state(1), AwardState::Active);
        assert_eq!(
            r.ledger.iter().map(|e| e.change).sum::<i64>(),
            i64::from(r.gold)
        );
        assert_eq!(r.ledger.last().unwrap().balance, r.gold);
        r.start_fresh_run("P-36A Hawk".into(), 2, RunPhase::OpeningEvent);
        assert!(r.inventory.history.is_empty());
        assert_eq!(r.ledger.len(), 1);
    }

    #[test]
    fn opening_and_market_offer_all_24_rewards_without_duplicates() {
        let mut seen = [false; BOOK.len()];
        let mut shop_seen = [false; BOOK.len()];
        for seed in 0..768 {
            let mut r =
                RoguelikeRun::new_campaign(true, "P-36A Hawk".into(), seed, RunPhase::OpeningEvent);
            let mut cards = Vec::new();
            for choice in &r.active_event.as_ref().unwrap().choices {
                let EventEffect::AcquirePerk { perk: p, .. } = choice.effect else {
                    panic!()
                };
                assert!(!cards.contains(&p));
                assert_eq!(BOOK[p as usize].perk, p);
                seen[p as usize] = true;
                cards.push(p);
            }
            assert_eq!(cards.len(), 3);
            r.apply_event_choice(1);
            assert!(r.equipped(r.active_aircraft(), cards[1]));
            assert!(!r.can_take(cards[1]));
            assert_eq!(r.phase, RunPhase::RouteMap);
            let id = r.map.columns[0][0];
            r.map.nodes[id].tier = crate::roguelike::RoomTier::BlackMarket;
            r.enter_map_node(id);
            for offer in &r.shop.reward_offers {
                shop_seen[offer.perk as usize] = true;
            }
        }
        assert!(seen.iter().all(|&ok| ok), "all 24 perks must appear in opening");
        assert!(shop_seen.iter().all(|&ok| ok), "all 24 perks must appear in market");
    }

    #[test]
    fn new_airframe_pods_and_pilots_work_end_to_end() {
        // 1. Stalinium fatal-save & +50% HP, Cryo fire-rate/ammo & zero overheat
        let mut r = run();
        let raw = plane(&r).0.spec;
        assert!(r.grant_perk(Stalinium));
        assert!(r.grant_perk(Cryo));
        assert!(r.grant_perk(Proximity));
        assert!(r.grant_perk(Alloy));
        let (mut ac, mut dmg) = plane(&r);
        assert!((ac.spec.max_health - raw.max_health * 1.5).abs() < 0.05);
        assert!((ac.spec.guns[0].rounds_per_second - raw.guns[0].rounds_per_second * 1.45).abs() < 0.05);
        assert!(ac.kit.stalinium && ac.kit.cryo && ac.kit.proximity && ac.kit.alloy);
        // Fatal fuselage hit is intercepted once per sortie!
        dmg.apply_damage(AircraftPart::Fuselage, 99999.);
        assert!(!dmg.is_out_of_action());
        assert!(dmg.stalinium_saved && dmg.invulnerable);
        assert!(dmg.integrity(AircraftPart::Fuselage) >= 0.27);
        // Cryo barrels never heat up
        crate::combat::step_gun_heat(&mut ac, true, 10.0);
        assert_eq!(ac.gun_heat, 0.0);
        assert!(!ac.gun_overheated);
        // Memory Alloy heals +45% after room cleared!
        dmg.invulnerable = false;
        dmg.parts[AircraftPart::LeftWing.index()].health = dmg.part(AircraftPart::LeftWing).max_health * 0.40;
        r.on_room_cleared(&ac, &dmg, 1);
        assert!(r.active_aircraft().hull_percent(&r.buffs) >= 85);

        // 2. Multi-charge pods (Rockets, Chaff, NanoRepair) & Pod Refill!
        let mut r2 = run();
        assert!(r2.grant_perk(Rockets));
        let (mut ac2, _) = plane(&r2);
        assert_eq!(ac2.kit.pod.unwrap().seconds, 3.0);
        assert_eq!(tick_store(&mut ac2.kit, 0.5, true), Some(Release::Salvo { drop_after: false }));
        assert_eq!(ac2.kit.pod.unwrap().seconds, 2.0);
        r2.finish_pod(&ac2);
        assert!(r2.can_refill_any_pod());
        let refilled = r2.refill_all_pods();
        assert_eq!(refilled, vec![Rockets]);
        assert_eq!(r2.active_aircraft().loadout.pod.unwrap().seconds, 3.0);

        // Spent Missile re-issued via refill_all_pods!
        assert!(r2.grant_perk(Missile));
        let (mut ac_m, _) = plane(&r2);
        ac_m.kit.pod = None;
        r2.finish_pod(&ac_m);
        assert!(!r2.has_pod(Missile));
        assert!(r2.can_refill_any_pod());
        let reissued = r2.refill_all_pods();
        assert!(reissued.contains(&Missile));
        assert!(r2.has_pod(Missile));

        // 3. Tail Turret fires at rear pursuer in live combat schedule!
        let (mut app, _player, _) = combat_app(Turret, RedComet);
        let rear_enemy = app
            .world_mut()
            .spawn((
                AiControlled,
                DamageModel::new(100.),
                Transform::from_xyz(0., 100., 180.),
            ))
            .id();
        app.update();
        let shots: usize = app.world_mut().query::<&Projectile>().iter(app.world()).count();
        assert!(shots >= 1, "Tail turret must fire at rear enemy within 750m");
        for _ in 0..25 {
            app.update();
        }
        assert!(app.world().get::<DamageModel>(rear_enemy).unwrap().overall_integrity() < 1.0);

        // 4. Chaff blinds enemies & NanoRepair heals 60%!
        let (mut app_c, player_c, _) = combat_app(Chaff, RedBaron);
        app_c.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Space);
        app_c.update();
        assert!(app_c.world().resource::<RoguelikeRun>().inventory.chaff_blind > 4.5);
        assert_eq!(app_c.world().get::<Aircraft>(player_c).unwrap().kit.pod.unwrap().seconds, 4.0);

        let (mut app_n, player_n, _) = combat_app(NanoRepair, Quartermaster);
        {
            let mut d = app_n.world_mut().get_mut::<DamageModel>(player_n).unwrap();
            d.on_fire = true;
            d.parts[AircraftPart::Fuselage.index()].health *= 0.25;
            d.parts[AircraftPart::Pilot.index()].health *= 0.30;
        }
        app_n.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Space);
        app_n.update();
        let d_after = app_n.world().get::<DamageModel>(player_n).unwrap();
        assert!(!d_after.on_fire);
        assert!(d_after.integrity(AircraftPart::Fuselage) >= 0.84);
        // 5. VT Proximity Fuse airbursts near-misses within 14 m!
        let (mut app_p, player_p, enemy_p) = combat_app(Magic, Mavrick);
        {
            let mut ac_p = app_p.world_mut().get_mut::<Aircraft>(player_p).unwrap();
            ac_p.kit.proximity = true;
        }
        // Spawn a proximity-fuzed shell passing 8m beside the enemy (misses 6.4m hitbox, triggers 14m fuse!)
        app_p.world_mut().spawn((
            Transform::from_xyz(13.5, 100., -140.),
            ProximityFuse {
                radius: 14.0,
                damage_scale: 0.65,
                blast_scale: 0.85,
            },
            Projectile {
                owner: player_p,
                velocity: Vec3::new(0., 0., -900.),
                damage: 40.,
                caliber_mm: 20.,
                life: 2.0,
                whizzed: false,
                smoke_acc: 0.,
            },
        ));
        for _ in 0..4 {
            app_p.update();
        }
        assert!(
            app_p.world().get::<DamageModel>(enemy_p).unwrap().overall_integrity() < 1.0,
            "VT proximity fuse must airburst near-miss rounds within 14m"
        );
    }

    #[test]
    fn martin_baker_hot_swap_rescues_pod_and_deploys_reserve() {
        let mut r = run();
        assert!(r.grant_perk(MartinBaker));
        assert!(r.grant_perk(Shield));
        r.active_aircraft_mut().loadout.pod.as_mut().unwrap().seconds = 19.0;
        r.add_plane_to_squadron("P-40E Warhawk").unwrap();
        r.select_squadron_idx(0); // fly the P-36A with Shield
        let (ac, _) = plane(&r);
        let swapped = r.martin_baker_hot_swap(&ac).expect("should hot-swap to reserve");
        assert_eq!(swapped.0, "P-36A Hawk");
        assert_eq!(swapped.1, "P-40E Warhawk");
        assert_eq!(swapped.2, 0);
        assert_eq!(r.squadron.len(), 1);
        assert_eq!(r.player_plane, "P-40E Warhawk");
        // Rescued Shield pod with exact 19.0s remaining auto-mounted onto the arriving reserve!
        assert_eq!(r.active_aircraft().loadout.pod.unwrap().perk, Shield);
        assert_eq!(r.active_aircraft().loadout.pod.unwrap().seconds, 19.0);
        // No more reserves -> second death cannot hot-swap!
        let (ac2, _) = plane(&r);
        assert!(r.martin_baker_hot_swap(&ac2).is_none());
    }

    #[test]
    fn upgrades_are_per_tail_number_and_stores_keep_full_mass() {
        let mut r = run();
        let raw = plane(&r).0.spec;
        for p in [Alpha, Tunnel, Fuel, Carbon, Magic, Star] {
            assert!(r.grant_perk(p));
        }
        let (ac, mut dmg) = plane(&r);
        assert!((ac.spec.mass - raw.mass / 2. - 226.79619).abs() < 0.01);
        assert!(ac.spec.cd0 > raw.cd0);
        assert_eq!(ac.spec.max_power, raw.max_power * 1.5);
        assert_eq!(ac.spec.static_thrust, raw.static_thrust * 1.5);
        assert_eq!(ac.spec.cl_slope, raw.cl_slope * 1.3);
        assert_eq!(ac.spec.cl_max, raw.cl_max * 1.3);
        assert_eq!(ac.spec.guns.last().unwrap().name, MAGIC_GUN);
        dmg.apply_damage(AircraftPart::Pilot, 10000.);
        assert_eq!(dmg.integrity(AircraftPart::Pilot), 1.);
        dmg.apply_damage(AircraftPart::LeftWing, 10.);
        assert!(dmg.integrity(AircraftPart::LeftWing) < 1.);
        let uid = r.add_plane_to_squadron("P-36A Hawk").unwrap();
        r.select_squadron_idx(1);
        assert_eq!(plane(&r).0.spec.mass, raw.mass);
        assert!(r.can_take(Carbon));
        assert!(!r.grant_perk(Engineer));
        assert!(r.equipped(r.active_aircraft(), Star));
        r.fit_pod(uid, Magic);
        assert!(r.squadron[0].loadout.pod.is_none());
        assert_eq!(plane(&r).0.spec.guns.len(), raw.guns.len() + 1);
        assert!(r.grant_perk(Shield));
        assert!(r.has_pod(Magic));
        r.fit_pod(uid, Magic);
        assert!(r.has_pod(Shield));
        assert!(!r.grant_perk(Magic));
    }

    #[test]
    fn shield_carries_only_unused_duration_and_is_off_at_next_spawn() {
        let mut r = run();
        r.grant_perk(Shield);
        let (mut ac, mut d) = plane(&r);
        assert_eq!(tick_store(&mut ac.kit, 7.5, true), None);
        assert!(ac.kit.running);
        d.invulnerable = true;
        d.apply_damage(AircraftPart::Fuselage, 999.);
        assert_eq!(d.integrity(AircraftPart::Fuselage), 1.);
        tick_store(&mut ac.kit, 8., true);
        assert!(!ac.kit.running);
        tick_store(&mut ac.kit, 10., false);
        r.on_room_cleared(&ac, &d, 2);
        r.phase = RunPhase::Briefing;
        let uid = r.add_plane_to_squadron("P-40E Warhawk").unwrap();
        r.fit_pod(uid, Shield);
        r.select_squadron_idx(1);
        let (mut second, _) = plane(&r);
        assert!(!second.kit.running);
        assert_eq!(second.kit.pod.unwrap().seconds, 22.5);
        assert_eq!(tick_store(&mut second.kit, 22.5, true), Some(Release::Drop));
    }

    #[test]
    fn booster_only_explodes_or_jettisons_and_removes_drag() {
        let mut r = run();
        let base = plane(&r).0.spec;
        r.grant_perk(Booster);
        let (mut ac, _) = plane(&r);
        assert!((ac.spec.mass - base.mass - 113.398).abs() < 0.01);
        assert_eq!(tick_store(&mut ac.kit, 59., true), None);
        assert!(ac.kit.boosting());
        let mut copy = ac.kit.clone();
        assert_eq!(tick_store(&mut copy, 1., false), Some(Release::Detonate));
        assert_eq!(tick_store(&mut ac.kit, 0.5, true), Some(Release::Drop));
        let pod = ac.kit.pod.take().unwrap();
        pod.perk.change_load(&mut ac.spec, -1.);
        assert!((ac.spec.cd0 - base.cd0).abs() < 1e-6);
        assert!((ac.spec.mass - base.mass).abs() < 0.01);
        r.finish_pod(&ac);
        assert!(!r.has_pod(Booster));
    }

    #[test]
    fn missile_waits_for_central_target_and_magic_respects_ten_degrees() {
        let a = Entity::from_bits(1);
        let b = Entity::from_bits(2);
        let front = (a, Vec3::new(0., 0., -900.));
        let side = (b, Vec3::new(20., 0., -100.));
        assert_eq!(
            pick_target(Vec3::ZERO, Vec3::NEG_Z, 10., [side].into_iter()),
            None
        );
        assert_eq!(
            pick_target(Vec3::ZERO, Vec3::NEG_Z, 15., [side].into_iter()),
            Some(b)
        );
        assert_eq!(
            pick_target(Vec3::ZERO, Vec3::NEG_Z, 15., [side, front].into_iter()),
            Some(a)
        );
        assert_eq!(
            pick_target(Vec3::ZERO, Vec3::Z, 15., [front].into_iter()),
            None
        );
        let mut r = run();
        r.grant_perk(Missile);
        let (mut ac, _) = plane(&r);
        assert_eq!(tick_store(&mut ac.kit, 1., true), None);
        ac.kit.target = Some(a);
        assert_eq!(tick_store(&mut ac.kit, 1., true), Some(Release::Launch(a)));
        ac.kit.pod = None;
        assert_eq!(tick_store(&mut ac.kit, 1., true), None);
        r.finish_pod(&ac);
        assert!(!r.has_pod(Missile));
    }

    // Exercise the actual combat schedule including spawn, gun ammo, tracking and impact.
    fn combat_app(pod: Perk, pilot: Perk) -> (App, Entity, Entity) {
        let mut r = run();
        r.phase = RunPhase::InCombat;
        r.grant_perk(pod);
        r.grant_perk(pilot);
        let (ac, dmg) = plane(&r);
        let mut app = App::new();
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_millis(16));
        app.insert_resource(time)
            .insert_resource(r)
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<GameMenu>()
            .insert_resource(Bindings::from_config(
                &openthunder::keybinds::Keybinds::default(),
            ))
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .insert_resource(crate::net::NetClient::default())
            .add_plugins((RewardsPlugin, crate::combat::CombatPlugin));
        let player = app
            .world_mut()
            .spawn((ac, dmg, PlayerControlled, Transform::from_xyz(0., 100., 0.)))
            .id();
        let enemy = app
            .world_mut()
            .spawn((
                AiControlled,
                DamageModel::new(100.),
                Transform::from_xyz(6., 100., -160.),
            ))
            .id();
        (app, player, enemy)
    }

    #[test]
    fn spent_booster_explodes_and_never_returns_after_landing() {
        let (mut app, player, _) = combat_app(Booster, Star);
        let mut ac = app.world_mut().get_mut::<Aircraft>(player).unwrap();
        ac.kit.running = true;
        ac.kit.pod.as_mut().unwrap().seconds = 0.01;
        app.update();
        let ac = app.world().get::<Aircraft>(player).unwrap();
        assert_eq!(ac.kit.kind(), None);
        let damage = app.world().get::<DamageModel>(player).unwrap();
        assert!(damage.integrity(AircraftPart::Engine) < 0.2);
        assert!(damage.integrity(AircraftPart::Fuselage) < 0.2);
        let mut r = app.world().resource::<RoguelikeRun>().clone();
        r.on_room_cleared(ac, damage, 1);
        assert!(!r.has_pod(Booster));
    }

    #[test]
    fn missile_is_consumed_and_hits_forward_target_in_live_schedule() {
        let (mut app, player, enemy) = combat_app(Missile, Star);
        let ammo = app.world().get::<Aircraft>(player).unwrap().ammo.clone();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Space);
        app.update();
        let ac = app.world().get::<Aircraft>(player).unwrap();
        assert!(ac.kit.pod.is_none());
        assert_eq!(ac.ammo, ammo);
        for _ in 0..18 {
            app.update();
        }
        assert!(
            app.world()
                .get::<DamageModel>(enemy)
                .unwrap()
                .is_out_of_action()
        );
    }

    #[test]
    fn gunpod_tracks_and_engineer_never_spends_gun_ammo() {
        let (mut app, player, enemy) = combat_app(Magic, Engineer);
        let ammo = app.world().get::<Aircraft>(player).unwrap().ammo.clone();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        let w = app.world_mut();
        assert!(
            w.query::<&Track>()
                .iter(w)
                .any(|s| s.target == enemy && !s.missile)
        );
        for _ in 0..20 {
            app.update();
        }
        assert_eq!(app.world().get::<Aircraft>(player).unwrap().ammo, ammo);
        assert!(
            app.world()
                .get::<DamageModel>(enemy)
                .unwrap()
                .overall_integrity()
                < 1.
        );
    }

    #[test]
    fn shield_and_time_stop_protect_against_real_projectiles() {
        let (mut app, player, enemy) = combat_app(Shield, Star);
        let incoming = app
            .world_mut()
            .spawn((
                Projectile {
                    owner: enemy,
                    velocity: Vec3::Z * 400.,
                    damage: 10000.,
                    caliber_mm: 20.,
                    life: 1.,
                    smoke_acc: 0.,
                    whizzed: false,
                },
                Transform::from_xyz(0., 100., -6.),
            ))
            .id();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyX);
        app.update();
        assert_eq!(
            app.world()
                .get::<Transform>(incoming)
                .unwrap()
                .translation
                .z,
            -6.
        );
        app.world_mut()
            .resource_mut::<RoguelikeRun>()
            .inventory
            .stop = 0.;
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Space);
        app.update();
        assert!(app.world().get::<Projectile>(incoming).is_none());
        assert!(app.world().get::<DamageModel>(player).unwrap().invulnerable);
        assert_eq!(
            app.world()
                .get::<DamageModel>(player)
                .unwrap()
                .overall_integrity(),
            1.
        );
    }

    #[test]
    fn pilots_obey_sortie_limits_and_multiply_only_combat_pay() {
        let mut r = run();
        let mut basic = r.clone();
        assert!(r.grant_perk(Bvvd));
        assert!(!r.grant_perk(Engineer));
        let (ac, d) = plane(&r);
        basic.on_room_cleared(&ac, &d, 1);
        r.on_room_cleared(&ac, &d, 1);
        assert_eq!(r.last_gold_earned, 5 * basic.last_gold_earned);
        assert_eq!(r.gold, 30 + r.last_gold_earned);
        assert!(r.grant_perk(Engineer));
        let (mut ac, mut d) = plane(&r);
        d.apply_damage(AircraftPart::Engine, 25.);
        let before = d.integrity(AircraftPart::Engine);
        tick_crew(&mut r.inventory, &mut ac.kit, &mut d, 0.2, false, true);
        assert_eq!(d.integrity(AircraftPart::Engine), before);
        tick_crew(&mut r.inventory, &mut ac.kit, &mut d, 0.5, false, true);
        assert!(d.integrity(AircraftPart::Engine) > before);
        r.on_room_cleared(&ac, &d, 1);
        r.grant_perk(Star);
        let (mut ac, mut d) = plane(&r);
        tick_crew(&mut r.inventory, &mut ac.kit, &mut d, 0.1, true, false);
        assert_eq!(r.inventory.stop, 10.);
        tick_crew(&mut r.inventory, &mut ac.kit, &mut d, 10., true, false);
        assert_eq!(r.inventory.stop, 0.);
        r.phase = RunPhase::Briefing;
        r.launch_from_briefing();
        assert!(!r.inventory.stop_used);
    }
}
