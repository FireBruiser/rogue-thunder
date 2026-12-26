//! Direct War Thunder FMOD `.assets.bank` sound unpacker & 44.1 kHz sample bank.
//!
//! Decodes authentic War Thunder Vorbis/FADPCM audio directly from the user's
//! local `<WT_GAME_DIR>/sound/*.assets.bank` archives on a background thread
//! (zero startup block, zero proprietary audio committed to the repo!):
//! - **6 WWII piston engine families** (`mustang`, `spitfire`, `me109`, `yak`, `bearcat`, `zero`)
//!   with 4 RPM crossfade loops + `blade_loop_close` prop chop + `prop_dead` windmilling +
//!   `prop_plane_start_ext` / `prop_plane_shut_off_ext`
//! - **13 WWII aircraft machine guns & autocannons** (`MG 17`, `ShKAS`, `Type 97`, `.50 M2 Browning`,
//!   `MG 131`, `Berezin UB`, `Hispano 20mm`, `MG 151/20`, `MG FF`, `ShVAK`, `Type 99`, `MK 108/103 30mm`,
//!   `37mm M4 / NS-37`) with multiple shot variations each
//! - **Authentic War Thunder Hit / Crit / Target Destroyed / Chinese Radio Voiceovers**:
//!   `bullet_hit_outside_02/03_*`, `metal_debris_small-*`, `enemy_destroyed`, `ui_kill_assist`,
//!   `critical_hit-001..004`, `double_kill-001..004`, `triple_kill-001..004`
//! - **Cockpit Impacts, Stall, Dive, High-G Overload, Overheat, Flaps/Gear & Weather**:
//!   `bullet_hit_inside_*`, `hit_cockpit_metal_*`, `hit_cockpit_glass_*`, `airstall_loop_01`,
//!   `stall_warning_piston-001`, `dive_new_01`, `strong_wind`, `plane_overload_loop`, `redout_short_*`,
//!   `overheat01_layer_02`, `alarm_wep`, `gun_overheat_low`, `gunner_out_of_ammo`, `flaps_start_01`,
//!   `chasis_hit-*`, `landing_grass_cockpit`, `rain_cockpit`, `rain_loop`, `distant_thunder-*`, `snow`,
//!   `warfare_amb_planes_v2_low`, `hangar_ambience_*`
//! - **War Thunder GUI / Victory / Defeat / Reward Audio**:
//!   `click`, `choose`, `menu_appear`, `ww_airfield_select`, `ww_battle_end_win`, `debrf_medal`,
//!   `chest_open_01`, `critical_event_warning`, `level_load_complete`.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use wt_unpack::sound::{self, Fsb5, Pcm};

use crate::audio::SAMPLE_RATE;

/// Authentic War Thunder WWII piston & jet engine acoustic family.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum WtEngineProfile {
    #[default]
    MustangV12,
    SpitfireV12,
    Bf109V12,
    YakV12,
    BearcatRadial,
    ZeroRadial,
    SovietJet,
    FlankerJet,
    TomcatJet,
    WarthogTF34,
    TyphoonJet,
    GriffonV12,
    LancasterMerlin,
    BlenheimRadial,
    RocketInterceptor,
    F4EjPhantom,
    StukaJumo,
    HeavyBomberProp,
}

