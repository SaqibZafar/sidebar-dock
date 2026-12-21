//! The widgets the dock can show. Each lives in its own file and is listed here once, in `KINDS`.
//! `docs/WIDGETS.md` explains how to write one.
pub use crate::gfx::{alpha, mix, v, Al, Argb};
pub use crate::i18n::{n, t, tf};
pub use crate::ui::{Act, BODY, FIGURE, GAP, META, TITLE, VALUE};
pub use crate::App;

pub mod apps;
pub mod battery;
pub mod calendar;
pub mod cpu;
pub mod drives;
pub mod gpu;
pub mod markets;
pub mod media;
pub mod mem;
pub mod network;
pub mod notes;
pub mod power;
pub mod praytimes;
pub mod qibla;
pub mod timer;
pub mod todo;
pub mod weather;
pub mod world;

/// A widget comes in three sizes. Small is one column wide; medium and large are two columns wide, large being taller.
/// On a one-column bar every widget is small.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Size { S, M, L }
/// The box a widget draws in, in dock units (1 unit is 1 pixel at 100% scaling).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct R { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }

pub struct Spec {
    /// The name in the settings file, such as "weather". Never changes once released.
    pub id: &'static str,
    /// The English name; it is shown through `t`.
    pub name: &'static str,
    /// The card's height for a size and width.
    pub height: fn(&App, Size, f32) -> f32,
    /// Draws the card in the box.
    pub paint: fn(&mut App, R, Size),
    /// Called for a click on a zone made with `App::wz(kind, code, ..)`.
    pub click: fn(&mut App, u32),
    /// Called once a second while the widget is on the dock.
    pub tick: fn(&mut App),
    /// The result of `App::fetch(kind, tag, url)`: the tag, then the reply or what went wrong.
    pub data: fn(&mut App, u32, Result<Vec<u8>, String>),
    /// Draws this widget's own settings card(s) from `y` down and returns the height used, 0 for none.
    pub settings: fn(&mut App, f32) -> f32,
    /// True while the card has something moving, so the dock redraws several times a second.
    pub animated: fn(&App) -> bool,
}
pub fn no_click(_: &mut App, _: u32) {}
pub fn no_tick(_: &mut App) {}
pub fn no_data(_: &mut App, _: u32, _: Result<Vec<u8>, String>) {}
pub fn no_settings(_: &mut App, _: f32) -> f32 { 0.0 }
pub fn still(_: &App) -> bool { false }

pub const PRAYER: usize = 0;
pub const CPU: usize = 1;
pub const MEM: usize = 2;
pub const GPU: usize = 3;
pub const APPS: usize = 4;
pub const NET: usize = 5;
pub const DRIVES: usize = 6;
pub const WEATHER: usize = 7;
pub const CALENDAR: usize = 8;
pub const NOTES: usize = 9;
pub const TODO: usize = 10;
#[allow(dead_code)] // the Qibla widget has no clickable zones, so nothing asks for its number
pub const QIBLA: usize = 11;
pub const TIMER: usize = 12;
pub const WORLD: usize = 13;
pub const MARKETS: usize = 14;
pub const MEDIA: usize = 15;
pub const BATTERY: usize = 16;
pub const POWER: usize = 17;
/// Every widget, in the order of the constants above. The order is also the order in the settings list.
pub static KINDS: [&Spec; 18] = [
    &praytimes::SPEC, &cpu::SPEC, &mem::SPEC, &gpu::SPEC, &apps::SPEC, &network::SPEC, &drives::SPEC, &weather::SPEC, &calendar::SPEC,
    &notes::SPEC, &todo::SPEC, &qibla::SPEC, &timer::SPEC, &world::SPEC, &markets::SPEC, &media::SPEC, &battery::SPEC, &power::SPEC,
];
pub fn kind(id: &str) -> Option<usize> { KINDS.iter().position(|k| k.id == id) }

/// What each widget remembers while the dock runs. A widget only touches its own field.
#[derive(Default)]
pub struct States {
    pub apps: apps::State, pub battery: battery::State, pub calendar: calendar::State, pub cpu: cpu::State, pub drives: drives::State, pub gpu: gpu::State,
    pub markets: markets::State, pub media: media::State, pub mem: mem::State, pub network: network::State, pub notes: notes::State,
    pub power: power::State, pub praytimes: praytimes::State, pub qibla: qibla::State, pub timer: timer::State, pub todo: todo::State, pub weather: weather::State, pub world: world::State,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kinds_match_their_constants() {
        for (i, id) in [(PRAYER, "prayer"), (CPU, "cpu"), (MEM, "mem"), (GPU, "gpu"), (APPS, "apps"), (NET, "net"), (DRIVES, "drives"), (WEATHER, "weather"), (CALENDAR, "calendar"),
            (NOTES, "notes"), (TODO, "todo"), (QIBLA, "qibla"), (TIMER, "timer"), (WORLD, "world"), (MARKETS, "markets"), (MEDIA, "media"), (BATTERY, "battery"), (POWER, "power")] {
            assert_eq!(KINDS[i].id, id);
            assert_eq!(kind(id), Some(i));
        }
    }
}
