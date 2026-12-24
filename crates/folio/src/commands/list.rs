//! `folio list`: the documents of this computer, the same rows the window's list draws.

use crate::host::catalog::{self, Group, Lister, Row};
use crate::host::{self, Home, Result};

/// One row in one line: state, change, waiting decisions, listener, title, path.
pub fn line(r: &Row) -> String {
    let state = match (r.missing, r.done) {
        (true, _) => "missing",
        (_, true) => "done",
        _ => "open",
    };
    let when = r.modified.map(catalog::local_time).unwrap_or_else(|| "-".into());
    let agent = if r.listening { "listening" } else { "-" };
    let title: String = r.title.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = format!(
        "{state:<7}  {when:<16}  waiting {}  {agent:<9}  {title}  {}",
        r.waiting,
        r.path.display()
    );
    if let Some(p) = &r.problem {
        out.push_str(&format!("  problem: {}", p.replace('\n', " ")));
    }
    out
}

pub fn list(group: Group, search: &str, json: bool) -> Result<i32> {
    let home = Home::from_env()?;
    let here = std::env::current_dir().ok();
    let rows = Lister::new(&home, here.as_deref()).rows(group, search, host::now())?;
    if json {
        println!("{}", serde_json::to_string_pretty(&rows).unwrap_or_default());
        return Ok(0);
    }
    for r in &rows {
        println!("{}", line(r));
    }
    if rows.is_empty() {
        let search = search.trim();
        if search.is_empty() {
            eprintln!("folio: no documents here; `folio new --title T` makes one");
        } else {
            eprintln!("folio: no document has \"{search}\" in its title");
        }
    }
    Ok(0)
}
