//! The real system, asked for nothing a person would see: a test program is in no bundle, and the
//! bundle is made in a temporary folder and never opened.

#[cfg(target_os = "macos")]
mod macos {
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    use folio::notifications::macos::bundle::{Bundle, sign};
    use folio::notifications::macos::{Center, Mac, System};
    use folio::notifications::{Permission, Platform, Request};
    use folio_ui::NotificationTrouble;

    /// Not folio's own name: macOS keeps what it hears of an app.
    const ID: &str = "io.github.bobuk.folio.test";

    fn run(program: &str, args: &[&str], path: &Path) -> (bool, String) {
        let out = std::process::Command::new(program)
            .args(args)
            .arg(path)
            .output()
            .unwrap();
        let text = [out.stdout, out.stderr].map(|b| String::from_utf8_lossy(&b).into_owned());
        (out.status.success(), text.concat())
    }

    #[test]
    fn out_of_a_bundle_macos_has_no_notifications_and_folio_says_so() {
        let got = Arc::new(Mutex::new(None));
        let to = got.clone();
        System.permission(Box::new(move |p| *to.lock().unwrap() = Some(p)));
        assert_eq!(*got.lock().unwrap(), Some(Permission::Unavailable));
        let mac = Mac::new(System);
        mac.begin(Arc::new(|_| {}), Arc::new(|| {}));
        mac.deliver(&Request {
            id: "w1-0".into(),
            group: "plan".into(),
            title: "Notes".into(),
            body: "New answers: 1".into(),
        });
        assert_eq!(mac.trouble(), Some(NotificationTrouble::Unavailable));
    }

    #[test]
    fn a_dock_that_cannot_be_reached_is_an_answer_and_no_crash() {
        // A test has no app and is not on the main thread.
        assert!(System.badge(Some(2)).is_err());
        Mac::new(System).badge(2, false);
    }

