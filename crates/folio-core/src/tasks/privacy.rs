//! No address of a file on the person's computer goes out with a task: a path inside the project
//! becomes relative to it, any other one keeps only its last name.

/// Folders at the root of a disk; a path in one of them is a file of a computer, not a route.
const TOPS: [&str; 24] = [
    "Applications",
    "Library",
    "System",
    "Users",
    "Volumes",
    "bin",
    "boot",
    "data",
    "dev",
    "etc",
    "home",
    "lib",
    "media",
    "mnt",
    "nix",
    "opt",
    "private",
    "proc",
    "root",
    "run",
    "srv",
    "tmp",
    "usr",
    "var",
];

/// Where a path may begin: not inside a word, an address or another path. `_` is emphasis.
fn begins(before: Option<char>) -> bool {
    before.is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '/' | '\\' | '-' | '.' | '~' | '%' | '…')))
}

/// `done` ends with an option of one letter, whose path stands right after it (`-I/usr/include`).
fn option(done: &str) -> bool {
    let rest = done.strip_suffix(|c: char| c.is_ascii_alphabetic());
    rest.and_then(|r| r.strip_suffix('-'))
        .is_some_and(|r| begins(r.chars().next_back()))
}

/// The length of a path that starts at `s`, or 0. `before` is the character it stands after.
fn length(s: &str, before: Option<char>) -> usize {
    let close = match before {
        Some(c @ ('`' | '"' | '\'')) => s.find([c, '\n']).filter(|i| s[*i..].starts_with(c)),
        Some('<') => s.find(['>', '\n']),
        _ => None,
    };
    let stop = |c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '`' | '"' | '\'' | '<' | '>' | ')' | ']' | '}' | ',' | ';' | '|' | '*'
            )
    };
    let end = close.unwrap_or_else(|| s.find(stop).unwrap_or(s.len()));
    s[..end].trim_end_matches(['.', ':', '!', '?']).len()
}

/// A path of a computer starts at `s`: a drive, a share, or a folder at the root of the disk
/// (one of [`TOPS`], or one a root of the person is in).
fn local(s: &str, roots: &[&str]) -> bool {
    let b = s.as_bytes();
    let drive = b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/');
    if drive {
        // `x://…` is an address.
        return !s[2..].starts_with("//");
    }
    if let Some(rest) = s.strip_prefix("\\\\") {
        return rest.starts_with(|c: char| c.is_alphanumeric() || c == '?');
    }
    let Some(rest) = s.strip_prefix('/') else { return false };
    let mut parts = rest.splitn(2, '/');
    let top = parts.next().unwrap_or_default();
    let theirs = |r: &&str| r.strip_prefix('/').and_then(|r| r.split('/').next()) == Some(top);
    (TOPS.contains(&top) || roots.iter().any(theirs))
        && parts
            .next()
            .is_some_and(|r| r.starts_with(|c: char| !c.is_whitespace() && c != '/'))
}

/// `text` with no absolute path of this computer. `roots` are folders whose files are known by
/// their relative path: the project of the document, the most exact first.
pub fn scrub(text: &str, roots: &[String]) -> String {
    let roots: Vec<&str> = roots
        .iter()
        .map(|r| r.trim_end_matches(['/', '\\']))
        .filter(|r| r.len() > 1)
        .collect();
    let mut out = String::with_capacity(text.len());
    let (mut at, mut before) = (0, None);
    while let Some(c) = text[at..].chars().next() {
        let s = &text[at..];
        let scheme = s.get(..7).filter(|p| p.eq_ignore_ascii_case("file://"));
        if begins(before) || scheme.is_some() || option(&text[..at]) {
            let skip = scheme.map_or(0, |p| p.len());
            // `file://host/…` names a computer too.
            let path = &s[skip..];
            let host = if skip > 0 { path.find('/').unwrap_or(0) } else { 0 };
            let path = &path[host..];
            let known = roots.iter().find_map(|r| {
                let rest = path.strip_prefix(r)?;
                rest.chars()
                    .next()
                    .is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.')))
                    .then_some(rest)
            });
            if let Some(rest) = known {
                let slash = rest.starts_with(['/', '\\']) as usize;
                let named = rest[slash..].starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'));
                if !named {
                    out.push('.');
                }
                at = text.len() - rest.len() + if named { slash } else { 0 };
                before = Some(if named { '/' } else { '.' });
                continue;
            }
            if skip > 0 || local(path, &roots) {
                let len = length(path, before);
                let name = path[..len].trim_end_matches(['/', '\\']);
                let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
                out.push_str("…/");
                out.push_str(name);
                at += skip + host + len;
                before = Some('…');
                continue;
            }
        }
        out.push(c);
        at += c.len_utf8();
        before = Some(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case("see /work/app/src/a.rs:12, then b", "see src/a.rs:12, then b")]
    #[case("in `/work/app`.", "in `.`.")]
    #[case("file:///work/app/plan.md", "plan.md")]
    #[case("/work/apple/x", "…/x")]
    #[case("open /home/someone/notes/x.md.", "open …/x.md.")]
    #[case("`/Users/someone/My Files/x.md` and more", "`…/x.md` and more")]
    #[case("(C:\\Users\\someone\\x.txt)", "(…/x.txt)")]
    #[case("\\\\server\\share\\x.txt", "…/x.txt")]
    #[case("<file:///tmp/a/b>", "<…/b>")]
    #[case("path=/var/folders/ab/T/x", "path=…/x")]
    #[case("_/home/someone/x.md_ and __/work/app/a__", "_…/x.md_ and __a__")]
    #[case("cc -I/home/someone/inc -L/work/app/lib", "cc -I…/inc -Llib")]
    fn a_path_of_this_computer_does_not_go_out(#[case] text: &str, #[case] want: &str) {
        assert_eq!(scrub(text, &["/work/app/".into()]), want);
    }

    #[rstest]
    #[case("https://x.example/home/someone/a")]
    #[case("the route /api/notes and GET /home")]
    #[case("src/homes/a.rs ~/a ./tmp/x and/or 1/2")]
    #[case("a: b, x://y")]
    #[case("src/a-b/tmp/x my-a/tmp/x")]
    #[case("Слово/слово «/»")]
    fn other_words_stay(#[case] text: &str) {
        assert_eq!(scrub(text, &["/work/app".into(), "/".into(), String::new()]), text);
    }
}
