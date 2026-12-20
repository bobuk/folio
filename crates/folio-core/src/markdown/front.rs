//! The front matter: `folio: 1`, title, state, done_at, the TL;DR and keys folio does not
//! know. Read with a YAML parser; written key by key, so comments and unknown keys stay.

use std::collections::BTreeMap;
use std::ops::Range;

use serde_json::Value;

use super::lines::Line;
use crate::model::{DocState, Meta, Tldr};

/// Where the front matter is.
#[derive(Clone, Debug)]
pub struct Front {
    /// From the opening `---` through the closing line's break.
    pub range: Range<usize>,
    /// Where the closing `---` starts: new keys go before it.
    pub close: usize,
    /// Top-level keys with their lines (a key line and its indented lines).
    pub keys: Vec<(String, Range<usize>)>,
}

/// What the front matter says.
#[derive(Debug, Default)]
pub struct Read {
    pub meta: Meta,
    pub tldr: Tldr,
    /// The value of `folio:`.
    pub folio: Option<Value>,
    pub errors: Vec<String>,
}

fn fence(l: &Line, src: &str, close: bool) -> bool {
    let t = l.text(src).trim_end();
    t == "---" || (close && t == "...")
}

/// Finds the front matter at the first line; returns it and how many lines it takes.
pub fn find(src: &str, lines: &[Line]) -> Option<(Front, usize)> {
    let first = lines.first()?;
    if !fence(first, src, false) {
        return None;
    }
    let close = lines.iter().skip(1).position(|l| fence(l, src, true))? + 1;
    let mut keys: Vec<(String, Range<usize>)> = Vec::new();
    for l in &lines[1..close] {
        let t = l.text(src);
        let key = t
            .split_once(':')
            .map(|(k, _)| k)
            .filter(|k| !k.is_empty() && k.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-'));
        match key {
            Some(k) if !t.starts_with([' ', '\t', '#']) => keys.push((k.to_string(), l.start..l.next)),
            _ if t.starts_with([' ', '\t']) && !l.blank(src) => {
                if let Some((_, r)) = keys.last_mut()
                    && r.end == l.start
                {
                    r.end = l.next;
                }
            }
            _ => {}
        }
    }
    Some((
        Front {
            range: first.start..lines[close].next,
            close: lines[close].start,
            keys,
        },
        close + 1,
    ))
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Reads the YAML between the fences.
pub fn read(yaml: &str) -> Read {
    let mut out = Read::default();
    if yaml.trim().is_empty() {
        return out;
    }
    let map: BTreeMap<String, Value> = match serde_saphyr::from_str::<Option<BTreeMap<String, Value>>>(yaml) {
        Ok(Some(m)) => m,
        Ok(None) => return out,
        Err(e) => {
            out.errors.push(format!("the front matter is not YAML: {e}"));
            return out;
        }
    };
    for (k, v) in map {
        match k.as_str() {
            "folio" => out.folio = Some(v),
            "title" => out.meta.title = Some(text(&v)),
            "state" => match v.as_str() {
                Some("open") => out.meta.state = DocState::Open,
                Some("done") => out.meta.state = DocState::Done,
                _ => out.errors.push(format!("state is open or done, not {v}")),
            },
            "done_at" => match v.as_i64() {
                Some(t) => out.meta.done_at = Some(t),
                None => out.errors.push(format!("done_at is seconds since 1970, not {v}")),
            },
            "tldr" => match v {
                Value::Object(m) => {
                    let get = |k: &str| m.get(k).map(text);
                    out.tldr = Tldr {
                        decided: get("decided").unwrap_or_default(),
                        from_you: get("from_you"),
                        risk: get("risk"),
                    };
                }
                other => out
                    .errors
                    .push(format!("tldr is a map of decided, from_you, risk, not {other}")),
            },
            _ => {
                out.meta.extra.insert(k, v);
            }
        }
    }
    out
}

/// A YAML scalar for `s`: plain when that reads back the same, else a JSON string
/// (JSON strings are YAML).
pub fn scalar(s: &str) -> String {
    let plain = !s.is_empty()
        && s.trim() == s
        && s.chars().all(|c| c.is_alphanumeric() || " -_.,;!?()«»—–/'".contains(c))
        && !s.starts_with(['-', '?', '\'', '!'])
        && s.parse::<f64>().is_err()
        && !matches!(
            s.to_ascii_lowercase().as_str(),
            "true" | "false" | "yes" | "no" | "on" | "off" | "null" | "~" | "y" | "n"
        );
    if plain {
        s.to_string()
    } else {
        serde_json::to_string(s).unwrap_or_default()
    }
}

/// The lines of one key, each without its break.
pub fn key_lines(key: &str, meta: &Meta, tldr: &Tldr) -> Option<Vec<String>> {
    match key {
        "title" => meta.title.as_ref().map(|t| vec![format!("title: {}", scalar(t))]),
        "state" => Some(vec![format!(
            "state: {}",
            match meta.state {
                DocState::Open => "open",
                DocState::Done => "done",
            }
        )]),
        "done_at" => meta.done_at.map(|t| vec![format!("done_at: {t}")]),
        "tldr" => {
            if *tldr == Tldr::default() {
                return None;
            }
            let mut out = vec!["tldr:".to_string(), format!("  decided: {}", scalar(&tldr.decided))];
            if let Some(f) = &tldr.from_you {
                out.push(format!("  from_you: {}", scalar(f)));
            }
            if let Some(r) = &tldr.risk {
                out.push(format!("  risk: {}", scalar(r)));
            }
            Some(out)
        }
        _ => None,
    }
}

/// The keys folio writes, in the order a new file has them.
pub const KEYS: [&str; 4] = ["title", "state", "done_at", "tldr"];

/// A whole front matter for a new file.
pub fn render(meta: &Meta, tldr: &Tldr) -> Vec<String> {
    let mut out = vec!["---".to_string(), "folio: 1".to_string()];
    for k in KEYS {
        out.extend(key_lines(k, meta, tldr).unwrap_or_default());
    }
    for (k, v) in &meta.extra {
        out.push(format!("{k}: {v}"));
    }
    out.push("---".to_string());
    out
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::super::lines::split;
    use super::*;

    #[test]
    fn keys_keep_their_indented_lines_and_comments_stay_out() {
        let src = "---\n# a comment\nfolio: 1\ntldr:\n  decided: x\nstate: open\n---\nbody";
        let lines = split(src, 0);
        let (f, n) = find(src, &lines).unwrap();
        assert_eq!(n, 7);
        let names: Vec<&str> = f.keys.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, ["folio", "tldr", "state"]);
        assert_eq!(&src[f.keys[1].1.clone()], "tldr:\n  decided: x\n");
        let r = read(&src[lines[1].start..f.close]);
        assert_eq!(r.tldr.decided, "x");
        assert_eq!(r.folio, Some(Value::from(1)));
    }

    #[test]
    fn unknown_keys_are_kept_and_bad_ones_reported() {
        let r = read("folio: 1\nowner: [a, b]\nstate: maybe\n");
        assert_eq!(r.meta.extra["owner"], serde_json::json!(["a", "b"]));
        assert_eq!(r.errors.len(), 1);
    }

    #[rstest]
    #[case("Черновики отдельным инструментом")]
    #[case("yes")]
    #[case("12")]
    #[case("a: b")]
    #[case(" lead")]
    #[case("- dash")]
    #[case("say \"hi\" # not a comment")]
    fn scalars_read_back_the_same(#[case] s: &str) {
        let r = read(&format!("title: {}\n", scalar(s)));
        assert_eq!(r.meta.title.as_deref(), Some(s));
    }
}
