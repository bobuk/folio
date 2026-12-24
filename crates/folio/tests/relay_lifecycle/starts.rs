//! When the helper starts, and when it does not.

use std::sync::Barrier;

use folio::host;
use folio::host::share::helper::{Helper, Link};
use folio::host::share::overview::Running;
use serde_json::Value;

use super::computer::{computer, lives};
use crate::common::{command, names};

pub fn a_new_home_starts_nothing() {
    let c = computer();
    let (url, service) = c.service();
    c.file("a.md", "apple");
    c.ok(&["address", &url]);
    // Everything a person does with a document that is not shared.
    for args in [
        &["ask", "a.md", "goal", "why?"][..],
        &["show", "a.md"],
        &["wait", "a.md", "--timeout", "0"],
        &["list"],
        &["share", "status"],
        &["share", "devices"],
    ] {
        assert_eq!(c.run(args).code, 0, "{args:?}");
    }
    c.share.ensure().unwrap();
    assert_eq!(c.share.helper().unwrap(), Helper::Stopped);
    assert_eq!(service.daemon_ids(), Vec::<String>::new(), "no connection");
    let own = names(c.at.home().state());
    assert!(!own.iter().any(|n| n.contains("helper")), "{own:?}");
    assert_eq!(c.run(&["share", "invite", "a.md"]).code, 4, "it is not shared");
}

/// The commands of some terminals and the controls of some windows, at one moment.
pub fn many_at_once() {
    let c = computer();
    let (url, service) = c.service();
    c.ok(&["address", &url]);
    let files: Vec<_> = (0..8)
        .map(|n| (format!("{n}.md"), c.file(&format!("{n}.md"), "apple")))
        .collect();
    let start = Barrier::new(files.len());
    std::thread::scope(|s| {
        for (n, (name, doc)) in files.iter().enumerate() {
            let (c, start) = (&c, &start);
            s.spawn(move || {
                start.wait();
                match n % 2 {
                    0 => drop(c.ok(&["on", name])),
                    _ => drop(c.share.enable(doc, host::now()).unwrap()),
                }
                c.share.ensure().unwrap();
            });
        }
    });
    let first = c.linked(Link::Connected);
    assert_eq!(c.overview().documents.len(), 8, "no request was lost");
    assert_eq!(service.daemon_ids().len(), 1);
    assert_eq!(helpers(&c), [first.pid]);
}

/// The helpers of this home, as the system lists them.
#[cfg(target_os = "linux")]
fn helpers(c: &super::computer::Computer) -> Vec<u32> {
    let home = format!("HOME={}\0", c.at.home_dir().display());
    let all = std::fs::read_dir("/proc").unwrap().flatten();
    let pids = all.filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok());
    let ours = |pid: &u32| {
        let read = |what: &str| std::fs::read(format!("/proc/{pid}/{what}")).unwrap_or_default();
        let env = String::from_utf8_lossy(&read("environ")).into_owned();
        env.contains(&home) && String::from_utf8_lossy(&read("cmdline")).contains("share\0helper")
    };
    pids.filter(ours).collect()
}

#[cfg(not(target_os = "linux"))]
fn helpers(c: &super::computer::Computer) -> Vec<u32> {
    c.record().map(|r| r.pid).into_iter().collect()
}

pub fn several_documents() {
    let c = computer();
    let (url, _service, _) = c.sharing();
    let first = c.record().unwrap().pid;
    c.file("b.md", "berry");
    c.ok(&["on", "b.md"]);
    c.ok(&["on", "b.md"]);
    let (one, two) = (c.phone("a.md"), c.phone("b.md"));
    for (phone, word) in [(&one, "apple"), (&two, "berry")] {
        let s = c.connect(&url, phone).unwrap();
        let (status, list) = c.get(&s, "/documents");
        assert_eq!((status, list["documents"].as_array().unwrap().len()), (200, 1));
        assert!(list.to_string().contains(word));
    }
    assert_eq!(c.record().unwrap().pid, first, "the same helper");
    c.ok(&["off", "a.md"]);
    let s = c.connect(&url, &two).unwrap();
    assert_eq!(c.get(&s, "/documents").0, 200, "the other document stays");
    assert_eq!(c.record().unwrap().pid, first);
}

