//! `folio new` and `folio fmt`: whole-file writes, made under the file's lock. `folio export`: a
//! clean copy in a new file.

use std::collections::BTreeSet;
use std::path::Path;

use folio_core::markdown::{Include, Parsed, Severity, parse, render_new};
use folio_core::{Document, Meta};

use super::ops::{self, warn_unsaved};
use super::{Notes, listed};
use crate::host::{self, Home, HostError, Result, annotations, catalog, copy};

fn print_errors(file: &Path, p: &Parsed) {
    for d in p.diagnostics.iter().filter(|d| d.severity == Severity::Error) {
        eprintln!("{}:{}: error[{}]: {}", file.display(), d.line, d.rule, d.message);
    }
}

/// `file`: where the person wants it; with none it goes to the folder for documents, named by
/// its title. Prints the path. `body`: the words, or `-` for stdin.
pub fn new(file: Option<&Path>, title: Option<&str>, force: bool, body: Option<&str>) -> Result<i32> {
    if file == Some(Path::new("-")) {
        return Err(HostError::Usage(
            "`-` is not a file: with no FILE give `--stdin` for the body".into(),
        ));
    }
    // Before stdin is read and anything is written.
    let home = Home::from_env()?;
    let exists = |f: &Path| HostError::Refused(format!("{} exists; --force overwrites it", f.display()));
    if let Some(f) = file.filter(|f| !force && f.exists()) {
        return Err(exists(f));
    }
    let body = body.map(ops::text).transpose()?;
    let doc = Document {
        meta: Meta {
            title: title.map(str::to_string),
            ..Meta::default()
        },
        ..Document::default()
    };
    let mut text = render_new(&doc);
    if let Some(b) = body.filter(|b| !b.trim().is_empty()) {
        text.push('\n');
        text.push_str(b.trim_end_matches('\n'));
        text.push('\n');
    }
    let p = parse(&text);
    if p.has_errors() {
        print_errors(file.unwrap_or(Path::new("-")), &p);
        return Ok(7);
    }
    let made = match file {
        None => catalog::create(&home, &std::env::current_dir()?, title, &text)?,
        Some(f) => {
            let doc = home.doc(f)?;
            if force {
                warn_unsaved(host::replace(&doc, &text)?.as_ref());
            } else if !host::create(&doc, &text)? {
                return Err(exists(f));
            }
            doc
        }
    };
    println!("{}", file.unwrap_or(&made).display());
    listed(&Ok(made.clone()), Some(host::now()));
    Notes::default().say(&made);
    Ok(0)
}

/// The file with `folio: 1` in its front matter.
fn with_front_matter(p: &Parsed) -> String {
    let src = p.source();
    if p.folio {
        return src.to_string();
    }
    let eol = p.eol();
    match p.front_end() {
        Some(close) => format!("{}folio: 1{eol}{}", &src[..close], &src[close..]),
        None => {
            let at = p.body_start();
            format!("{}---{eol}folio: 1{eol}---{eol}{eol}{}", &src[..at], &src[at..])
        }
    }
}

/// Headings with no id get `{#bN}`; refused when a heading has threads after it in its
/// block (they would move to the new block).
fn with_heading_ids(p: &Parsed) -> Result<String> {
    let src = p.source();
    let mut taken: BTreeSet<String> = p.doc.blocks.iter().map(|b| b.id.clone()).collect();
    let threads = p.thread_lines();
    let mut out = String::new();
    let mut at = 0;
    let mut n = 1;
    for (line, block) in p.plain_headings() {
        if let Some(b) = block
            && let Some((t, _, _)) = threads.iter().find(|(_, tb, l)| tb == b && *l > line.start)
        {
            return Err(HostError::Refused(format!(
                "an id for the heading on line {} would move thread {t} out of block {b}",
                p.line_of(line.start)
            )));
        }
        while taken.contains(&format!("b{n}")) {
            n += 1;
        }
        let id = format!("b{n}");
        taken.insert(id.clone());
        let end = line.start + src[line.clone()].trim_end().len();
        out.push_str(&src[at..end]);
        out.push_str(&format!(" {{#{id}}}"));
        at = end;
    }
    out.push_str(&src[at..]);
    Ok(out)
}

pub fn fmt(file: &Path, dry_run: bool, ids: bool) -> Result<i32> {
    let src = std::fs::read_to_string(file).map_err(|_| HostError::Missing(file.to_path_buf()))?;
    let p = parse(&src);
    if p.has_errors() {
        print_errors(file, &p);
        return Ok(7);
    }
    let ordinary = !p.folio;
    let mut text = with_front_matter(&p);
    let p = parse(&text);
    text = p.print_with_ids(&p.doc);
    if ids {
        text = with_heading_ids(&parse(&text))?;
    }
    if text == src {
        if !dry_run {
            listed(&Home::from_env().and_then(|h| h.doc(file)), None);
        }
        return Ok(0);
    }
    let name = file.display().to_string();
    let diff = similar::TextDiff::from_lines(&src, &text);
    print!("{}", diff.unified_diff().header(&name, &name));
    if !dry_run {
        let doc = Home::from_env()?.doc(file)?;
        warn_unsaved(host::replace(&doc, &text)?.as_ref());
        listed(&Ok(doc.clone()), Some(host::now()));
        Notes::default().say(&doc);
        let kept = annotations::path(&doc);
        if ordinary && kept.exists() {
            eprintln!(
                "folio: a folio file keeps its discussion in itself; what was said about the ordinary one stays in {}",
                kept.display()
            );
        }
    }
    Ok(0)
}

/// Writes the clean copy and prints its path.
pub fn export(file: &Path, output: &Path, with: Include) -> Result<i32> {
    copy::export(file, output, with)?;
    println!("{}", output.display());
    Ok(0)
}
