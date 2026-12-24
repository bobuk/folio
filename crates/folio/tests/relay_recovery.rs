//! One act of a device is one change of the document (SPEC §10), however often it is sent and
//! wherever folio ends: between any two writes of it, or before its answer is out.

mod common;
#[path = "relay_recovery/crash.rs"]
mod crash;
#[path = "relay_recovery/ordinary.rs"]
mod ordinary;
mod relay_common;
#[path = "relay_recovery/repeats.rs"]
mod repeats;

#[test]
fn retries_survive_each_persistence_boundary_without_duplicate_effects() {
    relay_common::cases(&[
        ("the same act again changes nothing", repeats::the_same_act_again),
        ("the same id with other contents is refused", repeats::other_contents),
        ("sent many times at once it is done once", repeats::many_at_once),
        ("a refusal is kept too", repeats::a_refusal_is_kept),
        ("what passes by itself is not kept", repeats::what_passes_is_not_kept),
        (
            "a kept answer is not the document now",
            repeats::a_kept_answer_is_not_the_document,
        ),
        ("ended at any step it is done once", crash::ended_at_any_step),
        ("ended twice it is still done once", crash::ended_twice),
        ("the helper killed in the middle of an act", crash::a_new_helper_goes_on),
        ("whoever writes next finishes it first", crash::whoever_writes_next),
        ("an edit by hand in between stays", crash::an_edit_by_hand_stays),
        (
            "an edit of the same words stays and is told",
            crash::an_edit_of_the_same_words,
        ),
        (
            "ordinary Markdown: ended at any step it is done once",
            ordinary::ended_at_any_step,
        ),
        (
            "ordinary Markdown: an edit by hand in between stays",
            ordinary::an_edit_by_hand_stays,
        ),
        (
            "ordinary Markdown: other annotations in between stay",
            ordinary::other_annotations_stay,
        ),
        ("a right that went stops no act half way", crash::a_right_that_went),
        ("an unknown manifest is put aside", crash::an_unknown_manifest),
    ]);
}
