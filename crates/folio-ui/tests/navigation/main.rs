//! The ways through a long document (SPEC §7), by real keys and presses. A module is one rule of
//! the design, so `cargo test --test navigation <module>` runs all the tests of that rule.

#[path = "../common/mod.rs"]
mod common;

mod blocked_done_navigates_without_completing;
mod host_navigation_is_optional_and_respects_parts;
mod keyboard_navigation_preserves_focus_and_drafts_on_reload;
mod next_attention_visits_only_pending_targets;
mod outline_tracks_position_marks_and_window_width;
mod search_finds_document_text_and_closed_threads;