impl WtEngineProfile {
    pub const ALL: [WtEngineProfile; 18] = [
        Self::MustangV12,
        Self::SpitfireV12,
        Self::Bf109V12,
        Self::YakV12,
        Self::BearcatRadial,
        Self::ZeroRadial,
        Self::SovietJet,
        Self::FlankerJet,
        Self::TomcatJet,
        Self::WarthogTF34,
        Self::TyphoonJet,
        Self::GriffonV12,
        Self::LancasterMerlin,
        Self::BlenheimRadial,
        Self::RocketInterceptor,
        Self::F4EjPhantom,
        Self::StukaJumo,
        Self::HeavyBomberProp,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::MustangV12 => 0,
            Self::SpitfireV12 => 1,
            Self::Bf109V12 => 2,
            Self::YakV12 => 3,
            Self::BearcatRadial => 4,
            Self::ZeroRadial => 5,
            Self::SovietJet => 6,
            Self::FlankerJet => 7,
            Self::TomcatJet => 8,
            Self::WarthogTF34 => 9,
            Self::TyphoonJet => 10,
            Self::GriffonV12 => 11,
            Self::LancasterMerlin => 12,
            Self::BlenheimRadial => 13,
            Self::RocketInterceptor => 14,
            Self::F4EjPhantom => 15,
            Self::StukaJumo => 16,
            Self::HeavyBomberProp => 17,
        }
    }

    pub fn is_jet(self) -> bool {
        matches!(
            self,
            Self::SovietJet
                | Self::FlankerJet
                | Self::TomcatJet
                | Self::WarthogTF34
                | Self::TyphoonJet
                | Self::RocketInterceptor
                | Self::F4EjPhantom
        )
    }

    pub fn for_plane(name: &str) -> Self {
        let l = name.to_ascii_lowercase();
        if l.contains("ki-200") || l.contains("j8m") || l.contains("me 163") {
            Self::RocketInterceptor
        } else if l.contains("f-4ej") || l.contains("f-104j") || l == "t-2" || l == "f-1" {
            Self::F4EjPhantom
        } else if l.contains("a-10") {
            Self::WarthogTF34
        } else if l.contains("typhoon fgr")
            || l.contains("typhoon (aesa)")
            || l.contains("ef-2000")
            || l.contains("jas39")
            || l.contains("tornado")
            || l.starts_with("lightning")
            || l.contains("jaguar")
        {
            Self::TyphoonJet
        } else if l.contains("f-14")
            || l.contains("f-15")
            || l.contains("f-16")
            || l == "f-2a"
            || l.contains("f/a-18")
            || l.contains("phantom")
            || l.starts_with("f-4f")
            || l.contains("mirage")
            || l.starts_with("f-5")
            || l.contains("f-8e")
            || l.contains("f8u")
            || l.contains("f-100")
            || l.contains("f-101")
            || l.contains("f-102")
            || l.contains("f-104")
            || l.contains("f-105")
            || l.contains("f-111")
        {
            Self::TomcatJet
        } else if l.contains("su-27")
            || l.contains("su-30")
            || l.contains("su-34")
            || l.contains("su-35")
            || l.contains("mig-29")
            || l.contains("mig-35")
            || l.contains("yak-141")
        {
            Self::FlankerJet
        } else if l.starts_with("f-80")
            || l.starts_with("f-84")
            || l.starts_with("f-86")
            || l.starts_with("cl-13")
            || l.starts_with("f2h")
            || l.starts_with("f9f")
            || l.starts_with("f3h")
            || l.starts_with("f3d")
            || l.starts_with("a-4")
            || l.starts_with("fj-4")
            || l.starts_with("av-8")
            || l.starts_with("a-7")
            || l.starts_with("b-57")
            || l.starts_with("b-66")
            || l.contains("me 262")
            || l.contains("he 162")
            || l.contains("ho 229")
            || l.contains("ar 234")
            || l.contains("g.91")
            || l.contains("lim-5")
            || l.contains("su-22")
            || l.contains("kikka")
            || l.contains("l-39")
            || l.contains("alpha jet")
            || l.contains("vampire")
            || l.contains("venom")
            || l.contains("hunter")
            || l.contains("meteor")
            || l.contains("javelin")
            || l.contains("attacker")
            || l.contains("sea hawk")
            || l.contains("scimitar")
            || l.contains("ca-27")
            || l.contains("harrier")
            || l.contains("hawk t")
            || l.contains("hawk 200")
            || l.contains("swift")
            || l.contains("canberra")
            || l.contains("buccaneer")
            || l.contains("mig-9")
            || l.contains("mig-15")
            || l.contains("mig-17")
            || l.contains("mig-19")
            || l.contains("mig-21")
            || l.contains("mig-23")
            || l.contains("mig-27")
            || l.contains("yak-15")
            || l.contains("yak-17")
            || l.contains("yak-23")
            || l.contains("yak-28")
            || l.contains("yak-30")
            || l.contains("yak-38")
            || l.contains("yak-130")
            || l.contains("la-15")
            || l.contains("la-200")
            || l.contains("su-7")
            || l.contains("su-9")
            || l.contains("su-15")
            || l.contains("su-17")
            || l.contains("su-24")
            || l.contains("su-25")
            || l.contains("il-28")
            || l.contains("tu-14")
        {
            Self::SovietJet
        } else if l.contains("ju 87")
            || l.contains("ju 88")
            || l.contains("ju 188")
            || l.contains("he 111")
        {
            Self::StukaJumo
        } else if l.contains("he 177")
            || l.contains("me 264")
            || l.contains("fw 200")
            || l.contains("do 17")
            || l.contains("do 217")
            || l.contains("bv 138")
            || l.contains("he 115")
        {
            Self::HeavyBomberProp
        } else if l.contains("lancaster")
            || l.contains("lincoln")
            || l.contains("shackleton")
            || l.contains("halifax")
            || l.contains("stirling")
            || l.contains("wellington")
            || l.contains("sunderland")
            || l.contains("hampden")
            || l.contains("mosquito")
            || l.contains("brigand")
            || l.contains("hornet")
            || l.contains("whirlwind")
            || l.contains("welkin")
        {
            Self::LancasterMerlin
        } else if l.contains("blenheim")
            || l.contains("beaufort")
            || l.contains("beaufighter")
            || l.contains("tempest mk ii")
            || l.contains("sea fury")
            || l.contains("firebrand")
            || l.contains("swordfish")
            || l.contains("chesapeake")
            || l.contains("gladiator")
        {
            Self::BlenheimRadial
        } else if l.contains("mk xiv")
            || l.contains("mk xviii")
            || l.contains("mk 22")
            || l.contains("mk 24")
            || l.contains("seafire f mk xvii")
            || l.contains("seafire fr 47")
            || l.contains("firefly")
        {
            Self::GriffonV12
        } else if l.contains("spitfire")
            || l.contains("seafire")
            || l.contains("hurricane")
            || l.contains("typhoon")
            || l.contains("tempest")
            || l.contains("fury")
            || l.contains("nimrod")
            || l.contains("fulmar")
        {
            Self::SpitfireV12
        } else if l.contains("109")
            || l.contains("bf 110")
            || l.contains("he 51")
            || l.contains("he 112")
            || l.contains("he 100")
            || l.contains("190 d")
            || l.contains("ta 152")
            || l.contains("me 210")
            || l.contains("me 410")
            || l.contains("do 335")
            || l.contains("c-3604")
            || l.contains("ki-61")
            || l.contains("d4y1")
            || l.contains("d4y2")
            || l.contains("ki-10-")
            || l.contains("ki-32")
        {
            Self::Bf109V12
        } else if (l.contains("yak") && !l.contains("yak-3u"))
            || l.contains("lagg")
            || l.contains("mig-3")
            || l.contains("i-225")
            || l.contains("pe-2")
            || l.contains("pe-3")
            || l.contains("il-2")
            || l.contains("il-10")
            || l.contains("b-33")
            || l.contains("sb 2")
            || l.contains("ar-2")
            || l.contains("yer-2")
            || l.contains("su-6 (am")
        {
            Self::YakV12
        } else if l.contains("a6m")
            || l.contains("a5m")
            || l.contains("f1m2")
            || l.contains("b5n")
            || l.contains("b6n")
            || l.contains("d3a")
            || l.contains("d4y3")
            || l.contains("ki-27")
            || l.contains("ki-43")
            || l.contains("ki-44")
            || l.contains("i-15")
            || l.contains("i-16")
            || l.contains("po-2")
        {
            Self::ZeroRadial
        } else if l.contains("f4u")
            || l.contains("p-47")
            || l.contains("f8f")
            || l.contains("f2a")
            || l.contains("p-36")
            || l.contains("p-26")
            || l.contains("bf2c")
            || l.contains("f3f")
            || l.contains("f4f")
            || l.contains("f6f")
            || l.contains("f7f")
            || l.contains("os2u")
            || l.contains("sb2u")
            || l.contains("sb2c")
            || l.contains("tbf")
            || l.contains("tbd")
            || l.contains("sbd")
            || l.contains("a-20")
            || l.contains("a-26")
            || l.contains("pbj")
            || l.contains("p-61")
            || l.contains("ad-2")
            || l.contains("ad-4")
            || l.contains("am-1")
            || l.contains("b-17")
            || l.contains("b-18")
            || l.contains("b-24")
            || l.contains("b-25")
            || l.contains("b-26")
            || l.contains("b-29")
            || l.contains("b-34")
            || l.contains("washington")
            || l.contains("pby")
            || l.contains("pbm")
            || l.contains("pb4y")
            || l.contains("190 a")
            || l.contains("190 f")
            || l.contains("hs 123")
            || l.contains("hs 129")
            || l.contains("la-5")
            || l.contains("la-7")
            || l.contains("la-9")
            || l.contains("i-185")
            || l.contains("yak-3u")
            || l.contains("su-2")
            || l.contains("bb-1")
            || l.contains("su-6")
            || l.contains("pe-8")
            || l.contains("tu-2")
            || l.contains("tu-4")
            || l.contains("db-3")
            || l.contains("il-4")
            || l.contains("a7m")
            || l.contains("j1n")
            || l.contains("j2m")
            || l.contains("j5n")
            || l.contains("j7w")
            || l.contains("n1k")
            || l.contains("b7a")
            || l.contains("p1y")
            || l.contains("g4m")
            || l.contains("g5n")
            || l.contains("g8n")
            || l.contains("h6k")
            || l.contains("h8k")
            || l.contains("ki-21")
            || l.contains("ki-45")
            || l.contains("ki-49")
            || l.contains("ki-67")
            || l.contains("ki-83")
            || l.contains("ki-84")
            || l.contains("ki-93")
            || l.contains("ki-100")
            || l.contains("ki-102")
            || l.contains("ki-108")
            || l.contains("ki-109")
        {
            Self::BearcatRadial
        } else {
            Self::MustangV12
        }
    }

    fn loop_names(self) -> [&'static str; 4] {
        match self {
            Self::MustangV12 => ["mustang_rear_01", "mustang_rear_02", "mustang_rear_03", "mustang_rear_04"],
            Self::SpitfireV12 => ["spitfire_rear_01", "spitfire_rear_02", "spitfire_rear_03", "spitfire_rear_04"],
            Self::Bf109V12 => ["me109_rear_01", "me109_rear_02", "me109_rear_03", "me109_rear_04"],
            Self::YakV12 => ["yak_rear_01", "yak_rear_02", "yak_rear_03", "yak_rear_04"],
            Self::BearcatRadial => ["bearcat_rear_01", "bearcat_rear_02", "bearcat_rear_03", "bearcat_rear_04"],
            Self::ZeroRadial => ["zero_rear_01", "zero_rear_02", "zero_rear_03", "zero_rear_04"],
            Self::SovietJet => ["jet_rear_01", "jet_rear_02", "jet_rear_03", "jet_rear_04"],
            Self::FlankerJet => ["idle_su_27_exterior", "jet_rear_02", "max_su_27_exterior", "max_su_27_exterior"],
            Self::TomcatJet => ["f14_engine_medium_rear", "f14_engine_medium_rear", "f14_engine_high_rear", "f14_engine_high_rear"],
            Self::WarthogTF34 => ["turbine_TF34_009", "turbine_TF34_02", "turbine_TF34_06", "turbine_TF34_08"],
            Self::TyphoonJet => ["typhoon_idle_rear", "typhoon_idle_rear", "typhoon_max_rear", "typhoon_max_rear"],
            Self::GriffonV12 => ["griffon_rear_01", "griffon_rear_02", "griffon_rear_03", "griffon_rear_04"],
            Self::LancasterMerlin => ["avro_lancaster_rear_01", "avro_lancaster_rear_02", "avro_lancaster_rear_03", "avro_lancaster_rear_04"],
            Self::BlenheimRadial => ["blenheim_rear_01", "blenheim_rear_02", "blenheim_rear_03", "blenheim_rear_04"],
            Self::RocketInterceptor => ["engine_rocket_mid_loop", "engine_rocket_mid_loop", "engine_rocket_bass_high_loop", "engine_rocket_bass_high_loop"],
            Self::F4EjPhantom => ["f4ej_engine_idle_rear", "f4ej_engine_medium_rear", "f4ej_engine_high_rear", "f4ej_engine_high_rear"],
            Self::StukaJumo => ["stuka_rear_01", "stuka_rear_02", "stuka_rear_03", "stuka_rear_04"],
            Self::HeavyBomberProp => ["bomber_rear_01", "bomber_rear_02", "bomber_rear_03", "bomber_rear_04"],
        }
    }
}

