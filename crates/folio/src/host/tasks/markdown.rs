//! A Markdown file: a list item for each task, with its words under it. Everything else in the
//! file stays byte for byte. An entry is known again by the mark on its first line; new entries
//! go after the last one of the same document, else to the end under the document's title.

use std::path::{Path, PathBuf};

use folio_core::markdown::parse;
use folio_core::tasks::{Made, Payload, Relations, Report, Unavailable};

use super::{Entry, Seen, SendError};
use crate::host::{DocFile, now, store};

/// Why a file cannot take tasks: a key of the window's words.
fn fault(document: &Path, file: &Path) -> Option<&'static str> {
    let kind = file.extension().and_then(|e| e.to_str()).unwrap_or_default();
    if !["md", "markdown"].contains(&kind.to_ascii_lowercase().as_str()) {
        return Some("file_kind");
    }
    if file == real(document) {
        return Some("file_itself");
    }
    if !file.parent().is_some_and(Path::is_dir) || file.is_dir() {
        return Some("file_folder");
    }
    match std::fs::read_to_string(file) {
        Ok(text) if parse(&text).folio => Some("file_folio"),
        Ok(_) => None,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => Some("file_unreadable"),
    }
}

/// The file itself where `path` is a link to it: a write keeps the link.
fn real(path: &Path) -> PathBuf {
    let whole = std::fs::canonicalize(path).ok();
    let by_folder = || Some(std::fs::canonicalize(path.parent()?).ok()?.join(path.file_name()?));
    whole.or_else(by_folder).unwrap_or_else(|| path.to_path_buf())
}

/// The file `named` stands for: relative names start at the document's folder.
pub fn at(document: &Path, named: &str) -> PathBuf {
    let folder = document.parent().unwrap_or(Path::new("."));
    real(&folder.join(named))
}

/// How the record names the file: relative to the document's folder when it is under it.
pub fn name_of(document: &Path, typed: &str) -> String {
    let typed = typed.trim();
    if typed.is_empty() {
        return String::new();
    }
    let file = at(document, typed);
    let folder = document.parent().map(real).unwrap_or_default();
    file.strip_prefix(&folder).unwrap_or(&file).display().to_string()
}

pub fn probe(document: &Path, named: &str) -> Report {
    if named.is_empty() {
        return Report::not(Unavailable::Blank);
    }
    match fault(document, &at(document, named)) {
        Some(why) => Report::not(Unavailable::File(why.into())),
        None => Report::ready(Relations::Text),
    }
}

/// `text` with what Markdown would read as marks made plain.
fn plain(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if matches!(c, '\\' | '*' | '_' | '`' | '[' | ']' | '<' | '>' | '#' | '~') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The entry of a task: its title and mark on the first line, its words inside the item.
fn entry(p: &Payload) -> Vec<String> {
    let (words, mark) = p.body.rsplit_once("\n\n").unwrap_or(("", &p.body));
    let mut out = vec![format!("- [ ] **{}** {mark}", plain(&p.title)), String::new()];
    let inside = |l: &str| {
        if l.trim().is_empty() {
            String::new()
        } else {
            format!("  {l}")
        }
    };
    out.extend(words.lines().map(inside));
    out
}

/// `src` with the entry of `p` in it. `document` starts the marks of its tasks.
fn insert(src: &str, document: &str, title: Option<&str>, p: &Payload) -> String {
    let eol = if src.contains("\r\n") { "\r\n" } else { "\n" };
    let entry = entry(p).join(eol);
    let mark = format!("<!-- folio-task: {document}/");
    // The end of the last entry: what is indented under its first line, and blank lines in it.
    let (mut at, mut end, mut inside) = (0, None, false);
    for line in src.split_inclusive('\n') {
        let blank = line.trim().is_empty();
        let ours = line.starts_with("- [") && line.contains(&mark);
        inside = ours || (inside && (blank || line.starts_with("  ")));
        at += line.len();
        if inside && !blank {
            end = Some(at);
        }
    }
    let at = end.unwrap_or(src.len());
    let (head, tail) = src.split_at(at);
    let mut out = head.to_owned();
    if !head.trim_start_matches('\u{feff}').is_empty() {
        if !head.ends_with('\n') {
            out.push_str(eol);
        }
        if end.is_some() || !head.ends_with(&format!("{eol}{eol}")) {
            out.push_str(eol);
        }
    }
    if let (None, Some(t)) = (end, title) {
        out.push_str(&format!("## {}{eol}{eol}", plain(t)));
    }
    out.push_str(&entry);
    out.push_str(eol);
    out + tail
}

fn read(file: &Path) -> Result<String, String> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.to_string()),
    }
}

