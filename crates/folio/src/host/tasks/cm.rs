//! A project of CM: `cm request new --json`, a Request for each task. An edge is `--after ID`
//! where this `cm` has it. A Request is known again by the mark in its text.

use folio_core::tasks::{Made, Payload, Relations, Report, Unavailable};
use serde_json::Value;

use super::programs::{Broken, Commands, Program, args, has_flag};
use super::{Entry, Seen, SendError};

/// The first JSON value a list command prints, whatever the version: newer ones may want
/// `--json` for it.
fn list(cm: &dyn Commands, of: &[&str]) -> Result<Value, Unavailable> {
    let mut why = Unavailable::Missing("cm".into());
    for more in [&[][..], &["--json"][..]] {
        let args: Vec<String> = of.iter().chain(more).map(|a| a.to_string()).collect();
        let out = match cm.run(Program::Cm, &args, "") {
            Ok(out) => out,
            Err(Broken::Missing) => return Err(Unavailable::Missing("cm".into())),
            Err(Broken::Cut(why)) => return Err(Unavailable::Failed(why)),
        };
        match serde_json::from_str(&out.out) {
            Ok(v) if out.ok() => return Ok(v),
            _ => why = Unavailable::Failed(out.why()),
        }
    }
    Err(why)
}

/// The rows of a list: the value itself, or the one list in it.
fn rows(v: &Value) -> Option<&Vec<Value>> {
    v.as_array()
        .or_else(|| v.as_object()?.values().find_map(Value::as_array))
}

fn word(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// A Request as CM prints it.
fn made(v: &Value) -> Option<Made> {
    let v = v.get("request").filter(|r| r.is_object()).unwrap_or(v);
    let id = word(&v["id"])?;
    let web = |v: &Value| word(v).filter(|l| l.starts_with("https://") || l.starts_with("http://"));
    Some(Made {
        name: word(&v["code"]).unwrap_or_else(|| format!("#{id}")),
        link: web(&v["url"]).or_else(|| web(&v["link"])),
        warning: None,
        id,
    })
}

pub fn probe(cm: &dyn Commands, project: &str) -> Report {
    let help = match cm.run(Program::Cm, &args(["request", "new", "--help"]), "") {
        Ok(out) if out.ok() => out.out,
        Ok(out) => return Report::not(Unavailable::Failed(out.why())),
        Err(Broken::Missing) => return Report::not(Unavailable::Missing("cm".into())),
        Err(Broken::Cut(why)) => return Report::not(Unavailable::Failed(why)),
    };
    if !has_flag(&help, "--json") {
        return Report::not(Unavailable::Old("cm request new --json".into()));
    }
    let relations = match has_flag(&help, "--after") {
        true => Relations::Native,
        false => Relations::TextOldCommand,
    };
    let all = match list(cm, &["project", "list"]) {
        Ok(all) => all,
        Err(why) => return Report::not(why),
    };
    let slugs = rows(&all).into_iter().flatten().filter_map(|p| word(&p["slug"]));
    let choices: Vec<String> = slugs.collect();
    let unavailable = match project {
        "" => Some(Unavailable::Blank),
        p if choices.iter().any(|c| c == p) => None,
        p => Some(Unavailable::Project(p.to_owned())),
    };
    Report {
        unavailable,
        choices,
        ..Report::ready(relations)
    }
}

/// `after`: the ids of the Requests before it, when `cm` takes them.
pub fn send(cm: &dyn Commands, project: &str, p: &Payload, after: &[String]) -> Result<Made, SendError> {
    let mut args = args(["request", "new", "--json"]);
    args.push(format!("--title={}", p.title));
    args.push("--file=-".into());
    args.extend(after.iter().map(|id| format!("--after={id}")));
    args.extend(["--".into(), project.to_owned()]);
    let out = cm.run(Program::Cm, &args, &p.body).map_err(SendError::from)?;
    let made = serde_json::from_str(&out.out).ok().and_then(|v| made(&v));
    match made {
        Some(m) if out.ok() => Ok(m),
        Some(m) => Ok(Made {
            warning: Some(out.why()),
            ..m
        }),
        None if out.ok() => Err(SendError::Unclear("cm did not say which Request it made".into())),
        None => Err(SendError::Ended(out.why())),
    }
}

/// Every Request of the project with its text.
pub fn seen(cm: &dyn Commands, project: &str) -> Result<Seen, String> {
    let all = list(cm, &["request", "list", project]).map_err(|e| format!("{e:?}"))?;
    let rows = rows(&all).ok_or("cm did not print a list of Requests")?;
    let one = |r: &Value| {
        Some(Entry {
            text: r["text"].as_str()?.to_owned(),
            made: made(r)?,
        })
    };
    let entries: Vec<Entry> = rows.iter().filter_map(one).collect();
    Ok(Seen {
        complete: entries.len() == rows.len(),
        entries,
    })
}