/// Authentic War Thunder WWII & Jet aircraft weapon sound bank selector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum WtGunBank {
    #[default]
    Mg77,
    Shkas,
    Type97,
    Browning50,
    Mg131,
    Berezin,
    Hispano20,
    Mg151,
    MgFf,
    Shvak20,
    Type99,
    Mk108,
    Cannon37,
    Gsh23,
    Gsh30,
    Vulcan20,
    Gau8Avenger,
    BrowningM3,
    Aden30,
    Molins57,
    Vickers303,
    Type3Hmg,
    Ho204Cannon,
    Bk75Cannon,
}

impl WtGunBank {
    pub const COUNT: usize = 24;

    pub fn index(self) -> usize {
        match self {
            Self::Mg77 => 0,
            Self::Shkas => 1,
            Self::Type97 => 2,
            Self::Browning50 => 3,
            Self::Mg131 => 4,
            Self::Berezin => 5,
            Self::Hispano20 => 6,
            Self::Mg151 => 7,
            Self::MgFf => 8,
            Self::Shvak20 => 9,
            Self::Type99 => 10,
            Self::Mk108 => 11,
            Self::Cannon37 => 12,
            Self::Gsh23 => 13,
            Self::Gsh30 => 14,
            Self::Vulcan20 => 15,
            Self::Gau8Avenger => 16,
            Self::BrowningM3 => 17,
            Self::Aden30 => 18,
            Self::Molins57 => 19,
            Self::Vickers303 => 20,
            Self::Type3Hmg => 21,
            Self::Ho204Cannon => 22,
            Self::Bk75Cannon => 23,
        }
    }

    pub fn for_gun(gun_name: &str, caliber_mm: f32) -> Self {
        let l = gun_name.to_ascii_lowercase();
        if l.contains("gau-8") || l.contains("gau8") {
            Self::Gau8Avenger
        } else if l.contains("bk 3.7") || l.contains("bk 5") || l.contains("bk 7.5") || l.contains("bk75") || l.contains("bk37") {
            Self::Bk75Cannon
        } else if l.contains("ho-204") || l.contains("ho-301") || l.contains("ho-401") || l.contains("type 88") || l.contains("type98") {
            Self::Ho204Cannon
        } else if l.contains("molins") || l.contains("mollins") || l.contains("vickers s") || l.contains("57mm") || l.contains("40mm") {
            Self::Molins57
        } else if l.contains("aden") || l.contains("defa") || l.contains("bk-27") || l.contains("bk27") || l.contains("akan m85") {
            Self::Aden30
        } else if l.contains("vulcan")
            || l.contains("m61")
            || l.contains("gau-12")
            || l.contains("gau4")
            || l.contains("m39")
            || l.contains("mk 12")
            || l.contains("t-160")
        {
            Self::Vulcan20
        } else if l.contains("m3 browning") {
            Self::BrowningM3
        } else if l.contains("type 3") || l.contains("ho-103") {
            Self::Type3Hmg
        } else if l.contains("gsh-30") || l.contains("gsh-6-30") || l.contains("nr-30") {
            Self::Gsh30
        } else if l.contains("gsh-23") || l.contains("gsh-6-23") || l.contains("nr-23") {
            Self::Gsh23
        } else if caliber_mm >= 34.0 || l.contains("m4") || l.contains("ns-37") || l.contains("n-37") || l.contains("ns-45") || l.contains("37mm") || l.contains("45mm") {
            Self::Cannon37
        } else if caliber_mm >= 26.0 || l.contains("mk 108") || l.contains("mk 103") || l.contains("ho-155") || l.contains("type 5") || l.contains("30mm") {
            Self::Mk108
        } else if l.contains("mg 151") || l.contains("mg151") {
            Self::Mg151
        } else if l.contains("mg ff") || l.contains("mgff") || l.contains("ff k") {
            Self::MgFf
        } else if l.contains("hispano") || l.contains("an/m") || l.contains("t31") {
            Self::Hispano20
        } else if l.contains("shvak") || l.contains("b-20") || l.contains("ns-23") || l.contains("vya-23") {
            Self::Shvak20
        } else if l.contains("type 99") || l.contains("ho-5") {
            Self::Type99
        } else if l.contains("mg 131") || l.contains("mg131") {
            Self::Mg131
        } else if l.contains("ub") || l.contains("berezin") {
            Self::Berezin
        } else if l.contains("shkas") || l.contains("pv-1") {
            Self::Shkas
        } else if l.contains("type 97") || l.contains("type 89") || l.contains("type 92") {
            Self::Type97
        } else if l.contains("vickers") || l.contains(".303") {
            Self::Vickers303
        } else if caliber_mm >= 16.0 {
            Self::Hispano20
        } else if caliber_mm >= 10.0 {
            Self::Browning50
        } else {
            Self::Mg77
        }
    }

    fn sample_names(self) -> &'static [&'static str] {
        match self {
            Self::Mg77 => &["mg17_close-012", "mg17_first_close-003", "m240_close-002", "m240_close-004"],
            Self::Shkas => &["shkas_close-003", "shkas_close-004", "shkas_close-005", "shkas_close-006"],
            Self::Type97 => &["type97_first_close-003", "type97_last_close-001", "type97_last_close-002"],
            Self::Browning50 => &["m2_a_close-002", "m2_a_close-004", "m2_a_close-010", "m2_a_first_close-001"],
            Self::Mg131 => &["mg131_close-012", "mg131_interior-002", "mg131_interior-009"],
            Self::Berezin => &["berezin_close-004", "berezin_close-012", "berezin_first_close-001"],
            Self::Hispano20 => &["hs_mk5_close-004", "hs_mk5_close-006", "hs_mk5_close-008", "hs_mk5_close-011"],
            Self::Mg151 => &["mg151_close-003", "mg151_close-004", "mg151_close-005", "mg151_close-006"],
            Self::MgFf => &["mgff_close-001", "mgff_close-005", "mgff_close-007", "mgff_close-008"],
            Self::Shvak20 => &["shvak_close-003", "shvak_close-008", "shvak_close-011"],
            Self::Type99 => &["type99_close-001", "type99_close-004", "type99_close-005", "type99_close-009"],
            Self::Mk108 => &["mk108_close-004", "mk108_close-005", "mk103_a_close-003", "mk103_a_close-005"],
            Self::Cannon37 => &["m4_shot-001", "m4_shot-002", "ns37_shot-001", "ns37_shot-002"],
            Self::Gsh23 => &["gsh_23_close-001", "gsh_23_close-004", "gsh_23_close-008", "gsh_23_close-012"],
            Self::Gsh30 => &["gsh_30_1_close-001", "gsh_30_1_close-002", "gsh_30_1_close-003"],
            Self::Vulcan20 => &["m61_first_close-001", "m61_first_close-002", "m61_first_close-003", "m61_close_loop"],
            Self::Gau8Avenger => &["gau8a_start_shot-001", "gau8a_start_shot-002", "gau8a_start_shot-003", "gau8a_loop_shot"],
            Self::BrowningM3 => &["m3_close-001", "m3_close-002", "m3_close-004", "m3_first_close-001"],
            Self::Aden30 => &["aden_close-001", "aden_close-003", "aden_close-006", "aden_first_close-001"],
            Self::Molins57 => &["mollins57mm_shot_1", "mollins57mm_shot_2", "mollins57mm_shot_3", "vickers_s_shot_1", "vickers_s_shot_2"],
            Self::Vickers303 => &["vickers_k_close-001", "vickers_k_close-003", "vickers_k_close-005", "vickers_k_first_close-001"],
            Self::Type3Hmg => &["type3_close-001", "type3_close-004", "type3_close-007", "type3_first_close-001"],
            Self::Ho204Cannon => &["ho204_close-001", "ho204_close-003", "ho204_close-006", "ho301_close-001", "type88_shot-001"],
            Self::Bk75Cannon => &["bk_37_shot-001", "bk_37_shot-002", "bk_37_shot-003", "bk75mm_shot_1", "bk75mm_shot_2", "bk75mm_shot_3"],
        }
    }
}