/// The command ended long ago, and with it its group of processes.
pub fn its_starter_is_gone() {
    use std::os::unix::process::CommandExt;
    let c = computer();
    let (url, _service) = c.service();
    c.file("a.md", "apple");
    c.ok(&["address", &url]);
    let mut starter = command(&c.at.path());
    let status = starter
        .args(["share", "on", "a.md"])
        .process_group(0)
        .spawn()
        .unwrap()
        .wait()
        .unwrap();
    assert!(status.success());
    let r = c.linked(Link::Connected);
    assert!(lives(r.pid));
    #[cfg(target_os = "linux")]
    {
        let stat = std::fs::read_to_string(format!("/proc/{}/stat", r.pid)).unwrap();
        let session = stat.rsplit(')').next().unwrap().split_whitespace().nth(3).unwrap();
        assert_eq!(session, r.pid.to_string(), "a session of its own: no terminal ends it");
        let env = std::fs::read_to_string(format!("/proc/{}/environ", r.pid)).unwrap();
        let names: Vec<_> = env.split('\0').filter_map(|v| v.split_once('=')).map(|v| v.0).collect();
        assert_eq!(
            names,
            ["HOME", "XDG_STATE_HOME"],
            "nothing else of the caller goes along"
        );
    }
}

pub fn nobody_starts_it_by_hand() {
    let c = computer();
    let r = c.run(&["share", "helper"]);
    assert_eq!(r.code, 4, "{}", r.err);
    assert_eq!(c.share.helper().unwrap(), Helper::Stopped);
    let (_url, _service, _) = c.sharing();
    let first = c.record().unwrap().pid;
    assert_eq!(c.run(&["share", "helper"]).code, 4);
    assert_eq!(c.record().unwrap().pid, first);
}

/// What the commands print is what the window reads.
pub fn the_commands_show_what_is() {
    let c = computer();
    let (url, _service, doc) = c.sharing();
    assert_eq!(c.ok(&["address"]).trim(), url);
    let phone = c.phone("a.md");
    let open: Value = serde_json::from_str(&c.ok(&["invite", "a.md", "--json"])).unwrap();
    let json = |args: &[&str]| -> Value { serde_json::from_str(&c.ok(args)).unwrap() };
    let status = json(&["status", "--json"]);
    let o = c.overview();
    assert_eq!(status["documents"], serde_json::to_value(&o.documents).unwrap());
    assert_eq!(
        (status["helper"].clone(), o.helper),
        ("connected".into(), Running::Connected)
    );
    assert_eq!(o.documents[0].path, *doc);
    assert_eq!(o.documents[0].devices, [phone.id()]);
    assert_eq!(o.documents[0].invitations[0].id, open["id"].as_str().unwrap());
    let words = c.ok(&["status"]);
    for part in [
        url.as_str(),
        "helper connected",
        "a.md",
        "devices 1",
        open["id"].as_str().unwrap(),
    ] {
        assert!(words.contains(part), "{part} in {words}");
    }
    assert!(!words.contains(open["code"].as_str().unwrap()), "a code is shown once");
    assert!(c.ok(&["devices"]).contains(&phone.id()));
    assert_eq!(json(&["devices", "--json"])[0]["name"], "My phone");
    c.ok(&["cancel", open["id"].as_str().unwrap()]);
    assert_eq!(c.run(&["share", "cancel", open["id"].as_str().unwrap()]).code, 3);
    assert!(c.overview().documents[0].invitations.is_empty());
    let out = c.ok(&["invite", "a.md"]);
    assert!(
        out.contains("folio1:") && out.contains('█') && out.contains("folio share cancel"),
        "{out}"
    );
    assert_eq!(c.run(&["share", "revoke", "nobody"]).code, 3);
    assert_eq!(c.run(&["share", "off"]).code, 2);
    assert_eq!(c.run(&["share", "address", "https://relay.example"]).code, 2);
}
