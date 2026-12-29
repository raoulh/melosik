//! Shared types: messages between threads, models shown by the UI, player identity, `Clock`.
//! One module per domain, so that each task edits only its own file.

pub mod about;
pub mod alarm;
pub mod amp_status;
pub mod clock;
pub mod clock_settings;
pub mod command;
pub mod hal;
pub mod identity;
pub mod idle;
pub mod item_menu;
pub mod lms;
pub mod network;
pub mod night;
pub mod opened;
pub mod player;
pub mod searches;
pub mod server;
pub mod ui;
pub mod waveform;
pub mod zone_list;

pub use about::*;
pub use alarm::*;
pub use amp_status::*;
pub use clock::*;
pub use clock_settings::*;
pub use command::*;
pub use hal::*;
pub use identity::*;
pub use idle::*;
pub use item_menu::*;
pub use lms::*;
pub use network::*;
pub use night::*;
pub use opened::*;
pub use player::*;
pub use searches::*;
pub use server::*;
pub use ui::*;
pub use waveform::*;
pub use zone_list::*;