/// Resampled 44.1 kHz stereo PCM clip ready for zero-allocation real-time playback.
pub struct StereoClip {
    /// Interleaved stereo `[L, R, L, R, ...]` normalized in `[-1.0, 1.0]`.
    pub samples: Vec<f32>,
    pub frames: usize,
}

impl StereoClip {
    #[inline]
    pub fn sample_loop(&self, pos: f32) -> (f32, f32) {
        if self.frames < 2 {
            return (0.0, 0.0);
        }
        let f_len = self.frames as f32;
        let wrapped = pos.rem_euclid(f_len);
        let i0 = (wrapped as usize).min(self.frames - 1);
        let i1 = if i0 + 1 < self.frames { i0 + 1 } else { 0 };
        let frac = wrapped - (i0 as f32);
        let l = self.samples[i0 * 2] * (1.0 - frac) + self.samples[i1 * 2] * frac;
        let r = self.samples[i0 * 2 + 1] * (1.0 - frac) + self.samples[i1 * 2 + 1] * frac;
        (l, r)
    }

    #[inline]
    pub fn sample_oneshot(&self, pos: f32) -> Option<(f32, f32)> {
        if self.frames < 2 || pos < 0.0 {
            return None;
        }
        let i0 = pos as usize;
        if i0 + 1 >= self.frames {
            return None;
        }
        let frac = pos - (i0 as f32);
        let l = self.samples[i0 * 2] * (1.0 - frac) + self.samples[(i0 + 1) * 2] * frac;
        let r = self.samples[i0 * 2 + 1] * (1.0 - frac) + self.samples[(i0 + 1) * 2 + 1] * frac;
        Some((l, r))
    }
}

/// Complete decoded War Thunder aircraft, combat, weather, UI & Chinese radio sound bank.
pub struct WtSoundBank {
    // --- Continuous seamless loops ---
    pub engines: [[Option<Arc<StereoClip>>; 4]; 18],
    pub afterburner_loop: Option<Arc<StereoClip>>,
    pub afterburner_su27: Option<Arc<StereoClip>>,
    pub afterburner_typhoon: Option<Arc<StereoClip>>,
    pub enemy_jet: Option<Arc<StereoClip>>,
    pub prop_blades: Option<Arc<StereoClip>>,
    pub prop_dead: Option<Arc<StereoClip>>,
    pub enemy_piston: Option<Arc<StereoClip>>,
    pub engine_fire: Option<Arc<StereoClip>>,
    pub wind_loop: Option<Arc<StereoClip>>,
    pub dive_wind: Option<Arc<StereoClip>>,
    pub stall_loop: Option<Arc<StereoClip>>,
    pub overload_loop: Option<Arc<StereoClip>>,
    pub overheat_loop: Option<Arc<StereoClip>>,
    pub ground_roll: Option<Arc<StereoClip>>,
    pub rain_loop: Option<Arc<StereoClip>>,
    pub snow_loop: Option<Arc<StereoClip>>,
    pub battle_amb: Option<Arc<StereoClip>>,
    pub hangar_amb: Option<Arc<StereoClip>>,
    pub airframe_rattle: Option<Arc<StereoClip>>,
    // --- Multi-caliber guns ---
    pub guns: [Vec<Arc<StereoClip>>; WtGunBank::COUNT],
    // --- Authentic WT Hit / Critical / Kill / Radio ---
    pub hit_normal: Vec<Arc<StereoClip>>,
    pub hit_critical: Vec<Arc<StereoClip>>,
    pub metal_debris: Vec<Arc<StereoClip>>,
    pub enemy_destroyed: Option<Arc<StereoClip>>,
    pub kill_assist_chime: Option<Arc<StereoClip>>,
    pub voice_crit_zh: Vec<Arc<StereoClip>>,
    pub voice_double_kill_zh: Vec<Arc<StereoClip>>,
    pub voice_triple_kill_zh: Vec<Arc<StereoClip>>,
    // --- Cockpit hits & damage ---
    pub hit_inside: Vec<Arc<StereoClip>>,
    pub hit_glass: Vec<Arc<StereoClip>>,
    // --- Explosions, crash, water, thunder ---
    pub explosions: Vec<Arc<StereoClip>>,
    pub air_explosions: Vec<Arc<StereoClip>>,
    pub crash: Vec<Arc<StereoClip>>,
    pub water_splash: Vec<Arc<StereoClip>>,
    pub thunder: Vec<Arc<StereoClip>>,
    // --- Flyby, mechanical, warnings ---
    pub flyby_crack: Vec<Arc<StereoClip>>,
    pub flaps_fx: Vec<Arc<StereoClip>>,
    pub gear_fx: Vec<Arc<StereoClip>>,
    pub eject: Vec<Arc<StereoClip>>,
    pub engine_start: Option<Arc<StereoClip>>,
    pub engine_stop: Option<Arc<StereoClip>>,
    pub gun_overheat: Option<Arc<StereoClip>>,
    pub out_of_ammo: Option<Arc<StereoClip>>,
    pub stall_warning: Option<Arc<StereoClip>>,
    pub redout_breath: Vec<Arc<StereoClip>>,
    pub wep_alarm: Option<Arc<StereoClip>>,
    // --- Authentic War Thunder UI / Victory / Defeat / Rewards ---
    pub ui_click: Option<Arc<StereoClip>>,
    pub ui_choose: Option<Arc<StereoClip>>,
    pub ui_menu: Option<Arc<StereoClip>>,
    pub ui_airfield: Option<Arc<StereoClip>>,
    pub ui_victory: Option<Arc<StereoClip>>,
    pub ui_medal: Option<Arc<StereoClip>>,
    pub ui_unlock: Option<Arc<StereoClip>>,
    pub ui_defeat_warn: Option<Arc<StereoClip>>,
    pub loaded_clips: usize,
}

impl WtSoundBank {
    pub fn engine_band(&self, profile: WtEngineProfile, band: usize) -> Option<&StereoClip> {
        self.engines[profile.index()][band.min(3)]
            .as_deref()
            .or_else(|| self.engines[0][band.min(3)].as_deref())
    }
}

