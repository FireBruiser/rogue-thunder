//! Library shared between the game binary and the TUI launcher binary.
//!
//! Only engine-independent code lives here (keybinds, the aircraft list, the
//! server list, player settings and the wire protocol), so the launcher does not
//! have to depend on Bevy.

pub mod base64;
pub mod gbr_tree_data;
pub mod ger_tree_data;
pub mod jpn_tree_data;
pub mod keybinds;
pub mod map_doc;
pub mod plane_config;
pub mod plane_roster_ext;
pub mod planes;
pub mod protocol;
pub mod servers;
pub mod settings;
pub mod solid;
pub mod terrain;
pub mod usa_tree_data;
pub mod ussr_tree_data;
