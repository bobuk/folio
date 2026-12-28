//! Everything a person reads in the window can be selected, copied and commented (SPEC §7).

mod common;
#[path = "common/media.rs"]
mod held;

#[path = "readable/copies.rs"]
mod copies;
#[path = "readable/live.rs"]
mod live;
#[path = "readable/menus.rs"]
mod menus;
#[path = "readable/replies.rs"]
mod replies;
#[path = "readable/scenes.rs"]
mod scenes;
#[path = "readable/words.rs"]
mod words;