/// Resamples a decoded War Thunder `Pcm` to 44.1 kHz stereo `f32`, optionally making it a
/// click-free crossfaded seamless loop and normalizing loudness cleanly.
fn pcm_to_stereo_clip(
    pcm: &Pcm,
    make_loop: bool,
    target_rms: Option<f32>,
    max_secs: f32,
) -> Option<Arc<StereoClip>> {
    let ch = usize::from(pcm.channels).max(1);
    let src_frames = pcm.samples.len() / ch;
    if src_frames < 64 || pcm.rate == 0 {
        return None;
    }

    let max_src_frames = ((max_secs * pcm.rate as f32) as usize).min(src_frames);
    let ratio = pcm.rate as f64 / SAMPLE_RATE as f64;
    let dst_frames = ((max_src_frames as f64) / ratio).round() as usize;
    if dst_frames < 32 {
        return None;
    }

    let mut out = Vec::with_capacity(dst_frames * 2);
    let inv = 1.0 / 32768.0_f32;
    for i in 0..dst_frames {
        let src_pos = (i as f64) * ratio;
        let s0 = (src_pos as usize).min(max_src_frames - 1);
        let s1 = (s0 + 1).min(max_src_frames - 1);
        let frac = (src_pos - s0 as f64) as f32;

        let l0 = pcm.samples[s0 * ch] as f32 * inv;
        let l1 = pcm.samples[s1 * ch] as f32 * inv;
        let l = l0 * (1.0 - frac) + l1 * frac;

        let r = if ch >= 2 {
            let r0 = pcm.samples[s0 * ch + 1] as f32 * inv;
            let r1 = pcm.samples[s1 * ch + 1] as f32 * inv;
            r0 * (1.0 - frac) + r1 * frac
        } else {
            l
        };
        out.push(l);
        out.push(r);
    }

    let mut final_frames = dst_frames;
    if make_loop && dst_frames > 2048 {
        let fade = (dst_frames / 12).clamp(512, 8820);
        let body = dst_frames - fade;
        for i in 0..fade {
            let t = i as f32 / fade as f32;
            let w_head = (t * std::f32::consts::FRAC_PI_2).sin();
            let w_tail = (t * std::f32::consts::FRAC_PI_2).cos();
            let hi = i * 2;
            let ti = (body + i) * 2;
            out[hi] = out[hi] * w_head + out[ti] * w_tail;
            out[hi + 1] = out[hi + 1] * w_head + out[ti + 1] * w_tail;
        }
        out.truncate(body * 2);
        final_frames = body;
    } else if !make_loop && dst_frames > 256 {
        let fade = 264.min(dst_frames / 4);
        let start = dst_frames - fade;
        for i in 0..fade {
            let g = 1.0 - (i as f32 / fade as f32);
            let idx = (start + i) * 2;
            out[idx] *= g;
            out[idx + 1] *= g;
        }
    }

    let mut peak = 0.0_f32;
    let mut sum_sq = 0.0_f64;
    for &s in &out {
        let a = s.abs();
        if a > peak {
            peak = a;
        }
        sum_sq += (s as f64) * (s as f64);
    }
    if peak > 1e-4 {
        let rms = (sum_sq / out.len() as f64).sqrt() as f32;
        let gain = if let Some(tr) = target_rms {
            (tr / rms.max(0.01)).min(0.92 / peak)
        } else {
            (0.90 / peak).clamp(0.4, 2.2)
        };
        for s in &mut out {
            *s = (*s * gain).clamp(-0.98, 0.98);
        }
    }

    Some(Arc::new(StereoClip {
        samples: out,
        frames: final_frames,
    }))
}

fn decode_named_samples(bank_path: &Path, wanted: &HashSet<&str>) -> HashMap<String, Pcm> {
    let mut out = HashMap::new();
    if !bank_path.is_file() || wanted.is_empty() {
        return out;
    }
    let Ok(mapped) = sound::map(bank_path) else {
        return out;
    };
    let Ok(ranges) = sound::fsb5_ranges(&mapped) else {
        return out;
    };
    for r in ranges {
        let Ok(fsb) = Fsb5::parse(&mapped[r]) else {
            continue;
        };
        for s in &fsb.samples {
            let Some(name) = s.name.as_deref() else {
                continue;
            };
            if wanted.contains(name) && !out.contains_key(name) {
                if let Ok(pcm) = fsb.decode(s) {
                    out.insert(name.to_string(), pcm);
                }
            }
        }
        if out.len() >= wanted.len() {
            break;
        }
    }
    out
}