/// How the person finds the entry: the file as they named it.
fn made(named: &str, mark: &str) -> Made {
    let name = Path::new(named).file_name().unwrap_or_default();
    Made {
        id: mark.to_owned(),
        name: name.to_string_lossy().into_owned(),
        link: Some(named.to_owned()),
        warning: None,
    }
}

/// Writes one entry: the file is whole at every moment, and one that changed meanwhile is read
/// again, never written over.
pub fn send(document: &DocFile, named: &str, key: &str, title: Option<&str>, p: &Payload) -> Result<Made, SendError> {
    let file = at(document, named);
    if fault(document, &file).is_some() {
        return Err(SendError::Never("the file cannot take tasks".into()));
    }
    let never = |e: String| SendError::Never(e);
    let held = document.home().doc(&file).and_then(|f| store::lock(&f, now()));
    let _held = held.map_err(|e| never(e.to_string()))?;
    for _ in 0..5 {
        let src = read(&file).map_err(never)?;
        let out = insert(&src, key, title, p);
        // An editor knows no lock: look once more right before the write.
        if read(&file).map_err(never)? == src {
            store::write_atomic(&file, &out).map_err(|e| never(e.to_string()))?;
            return Ok(made(named, p.task.as_str()));
        }
    }
    Err(never("somebody else keeps writing the file".into()))
}

/// The entries of the file, one for each line with a mark.
pub fn seen(document: &Path, named: &str) -> Result<Seen, String> {
    let text = read(&at(document, named))?;
    let marked = text.lines().filter(|l| l.contains("<!-- folio-task: "));
    let one = |l: &str| Entry {
        text: l.to_owned(),
        made: made(named, l.rsplit('/').next().unwrap_or_default().trim_end_matches(" -->")),
    };
    Ok(Seen {
        entries: marked.map(one).collect(),
        complete: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(title: &str, id: &str) -> Payload {
        let doc = folio_core::tasks::TaskId::clone(&serde_json::from_value(id.into()).unwrap());
        Payload {
            task: doc,
            title: title.into(),
            body: format!("Words.\n\n```\ncode\n```\n\n<!-- folio-task: d0/{id} -->"),
            after: vec![],
        }
    }

    #[test]
    fn an_entry_goes_after_the_last_one_and_every_other_byte_stays() {
        let src = "\u{feff}# Mine\r\n\r\n- [ ] my own\r\n\r\nLast line";
        let one = insert(src, "d0", Some("Plan *x*"), &payload("A_b", "k1"));
        assert!(one.starts_with(src));
        assert_eq!(
            &one[src.len()..],
            "\r\n\r\n## Plan \\*x\\*\r\n\r\n- [ ] **A\\_b** <!-- folio-task: d0/k1 -->\r\n\r\n  Words.\r\n\r\n  ```\r\n  code\r\n  ```\r\n"
        );
        let more = format!("{one}\r\nBelow.\r\n");
        let two = insert(&more, "d0", Some("Plan"), &payload("C", "k2"));
        let at = two.find("\r\n\r\n- [ ] **C**").unwrap();
        assert_eq!(&two[..at + 2], one, "right after the first");
        assert!(two.ends_with("  ```\r\n\r\nBelow.\r\n"));
        assert_eq!(two.matches("## Plan").count(), 1);
        let other = insert(&two, "d1", None, &payload("D", "k3"));
        assert!(other.starts_with(&two), "another document has a list of its own");
    }

    #[test]
    fn a_new_file_starts_with_the_title() {
        let out = insert("", "d0", Some("Plan"), &payload("A", "k1"));
        assert!(out.starts_with("## Plan\n\n- [ ] **A** <!--"));
    }
}
