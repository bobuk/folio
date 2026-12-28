//! Many rules in one test, each a case of its own.

use std::io::Write;
use std::panic::{catch_unwind, resume_unwind, set_hook, take_hook};
use std::sync::Once;

/// One rule with the function that breaks when folio does.
pub type Case = (&'static str, fn());

/// Runs every case at once, says which ran, and fails with the names of those that broke. What
/// broke is said at once too: the test itself says it only when every test is over, which one that
/// hangs never lets happen.
pub fn cases(all: &[Case]) {
    say_at_once();
    let broken: Vec<&str> = std::thread::scope(|s| {
        let run = |&(name, f): &Case| {
            (
                name,
                s.spawn(move || catch_unwind(f).unwrap_or_else(|e| failed(name, e))),
            )
        };
        let run = all.iter().map(run).collect::<Vec<_>>();
        run.into_iter()
            .filter_map(|(n, t)| t.join().is_err().then_some(n))
            .collect()
    });
    for (name, _) in all {
        let how = if broken.contains(name) { "FAILED" } else { "ok" };
        println!("case {name}: {how}");
    }
    println!("{} cases", all.len());
    assert!(!all.is_empty() && broken.is_empty(), "broken: {broken:?}");
}

fn failed(name: &str, why: Box<dyn std::any::Any + Send>) {
    now(&format!("case {name}: FAILED"));
    resume_unwind(why)
}

/// The handle itself: what `eprintln!` says waits for the end of the test.
fn now(words: &str) {
    let _ = writeln!(std::io::stderr(), "{words}");
}

/// The words of every panic, also of a thread that a case started: the case hears only that it broke.
fn say_at_once() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let usual = take_hook();
        set_hook(Box::new(move |about| {
            now(&about.to_string());
            usual(about);
        }));
    });
}