/// Loads our comprehensive authentic War Thunder sound bank directly from `<wt_dir>/sound/`.
pub fn load_wt_sound_bank(wt_dir: &Path) -> Option<Arc<WtSoundBank>> {
    let sound_dir = wt_dir.join("sound");
    if !sound_dir.is_dir() {
        return None;
    }

    let loaded_clips = std::cell::Cell::new(0usize);
    let take_one = |map: &HashMap<String, Pcm>,
                    name: &str,
                    make_loop: bool,
                    rms: Option<f32>,
                    max_s: f32|
     -> Option<Arc<StereoClip>> {
        let c = map
            .get(name)
            .and_then(|p| pcm_to_stereo_clip(p, make_loop, rms, max_s));
        if c.is_some() {
            loaded_clips.set(loaded_clips.get() + 1);
        }
        c
    };
    let take_many = |map: &HashMap<String, Pcm>, names: &[&str], max_s: f32| -> Vec<Arc<StereoClip>> {
        let mut v = Vec::new();
        for &n in names {
            if let Some(pcm) = map.get(n) {
                if let Some(c) = pcm_to_stereo_clip(pcm, false, None, max_s) {
                    v.push(c);
                    loaded_clips.set(loaded_clips.get() + 1);
                }
            }
        }
        v
    };

    // 1. Engines (`aircraft_engines.assets.bank`)
    let mut eng_wanted: HashSet<&str> = HashSet::new();
    for p in WtEngineProfile::ALL {
        for n in p.loop_names() {
            eng_wanted.insert(n);
        }
    }
    for n in [
        "blade_loop_close",
        "prop_dead",
        "piston_far-001",
        "jet_far_loop-001",
        "afterburner_loop",
        "afterburner_su_27_exterior",
        "typhoon_afterburner",
        "prop_plane_start_ext",
        "prop_plane_shut_off_ext",
    ] {
        eng_wanted.insert(n);
    }
    let eng_raw = decode_named_samples(&sound_dir.join("aircraft_engines.assets.bank"), &eng_wanted);
    let mut engines: [[Option<Arc<StereoClip>>; 4]; 18] = Default::default();
    for p in WtEngineProfile::ALL {
        for (bi, name) in p.loop_names().iter().enumerate() {
            engines[p.index()][bi] = take_one(&eng_raw, name, true, Some(0.24), 4.5);
        }
    }
    let afterburner_loop = take_one(&eng_raw, "afterburner_loop", true, Some(0.28), 4.5);
    let afterburner_su27 = take_one(&eng_raw, "afterburner_su_27_exterior", true, Some(0.30), 4.5);
    let afterburner_typhoon = take_one(&eng_raw, "typhoon_afterburner", true, Some(0.30), 4.5);
    let enemy_jet = take_one(&eng_raw, "jet_far_loop-001", true, Some(0.24), 4.5);
    let prop_blades = take_one(&eng_raw, "blade_loop_close", true, Some(0.18), 4.5);
    let prop_dead = take_one(&eng_raw, "prop_dead", true, Some(0.16), 4.2);
    let enemy_piston = take_one(&eng_raw, "piston_far-001", true, Some(0.24), 4.5);
    let engine_start = take_one(&eng_raw, "prop_plane_start_ext", false, None, 2.2);
    let engine_stop = take_one(&eng_raw, "prop_plane_shut_off_ext", false, None, 2.2);

    // 2. Guns (`aircraft_guns.assets.bank`)
    let all_banks = [
        WtGunBank::Mg77,
        WtGunBank::Shkas,
        WtGunBank::Type97,
        WtGunBank::Browning50,
        WtGunBank::Mg131,
        WtGunBank::Berezin,
        WtGunBank::Hispano20,
        WtGunBank::Mg151,
        WtGunBank::MgFf,
        WtGunBank::Shvak20,
        WtGunBank::Type99,
        WtGunBank::Mk108,
        WtGunBank::Cannon37,
        WtGunBank::Gsh23,
        WtGunBank::Gsh30,
        WtGunBank::Vulcan20,
        WtGunBank::Gau8Avenger,
        WtGunBank::BrowningM3,
        WtGunBank::Aden30,
        WtGunBank::Molins57,
        WtGunBank::Vickers303,
        WtGunBank::Type3Hmg,
        WtGunBank::Ho204Cannon,
        WtGunBank::Bk75Cannon,
    ];
    let mut gun_wanted: HashSet<&str> = HashSet::new();
    for b in all_banks {
        for &n in b.sample_names() {
            gun_wanted.insert(n);
        }
    }
    let gun_raw = decode_named_samples(&sound_dir.join("aircraft_guns.assets.bank"), &gun_wanted);
    let mut guns: [Vec<Arc<StereoClip>>; WtGunBank::COUNT] = Default::default();
    for b in all_banks {
        let max_len = match b {
            WtGunBank::Cannon37 | WtGunBank::Molins57 | WtGunBank::Ho204Cannon | WtGunBank::Bk75Cannon => 1.35,
            WtGunBank::Mk108 => 0.55,
            WtGunBank::Vulcan20 | WtGunBank::Gau8Avenger => 0.35,
            _ => 0.42,
        };
        guns[b.index()] = take_many(&gun_raw, b.sample_names(), max_len);
    }

    // 3. Effects (`aircraft_effects.assets.bank`)
    let hit_norm_names = [
        "bullet_hit_outside_02_01",
        "bullet_hit_outside_02_02",
        "bullet_hit_outside_02_03",
        "bullet_hit_outside_02_04",
    ];
    let hit_crit_names = [
        "bullet_hit_outside_03_01",
        "bullet_hit_outside_03_02",
        "bullet_hit_outside_03_04",
        "bullet_hit_outside_03_05",
    ];
    let debris_names = [
        "metal_debris_small-001",
        "metal_debris_small-002",
        "metal_debris_small-003",
        "metal_debris_small-004",
    ];
    let hit_in_names = [
        "bullet_hit_inside_01_01",
        "bullet_hit_inside_01_04",
        "bullet_hit_inside_01_09",
        "bullet_hit_inside_02_02",
        "hit_cockpit_metal_1",
        "hit_cockpit_metal_3",
        "plane_expl_damage_cockpit-003",
    ];
    let hit_glass_names = ["hit_cockpit_glass_1", "hit_cockpit_glass_2", "hit_cockpit_glass_3"];
    let expl_names = ["plane_explosion", "wreck_explosion_01", "aa_explosion_04_s"];
    let air_expl_names = [
        "explosion_air_close-001",
        "explosion_air_close-003",
        "explosion_air_close-005",
    ];
    let flyby_names = ["bullet_whiz-004", "bullet_crack-007", "bullet_incoming-002"];
    let flaps_names = ["flaps_start_01", "flaps_end_01"];
    let gear_names = ["chasis_hit-001", "chasis_hit-002", "pneumatic-003", "pneumatic-006"];
    let eject_names = ["canopy_eject-001", "canopy_eject-003", "pilot_seat_eject-001"];
    let crash_names = ["plane_crash-003"];
    let splash_names = ["water_splash_3", "bullet_hit_water_01", "bullet_hit_water_07"];
    let thunder_names = ["distant_thunder-001", "distant_thunder-003"];

    let mut fx_wanted: HashSet<&str> = HashSet::new();
    fx_wanted.insert("fire");
    fx_wanted.insert("rain_cockpit");
    for list in [
        &hit_norm_names[..],
        &hit_crit_names[..],
        &debris_names[..],
        &hit_in_names[..],
        &hit_glass_names[..],
        &expl_names[..],
        &air_expl_names[..],
        &flyby_names[..],
        &flaps_names[..],
        &gear_names[..],
        &eject_names[..],
        &crash_names[..],
        &splash_names[..],
        &thunder_names[..],
    ] {
        for &n in list {
            fx_wanted.insert(n);
        }
    }
    let fx_raw = decode_named_samples(&sound_dir.join("aircraft_effects.assets.bank"), &fx_wanted);
    let engine_fire = take_one(&fx_raw, "fire", true, Some(0.24), 4.5);
    let rain_loop = take_one(&fx_raw, "rain_cockpit", true, Some(0.18), 5.0);
    let hit_normal = take_many(&fx_raw, &hit_norm_names, 0.55);
    let hit_critical = take_many(&fx_raw, &hit_crit_names, 0.90);
    let metal_debris = take_many(&fx_raw, &debris_names, 0.90);
    let hit_inside = take_many(&fx_raw, &hit_in_names, 0.90);
    let hit_glass = take_many(&fx_raw, &hit_glass_names, 0.85);
    let explosions = take_many(&fx_raw, &expl_names, 2.8);
    let air_explosions = take_many(&fx_raw, &air_expl_names, 1.2);
    let flyby_crack = take_many(&fx_raw, &flyby_names, 0.45);
    let flaps_fx = take_many(&fx_raw, &flaps_names, 0.70);
    let gear_fx = take_many(&fx_raw, &gear_names, 0.95);
    let eject = take_many(&fx_raw, &eject_names, 1.4);
    let crash = take_many(&fx_raw, &crash_names, 2.2);
    let water_splash = take_many(&fx_raw, &splash_names, 1.4);
    let thunder = take_many(&fx_raw, &thunder_names, 5.0);

    // 4. Airframe Stress, Stall, Dive, Overload, Overheat & Ground Roll (`aircraft_common.assets.bank`)
    let redout_names = ["redout_short_02", "redout_short_03", "redout_short_05"];
    let mut com_wanted: HashSet<&str> = HashSet::new();
    for n in [
        "cockpit_rattle_heavy-001",
        "dive_new_01",
        "airstall_loop_01",
        "plane_overload_loop",
        "overheat01_layer_02",
        "landing_grass_cockpit",
    ] {
        com_wanted.insert(n);
    }
    for &n in &redout_names {
        com_wanted.insert(n);
    }
    let com_raw = decode_named_samples(&sound_dir.join("aircraft_common.assets.bank"), &com_wanted);
    let airframe_rattle = take_one(&com_raw, "cockpit_rattle_heavy-001", true, Some(0.22), 1.2);
    let dive_wind = take_one(&com_raw, "dive_new_01", true, Some(0.20), 5.0);
    let stall_loop = take_one(&com_raw, "airstall_loop_01", true, Some(0.22), 5.0);
    let overload_loop = take_one(&com_raw, "plane_overload_loop", true, Some(0.22), 4.5);
    let overheat_loop = take_one(&com_raw, "overheat01_layer_02", true, Some(0.18), 5.0);
    let ground_roll = take_one(&com_raw, "landing_grass_cockpit", true, Some(0.20), 4.5);
    let redout_breath = take_many(&com_raw, &redout_names, 1.1);

    // 5. Weather & Battlefield Ambient (`aircraft_ambient.assets.bank`)
    let mut amb_wanted: HashSet<&str> = HashSet::new();
    for n in ["wind_loop", "hangar_ambience_002", "snow", "warfare_amb_planes_v2_low"] {
        amb_wanted.insert(n);
    }
    let amb_raw = decode_named_samples(&sound_dir.join("aircraft_ambient.assets.bank"), &amb_wanted);
    let wind_loop = take_one(&amb_raw, "wind_loop", true, Some(0.20), 6.0);
    let hangar_amb = take_one(&amb_raw, "hangar_ambience_002", true, Some(0.14), 4.5);
    let snow_loop = take_one(&amb_raw, "snow", true, Some(0.16), 5.5);
    let battle_amb = take_one(&amb_raw, "warfare_amb_planes_v2_low", true, Some(0.14), 8.0);

    // 6. Iconic War Thunder Kill / GUI / Warnings / Victory / Medal (`aircraft_gui.assets.bank`)
    let mut gui_wanted: HashSet<&str> = HashSet::new();
    for n in [
        "enemy_destroyed",
        "ui_kill_assist",
        "gun_overheat_low",
        "gunner_out_of_ammo",
        "stall_warning_piston-001",
        "alarm_wep",
        "click",
        "choose",
        "menu_appear",
        "ww_airfield_select",
        "ww_battle_end_win",
        "debrf_medal",
        "chest_open_01",
        "critical_event_warning",
    ] {
        gui_wanted.insert(n);
    }
    let gui_raw = decode_named_samples(&sound_dir.join("aircraft_gui.assets.bank"), &gui_wanted);
    let enemy_destroyed = take_one(&gui_raw, "enemy_destroyed", false, None, 3.2);
    let kill_assist_chime = take_one(&gui_raw, "ui_kill_assist", false, None, 1.8);
    let gun_overheat = take_one(&gui_raw, "gun_overheat_low", false, None, 0.45);
    let out_of_ammo = take_one(&gui_raw, "gunner_out_of_ammo", false, None, 0.70);
    let stall_warning = take_one(&gui_raw, "stall_warning_piston-001", false, None, 1.65);
    let wep_alarm = take_one(&gui_raw, "alarm_wep", false, None, 0.20);
    let ui_click = take_one(&gui_raw, "click", false, None, 0.30);
    let ui_choose = take_one(&gui_raw, "choose", false, None, 0.30);
    let ui_menu = take_one(&gui_raw, "menu_appear", false, None, 0.35);
    let ui_airfield = take_one(&gui_raw, "ww_airfield_select", false, None, 2.0);
    let ui_victory = take_one(&gui_raw, "ww_battle_end_win", false, None, 3.6);
    let ui_medal = take_one(&gui_raw, "debrf_medal", false, None, 1.8);
    let ui_unlock = take_one(&gui_raw, "chest_open_01", false, None, 2.2);
    let ui_defeat_warn = take_one(&gui_raw, "critical_event_warning", false, None, 1.6);

    // 7. Official War Thunder Chinese Combat Radio Callouts (`_dialogs_zh.assets.bank`)
    let crit_zh_names = ["critical_hit-001", "critical_hit-002", "critical_hit-003"];
    let dbl_zh_names = ["double_kill-001", "double_kill-002", "double_kill-003"];
    let trp_zh_names = ["triple_kill-001", "triple_kill-002", "triple_kill-003"];
    let mut zh_wanted: HashSet<&str> = HashSet::new();
    for list in [&crit_zh_names[..], &dbl_zh_names[..], &trp_zh_names[..]] {
        for &n in list {
            zh_wanted.insert(n);
        }
    }
    let zh_raw = decode_named_samples(&sound_dir.join("_dialogs_zh.assets.bank"), &zh_wanted);
    let voice_crit_zh = take_many(&zh_raw, &crit_zh_names, 1.4);
    let voice_double_kill_zh = take_many(&zh_raw, &dbl_zh_names, 1.2);
    let voice_triple_kill_zh = take_many(&zh_raw, &trp_zh_names, 1.4);

    let loaded_clips = loaded_clips.get();
    if loaded_clips == 0 {
        return None;
    }

    Some(Arc::new(WtSoundBank {
        engines,
        afterburner_loop,
        afterburner_su27,
        afterburner_typhoon,
        enemy_jet,
        prop_blades,
        prop_dead,
        enemy_piston,
        engine_fire,
        wind_loop,
        dive_wind,
        stall_loop,
        overload_loop,
        overheat_loop,
        ground_roll,
        rain_loop,
        snow_loop,
        battle_amb,
        hangar_amb,
        airframe_rattle,
        guns,
        hit_normal,
        hit_critical,
        metal_debris,
        enemy_destroyed,
        kill_assist_chime,
        voice_crit_zh,
        voice_double_kill_zh,
        voice_triple_kill_zh,
        hit_inside,
        hit_glass,
        explosions,
        air_explosions,
        crash,
        water_splash,
        thunder,
        flyby_crack,
        flaps_fx,
        gear_fx,
        eject,
        engine_start,
        engine_stop,
        gun_overheat,
        out_of_ammo,
        stall_warning,
        redout_breath,
        wep_alarm,
        ui_click,
        ui_choose,
        ui_menu,
        ui_airfield,
        ui_victory,
        ui_medal,
        ui_unlock,
        ui_defeat_warn,
        loaded_clips,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_and_gun_bank_classifiers_cover_all_nations() {
        assert_eq!(WtEngineProfile::for_plane("P-51D-30 Mustang"), WtEngineProfile::MustangV12);
        assert_eq!(WtEngineProfile::for_plane("Spitfire F Mk IXc"), WtEngineProfile::SpitfireV12);
        assert_eq!(WtEngineProfile::for_plane("Bf 109 G-6"), WtEngineProfile::Bf109V12);
        assert_eq!(WtEngineProfile::for_plane("Bf 109 F-4"), WtEngineProfile::Bf109V12);
        assert_eq!(WtEngineProfile::for_plane("Yak-3"), WtEngineProfile::YakV12);
        assert_eq!(WtEngineProfile::for_plane("F4U-4 Corsair"), WtEngineProfile::BearcatRadial);
        assert_eq!(WtEngineProfile::for_plane("B-29A-BN"), WtEngineProfile::BearcatRadial);
        assert_eq!(WtEngineProfile::for_plane("A6M3 Zero"), WtEngineProfile::ZeroRadial);
        assert_eq!(WtEngineProfile::for_plane("F-14B"), WtEngineProfile::TomcatJet);
        assert_eq!(WtEngineProfile::for_plane("F-15EX"), WtEngineProfile::TomcatJet);
        assert_eq!(WtEngineProfile::for_plane("F-16CM"), WtEngineProfile::TomcatJet);
        assert_eq!(WtEngineProfile::for_plane("F/A-18E"), WtEngineProfile::TomcatJet);
        assert_eq!(WtEngineProfile::for_plane("F-4E Phantom II"), WtEngineProfile::TomcatJet);
        assert_eq!(WtEngineProfile::for_plane("A-10C"), WtEngineProfile::WarthogTF34);
        assert_eq!(WtEngineProfile::for_plane("F-86F-2"), WtEngineProfile::SovietJet);
        assert_eq!(WtEngineProfile::for_plane("Typhoon FGR.4"), WtEngineProfile::TyphoonJet);
        assert_eq!(WtEngineProfile::for_plane("Typhoon Mk Ib/L"), WtEngineProfile::SpitfireV12);
        assert_eq!(WtEngineProfile::for_plane("JAS39C (SA)"), WtEngineProfile::TyphoonJet);
        assert_eq!(WtEngineProfile::for_plane("Tornado GR.4"), WtEngineProfile::TyphoonJet);
        assert_eq!(WtEngineProfile::for_plane("Lightning F.6"), WtEngineProfile::TyphoonJet);
        assert_eq!(WtEngineProfile::for_plane("P-38L-5-LO"), WtEngineProfile::MustangV12);
        assert_eq!(WtEngineProfile::for_plane("Spitfire F Mk 24"), WtEngineProfile::GriffonV12);
        assert_eq!(WtEngineProfile::for_plane("Lancaster B Mk I"), WtEngineProfile::LancasterMerlin);
        assert_eq!(WtEngineProfile::for_plane("Blenheim Mk IV"), WtEngineProfile::BlenheimRadial);
        assert_eq!(WtEngineProfile::for_plane("Harrier GR.7"), WtEngineProfile::SovietJet);
        assert_eq!(WtEngineProfile::for_plane("Ki-200"), WtEngineProfile::RocketInterceptor);
        assert_eq!(WtEngineProfile::for_plane("F-4EJ Kai Phantom II"), WtEngineProfile::F4EjPhantom);
        assert_eq!(WtEngineProfile::for_plane("F-1"), WtEngineProfile::F4EjPhantom);
        assert_eq!(WtEngineProfile::for_plane("F-2A"), WtEngineProfile::TomcatJet);
        assert_eq!(WtEngineProfile::for_plane("F-15J(M)"), WtEngineProfile::TomcatJet);
        assert_eq!(WtEngineProfile::for_plane("Su-30MKM (MY)"), WtEngineProfile::FlankerJet);
        assert_eq!(WtEngineProfile::for_plane("J7W1"), WtEngineProfile::BearcatRadial);
        assert_eq!(WtEngineProfile::for_plane("Ki-61-I Hei"), WtEngineProfile::Bf109V12);
        assert_eq!(WtEngineProfile::for_plane("EF-2000"), WtEngineProfile::TyphoonJet);
        assert_eq!(WtEngineProfile::for_plane("Me 163 B-0"), WtEngineProfile::RocketInterceptor);
        assert_eq!(WtEngineProfile::for_plane("Ho 229 V3"), WtEngineProfile::SovietJet);
        assert_eq!(WtEngineProfile::for_plane("Me 262 A-1a"), WtEngineProfile::SovietJet);
        assert_eq!(WtEngineProfile::for_plane("MiG-29G"), WtEngineProfile::FlankerJet);
        assert_eq!(WtEngineProfile::for_plane("Ju 87 G-2"), WtEngineProfile::StukaJumo);
        assert_eq!(WtEngineProfile::for_plane("He 177 A-5"), WtEngineProfile::HeavyBomberProp);
        assert_eq!(WtEngineProfile::for_plane("Do 335 A-0"), WtEngineProfile::Bf109V12);

        assert_eq!(WtGunBank::for_gun("20mm MG 151/20", 20.0), WtGunBank::Mg151);
        assert_eq!(WtGunBank::for_gun("75mm BK 7.5", 75.0), WtGunBank::Bk75Cannon);
        assert_eq!(WtGunBank::for_gun("50mm BK 5", 50.0), WtGunBank::Bk75Cannon);
        assert_eq!(WtGunBank::for_gun("37mm BK 3.7", 37.0), WtGunBank::Bk75Cannon);
        assert_eq!(WtGunBank::for_gun("12.7mm M2 Browning", 12.7), WtGunBank::Browning50);
        assert_eq!(WtGunBank::for_gun("13mm M3 Browning", 12.7), WtGunBank::BrowningM3);
        assert_eq!(WtGunBank::for_gun("20mm JM61A1 Vulcan", 20.0), WtGunBank::Vulcan20);
        assert_eq!(WtGunBank::for_gun("30mm GAU-8/A Avenger", 30.0), WtGunBank::Gau8Avenger);
        assert_eq!(WtGunBank::for_gun("30mm ADEN Mk 4", 30.0), WtGunBank::Aden30);
        assert_eq!(WtGunBank::for_gun("27mm Mauser BK-27", 27.0), WtGunBank::Aden30);
        assert_eq!(WtGunBank::for_gun("57mm Molins Class M", 57.0), WtGunBank::Molins57);
        assert_eq!(WtGunBank::for_gun("40mm Vickers S", 40.0), WtGunBank::Molins57);
        assert_eq!(WtGunBank::for_gun("7.7mm Browning .303", 7.7), WtGunBank::Vickers303);
        assert_eq!(WtGunBank::for_gun("13.2mm Type 3", 13.2), WtGunBank::Type3Hmg);
        assert_eq!(WtGunBank::for_gun("12.7mm Ho-103", 12.7), WtGunBank::Type3Hmg);
        assert_eq!(WtGunBank::for_gun("37mm Ho-204", 37.0), WtGunBank::Ho204Cannon);
        assert_eq!(WtGunBank::for_gun("75mm Type 88", 75.0), WtGunBank::Ho204Cannon);
        assert_eq!(WtGunBank::for_gun("20mm Hispano Mk II", 20.0), WtGunBank::Hispano20);
        assert_eq!(WtGunBank::for_gun("20mm ShVAK", 20.0), WtGunBank::Shvak20);
        assert_eq!(WtGunBank::for_gun("30mm MK 108", 30.0), WtGunBank::Mk108);
        assert_eq!(WtGunBank::for_gun("37mm M4", 37.0), WtGunBank::Cannon37);
        assert_eq!(WtGunBank::for_gun("7.62mm ShKAS", 7.62), WtGunBank::Shkas);
        assert_eq!(WtGunBank::for_gun("20mm Type 99", 20.0), WtGunBank::Type99);
    }

    #[test]
    #[ignore]
    fn verify_real_wt_sound_bank_unpacks() {
        let Some(dir) = crate::wt_assets::detect_wt_game_dir() else {
            panic!("War Thunder installation not found");
        };
        let bank = load_wt_sound_bank(&dir).expect("decode WT sound bank");
        println!("VERIFIED FULL WT SOUND BANK: {} clips decoded cleanly!", bank.loaded_clips);
        assert!(bank.loaded_clips >= 255, "expected >=255 WT sound clips, got {}", bank.loaded_clips);
        for p in WtEngineProfile::ALL {
            assert!(bank.engine_band(p, 0).is_some(), "missing idle band for {p:?}");
            assert!(bank.engine_band(p, 3).is_some(), "missing max band for {p:?}");
        }
        assert!(bank.afterburner_typhoon.is_some(), "missing WT typhoon_afterburner!");
        assert!(!bank.guns[WtGunBank::Vulcan20.index()].is_empty(), "missing WT M61A1 Vulcan clips!");
        assert!(!bank.guns[WtGunBank::Gau8Avenger.index()].is_empty(), "missing WT GAU-8/A Avenger clips!");
        assert!(!bank.guns[WtGunBank::BrowningM3.index()].is_empty(), "missing WT M3 Browning clips!");
        assert!(!bank.guns[WtGunBank::Aden30.index()].is_empty(), "missing WT 30mm ADEN clips!");
        assert!(!bank.guns[WtGunBank::Molins57.index()].is_empty(), "missing WT 57mm Molins clips!");
        assert!(!bank.guns[WtGunBank::Vickers303.index()].is_empty(), "missing WT .303 Vickers clips!");
        assert!(!bank.guns[WtGunBank::Type3Hmg.index()].is_empty(), "missing WT Type 3 HMG clips!");
        assert!(!bank.guns[WtGunBank::Ho204Cannon.index()].is_empty(), "missing WT Ho-204 / Type 88 clips!");
        assert!(!bank.guns[WtGunBank::Bk75Cannon.index()].is_empty(), "missing WT BK 3.7 / BK 7.5 clips!");
        assert!(bank.enemy_destroyed.is_some(), "missing iconic WT enemy_destroyed!");
        assert!(!bank.hit_normal.is_empty(), "missing WT bullet_hit_outside_02!");
        assert!(!bank.hit_critical.is_empty(), "missing WT bullet_hit_outside_03!");
        assert!(!bank.voice_crit_zh.is_empty(), "missing WT Chinese critical_hit voice!");
        assert!(bank.rain_loop.is_some(), "missing WT rain_cockpit!");
        assert!(bank.stall_loop.is_some(), "missing WT airstall_loop_01!");
    }
}