    #[test]
    fn the_bundle_is_signed_by_its_name_and_runs() {
        let dir = tempfile::tempdir().unwrap();
        let bundle = Bundle::new(dir.path().join("app"), ID);
        let program = Path::new(env!("CARGO_BIN_EXE_folio"));
        assert!(bundle.ensure(program, &|app| sign(ID, app)).unwrap());
        let (good, said) = run("/usr/bin/codesign", &["--verify", "--strict"], &bundle.app());
        assert!(good, "{said}");
        let (_, said) = run("/usr/bin/codesign", &["-d", "-r-"], &bundle.app());
        assert!(said.contains(&format!("designated => identifier \"{ID}\"")), "{said}");
        let (good, said) = run("/usr/bin/plutil", &["-lint"], &bundle.app().join("Contents/Info.plist"));
        assert!(good, "{said}");
        let (good, said) = run(
            "/usr/bin/sips",
            &["-g", "pixelWidth"],
            &bundle.app().join("Contents/Resources/folio.icns"),
        );
        assert!(good && said.contains("512"), "{said}");
        let out = std::process::Command::new(bundle.program())
            .arg("--version")
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).starts_with("folio "));
    }

    /// This very test is the program in the bundle: it runs itself there. Whether there are
    /// notifications is read off the bundle; the system is not asked, and nobody sees anything.
    #[test]
    fn a_program_in_the_bundle_has_notifications() {
        const INSIDE: &str = "FOLIO_TEST_IN_BUNDLE";
        if std::env::var_os(INSIDE).is_some() {
            assert!(rune_notify::available());
            return;
        }
        assert!(!rune_notify::available());
        let dir = tempfile::tempdir().unwrap();
        let bundle = Bundle::new(dir.path().join("app"), ID);
        let me = std::env::current_exe().unwrap();
        bundle.ensure(&me, &|app| sign(ID, app)).unwrap();
        let name = "native::macos::a_program_in_the_bundle_has_notifications";
        let mut c = std::process::Command::new(bundle.program());
        let out = c.args(["--exact", name]).env(INSIDE, "1").output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && said.contains("1 passed"), "{said}");
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::BTreeMap;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::time::Duration;

    use folio::notifications::linux::{Launcher, Linux, System, emit};
    use folio::notifications::{Platform, Request};
    use rune_dbus::{Connection, MatchRule};

    /// A session bus of the test's own; `None` where the system has no `dbus-daemon`.
    fn bus() -> Option<(Child, String)> {
        let mut c = Command::new("dbus-daemon");
        c.args(["--session", "--nofork", "--print-address"]);
        let mut child = c.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let mut address = String::new();
        BufReader::new(child.stdout.take()?).read_line(&mut address).ok()?;
        Some((child, address.trim().to_owned()))
    }

    #[test]
    fn the_docks_hear_the_number_on_the_session_bus() {
        let Some((mut daemon, address)) = bus() else {
            eprintln!("there is no dbus-daemon: the signal is not checked");
            return;
        };
        let wait = Duration::from_secs(10);
        let dock = Connection::connect_address(&address, wait).unwrap();
        let rule = MatchRule::signal().interface(Launcher::INTERFACE).member("Update");
        let heard = dock.subscribe(rule, wait).unwrap();
        let folio = Connection::connect_address(&address, wait).unwrap();
        emit(&folio, &Launcher::of(3)).unwrap();
        let signal = dock.wait_signal(heard, Some(wait), None).unwrap();
        let body: (String, BTreeMap<String, rune_dbus::Value>) = signal.decode_body().unwrap();
        let (app, props) = body;
        assert_eq!(app, "application://io.github.bobuk.folio.desktop");
        assert_eq!(props["count"], rune_dbus::Value::from(3i64));
        assert_eq!(props["count-visible"], rune_dbus::Value::from(true));
        let _ = daemon.kill();
        let _ = daemon.wait();
    }

    /// Whatever this computer has: a desktop, or no bus at all.
    #[test]
    fn a_computer_without_a_desktop_stops_nothing() {
        rune_notify::set_headless(true);
        let linux = Linux::new(System::new());
        linux.begin(std::sync::Arc::new(|_| {}), std::sync::Arc::new(|| {}));
        linux.deliver(&Request {
            id: "w1-0".into(),
            group: "plan".into(),
            title: "Notes".into(),
            body: "New answers: 1".into(),
        });
        linux.front();
        let _ = linux.trouble();
    }
}

/// The parts of the bundle that need no macOS.
mod bundle {
    use std::io;

    use folio::notifications::macos::bundle::Bundle;

    #[test]
    fn a_bundle_is_made_once_for_each_program_and_a_failure_leaves_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("folio");
        std::fs::write(&program, "one").unwrap();
        let bundle = Bundle::new(dir.path().join("app"), "io.github.bobuk.folio.test");
        let fine = |_: &std::path::Path| Ok(());
        assert!(bundle.ensure(&program, &fine).unwrap());
        assert!(!bundle.ensure(&program, &|_| panic!("it is signed already")).unwrap());
        std::fs::write(&program, "the next one").unwrap();
        let broken = bundle.ensure(&program, &|_| Err(io::Error::other("no codesign")));
        assert!(broken.is_err());
        assert_eq!(std::fs::read_to_string(bundle.program()).unwrap(), "one");
        assert!(bundle.ensure(&program, &fine).unwrap());
        assert_eq!(std::fs::read_to_string(bundle.program()).unwrap(), "the next one");
        let left = std::fs::read_dir(dir.path().join("app")).unwrap();
        let mut left: Vec<_> = left.map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["folio.app", "lock"]);
    }

    #[test]
    fn the_program_in_the_bundle_follows_the_one_it_was_made_of() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("folio");
        std::fs::write(&program, "one").unwrap();
        let bundle = Bundle::new(dir.path().join("app"), "io.github.bobuk.folio.test");
        assert_eq!(bundle.origin(&program), Some(program.clone()));
        bundle.ensure(&program, &|_| Ok(())).unwrap();
        assert_eq!(bundle.origin(&bundle.program()), Some(program.clone()));
        std::fs::remove_file(&program).unwrap();
        assert_eq!(bundle.origin(&bundle.program()), None);
    }
}
