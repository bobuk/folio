//! The mode is kept across launches, apart from the documents.

use folio::notifications::preferences::Preferences;
use folio_ui::NotificationMode;
use rstest::rstest;

use crate::common::sandbox;

#[test]
fn a_mode_is_kept_for_the_next_launch() {
    let s = sandbox();
    let p = Preferences::of(&s.home());
    assert_eq!(p.mode(), NotificationMode::Needed);
    for m in NotificationMode::EVERY {
        p.keep(m).unwrap();
        assert_eq!(Preferences::of(&s.home()).mode(), m);
    }
}

#[rstest]
#[case::empty("")]
#[case::half(r#"{"folio_notifications": 1, "mo"#)]
#[case::an_unknown_mode(r#"{"folio_notifications": 1, "mode": "loud"}"#)]
#[case::another_version(r#"{"folio_notifications": 2, "mode": "all"}"#)]
#[case::no_text("\u{0}\u{1}")]
fn a_file_that_cannot_be_read_is_the_default_until_the_person_chooses(#[case] text: &str) {
    let s = sandbox();
    let home = s.home();
    std::fs::create_dir_all(home.state()).unwrap();
    std::fs::write(home.state().join("notifications.json"), text).unwrap();
    let p = Preferences::of(&home);
    assert_eq!(p.mode(), NotificationMode::Needed);
    p.keep(NotificationMode::All).unwrap();
    assert_eq!(p.mode(), NotificationMode::All);
}
