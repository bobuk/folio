//! A repository of GitHub: `gh issue create`, an issue for each task. An edge is `--blocked-by`
//! where this `gh` has it and the repository answers about it. An issue is known again by the
//! mark in its body.

use folio_core::tasks::{Made, Payload, Relations, Report, Unavailable, Visibility};
use serde_json::Value;

use super::programs::{Broken, Commands, Output, Program, args, has_flag};
use super::{Entry, Seen, SendError};

/// How many issues a look reads: the newest ones.
const MANY: usize = 300;

/// How far the clock of the person and GitHub's may be apart, in seconds.
const APART: i64 = 600;

/// `owner/name` or `host/owner/name`, of the characters GitHub allows; nothing `gh` could read
/// as an option.
pub fn named(repository: &str) -> bool {
    let parts: Vec<&str> = repository.split('/').collect();
    let good = |p: &&str| {
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
        !p.is_empty() && !p.starts_with('-') && *p != "." && *p != ".." && p.chars().all(plain)
    };
    (2..=3).contains(&parts.len()) && parts.iter().all(good)
}

/// What a person may paste: the address of the repository in a browser is its name too.
pub fn name_of(typed: &str) -> String {
    let t = typed.trim().trim_end_matches('/');
    let t = t.strip_prefix("https://").unwrap_or(t);
    let t = t.strip_prefix("github.com/").unwrap_or(t);
    t.strip_suffix(".git").unwrap_or(t).to_owned()
}

fn view(gh: &dyn Commands, repository: &str, fields: &str) -> Result<Output, Broken> {
    gh.run(Program::Gh, &args(["repo", "view", repository, "--json", fields]), "")
}

pub fn probe(gh: &dyn Commands, repository: &str) -> Report {
    let broken = |b: Broken| {
        Report::not(match b {
            Broken::Missing => Unavailable::Missing("gh".into()),
            Broken::Cut(why) => Unavailable::Failed(why),
        })
    };
    let help = match gh.run(Program::Gh, &args(["issue", "create", "--help"]), "") {
        Ok(out) if out.ok() => out.out,
        Ok(out) => return Report::not(Unavailable::Failed(out.why())),
        Err(b) => return broken(b),
    };
    if repository.is_empty() {
        return Report::not(Unavailable::Blank);
    }
    let refused = |why: String| Report::not(Unavailable::Repository(why));
    if !named(repository) {
        return refused(repository.to_owned());
    }
    let mut out = match view(gh, repository, "nameWithOwner,visibility,hasIssuesEnabled") {
        Ok(out) => out,
        Err(b) => return broken(b),
    };
    if !out.ok() && out.err.contains("Unknown JSON field") {
        // An older gh cannot say who reads it: then it counts as read by others.
        out = match view(gh, repository, "nameWithOwner") {
            Ok(out) => out,
            Err(b) => return broken(b),
        };
    }
    let about: Value = match serde_json::from_str(&out.out) {
        Ok(v) if out.ok() => v,
        _ => return refused(out.why()),
    };
    // A renamed repository answers under its old name: the person must see the real one.
    let real = about["nameWithOwner"].as_str().unwrap_or_default();
    let asked: Vec<&str> = repository.rsplitn(3, '/').collect();
    if !real.eq_ignore_ascii_case(&format!("{}/{}", asked[1], asked[0])) {
        return refused(format!("{repository} → {real}"));
    }
    if about["hasIssuesEnabled"] == false {
        return refused(format!("{real}: issues are off"));
    }
    let visibility = match about["visibility"].as_str().map(str::to_ascii_lowercase).as_deref() {
        Some("public") => Visibility::Public,
        Some("private") => Visibility::Private,
        Some("internal") => Visibility::Internal,
        _ => Visibility::Unknown,
    };
    let relations = match has_flag(&help, "--blocked-by") {
        false => Relations::TextOldCommand,
        true => {
            let ask = args([
                "issue",
                "list",
                "-R",
                repository,
                "--state",
                "all",
                "--limit",
                "1",
                "--json",
                "number,blockedBy",
            ]);
            match gh.run(Program::Gh, &ask, "") {
                Ok(out) if out.ok() => Relations::Native,
                _ => Relations::TextRepository,
            }
        }
    };
    Report {
        visibility: Some(visibility),
        ..Report::ready(relations)
    }
}

/// The issue at an address `gh` prints.
fn issue(url: &str) -> Option<Made> {
    let url = url.trim();
    let n = url.rsplit_once("/issues/")?.1;
    let good = url.starts_with("https://") && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    good.then(|| Made {
        id: n.to_owned(),
        name: format!("#{n}"),
        link: Some(url.to_owned()),
        warning: None,
    })
}

/// `after`: the numbers of the issues before it, when the repository takes them.
pub fn send(gh: &dyn Commands, repository: &str, p: &Payload, after: &[String]) -> Result<Made, SendError> {
    let mut args = args(["issue", "create", "-R", repository]);
    args.push(format!("--title={}", p.title));
    args.push("--body-file=-".into());
    args.extend(after.iter().map(|id| format!("--blocked-by={id}")));
    let out = gh.run(Program::Gh, &args, &p.body).map_err(SendError::from)?;
    match out.out.lines().rev().find_map(issue) {
        Some(m) if out.ok() => Ok(m),
        // gh makes the issue first; a relationship that failed after it leaves the issue there.
        Some(m) => Ok(Made {
            warning: Some(out.why()),
            ..m
        }),
        None if out.ok() => Err(SendError::Unclear("gh did not say which issue it made".into())),
        None => Err(SendError::Ended(out.why())),
    }
}

/// The newest issues with their bodies. Complete when no older one can be of a send at `since`.
/// It reads the list, not the search: the search finds a new issue only later.
pub fn seen(gh: &dyn Commands, repository: &str, since: i64) -> Result<Seen, String> {
    let many = MANY.to_string();
    let ask = args([
        "issue",
        "list",
        "-R",
        repository,
        "--state",
        "all",
        "--limit",
        &many,
        "--json",
        "number,url,body,createdAt",
    ]);
    let out = gh.run(Program::Gh, &ask, "").map_err(|b| match b {
        Broken::Missing => "gh is not there".to_owned(),
        Broken::Cut(why) => why,
    })?;
    let rows: Vec<Value> = match serde_json::from_str(&out.out) {
        Ok(rows) if out.ok() => rows,
        _ => return Err(out.why()),
    };
    let at = |r: &Value| r["createdAt"].as_str()?.parse::<jiff::Timestamp>().ok();
    let oldest = rows.iter().filter_map(at).map(|t| t.as_second()).min();
    let one = |r: &Value| {
        Some(Entry {
            text: r["body"].as_str()?.to_owned(),
            made: issue(r["url"].as_str()?)?,
        })
    };
    let entries: Vec<Entry> = rows.iter().filter_map(one).collect();
    let reaches = rows.len() < MANY || oldest.is_some_and(|o| o < since - APART);
    Ok(Seen {
        complete: reaches && entries.len() == rows.len(),
        entries,
    })
}
