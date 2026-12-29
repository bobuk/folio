//! The files an older folio (0.1.0, and the builds before this version) kept next to a document,
//! `<file>.lock`, `.folio/<stem>.*` and `.folio/<file>.*`, and their move into folio's own folder
//! (SPEC §4).
//!
//! An older window or agent knows only the files next to the document, and holds their lock
//! only while it writes: a free lock does not say that it is gone. So the files move only when
//! no older folio runs on the document and none wrote for two minutes (an agent's loop of
//! `wait` has gaps with no process). Until then this version uses them too, under both locks.
//!
//! The move copies, reads the copies again, writes the record (the switch), and only then
//! removes what it copied. Broken off anywhere it starts again with nothing twice. Two sets
//! that went different ways are both kept: one stays in use, the other goes into a folder
//! `divergent-<time>`. What only one of them has is in use, whichever log is, and what the person
//! typed and did not send comes from both. The Markdown is never touched.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::annotations::ordinary;
use super::home::DocFile;
use super::status::{FRESH, Status};
use super::store::{Paths, Record, Service, Store, lock_file, own_folder, stamp, write_atomic};
use super::{Result, events, processes};

/// The files of one place by their names in folio's own folder.
type Files = BTreeMap<String, Vec<u8>>;

fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn files(paths: &Paths) -> Vec<(String, PathBuf)> {
    let service = Service::ALL.map(|s| (s.name().to_string(), paths.place(s)));
    let copies = paths
        .conflicts()
        .into_iter()
        .filter_map(|p| Some((paths.name_of(&p)?, p)));
    service.into_iter().filter(|(_, p)| p.exists()).chain(copies).collect()
}

fn read(paths: &Paths) -> io::Result<Files> {
    files(paths).into_iter().map(|(n, p)| Ok((n, fs::read(p)?))).collect()
}

/// One hash of all of them.
fn trace(files: &Files) -> String {
    let all: Vec<String> = files.iter().map(|(n, b)| format!("{n} {}", hash(b))).collect();
    hash(all.join("\n").as_bytes())
}

/// Other documents that an older folio gave the same names to (`plan.txt` beside `plan.md`):
/// it told them apart by the lock alone.
fn siblings(doc: &DocFile) -> Vec<PathBuf> {
    let Some(dir) = doc.parent() else { return Vec::new() };
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.path().to_str()?.strip_suffix(".lock").map(PathBuf::from))
        .filter(|p| **p != **doc && p.file_stem() == doc.file_stem() && p.exists())
        .collect()
}

/// Next to a document this file is only its own, also when another one has the same stem.
fn only_its(name: &str) -> bool {
    Service::ALL.iter().any(|s| s.name() == name && !s.by_stem())
}

/// An older folio left files of this document next to it.
pub(super) fn found(doc: &DocFile) -> bool {
    let old = Paths::adjacent(doc);
    let left = files(&old);
    old.lock().exists() || left.iter().any(|(n, _)| only_its(n)) || (!left.is_empty() && siblings(doc).is_empty())
}

fn modified(path: &Path) -> Option<i64> {
    let at = fs::metadata(path).ok()?.modified().ok()?;
    Some(at.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64)
}

/// The sign of use nearest to `now`: the times in the status and the log, and of the files.
fn sign(old: &Paths, found: &Files, lock: Option<i64>, now: i64) -> Option<i64> {
    let status: Status = found
        .get(Service::Status.name())
        .and_then(|b| serde_json::from_slice(b).ok())
        .unwrap_or_default();
    let log = events::read(&old.events());
    let files = files(old).into_iter().filter_map(|(_, p)| modified(&p));
    status
        .times()
        .into_iter()
        .chain(log.last().map(|e| e.at))
        .chain(files)
        .chain(lock)
        .min_by_key(|at| at.abs_diff(now))
}

/// Why somebody may still use the files next to the document: `used` is the last sign of it.
fn in_use(doc: &DocFile, used: Option<i64>, now: i64) -> Option<String> {
    if used.is_some_and(|at| at.abs_diff(now) < FRESH as u64) {
        return Some("an older folio used the document less than two minutes ago".into());
    }
    match processes::older_user(doc) {
        Ok(None) => None,
        Ok(Some(pid)) => Some(format!("an older folio has the document open (process {pid})")),
        Err(e) => Some(format!("it cannot be told whether an older folio still runs: {e}")),
    }
}

/// Where the document's files are for a writer that holds its own lock, with the lock of an
/// older folio when that has to be held too. Moves the files when it is safe; with `as_it_is`
/// not the ones that a writer before left where they are.
pub(super) fn settle(doc: &DocFile, now: i64, as_it_is: bool) -> Result<(Paths, Option<File>)> {
    let mut record = Record::read(doc);
    // An older folio reads no ordinary Markdown: the files with these names are of another one, and
    // opening it leaves its folder as it was.
    if record.store.is_none() && ordinary(doc) {
        record.store = Some(Store::Own);
        record.write(doc)?;
    }
    let old = Paths::adjacent(doc);
    let there = found(doc) && !ordinary(doc);
    if record.store == Some(Store::Own) {
        let held = if there && !as_it_is {
            came_back(doc, &mut record, &old, now)
        } else {
            None
        };
        return Ok((Paths::own(doc), held));
    }
    if !there && !matches!(processes::older_user(doc), Ok(Some(_))) {
        (record.store, record.why) = (Some(Store::Own), None);
        record.write(doc)?;
        return Ok((Paths::own(doc), None));
    }
    let locked = modified(&old.lock());
    let held = lock_file(&old.lock())?;
    let found = read(&old)?;
    let trace = trace(&found);
    let used = match &record.left {
        Some(left) if *left == trace => record.used,
        Some(_) => Some(now),
        None => sign(&old, &found, locked, now),
    };
    let stays = record.why.clone().filter(|_| as_it_is);
    let why = stays.or_else(|| in_use(doc, used, now)).or_else(|| {
        let moved = take(doc, &mut record, &old, &found, now);
        moved.err().map(|e| format!("they could not be copied: {e}"))
    });
    if why.is_none() {
        clean(doc, &record, &old);
        return Ok((Paths::own(doc), None));
    }
    record.store = Some(Store::Adjacent);
    (record.why, record.used, record.left) = (why, used, Some(trace));
    record.write(doc)?;
    Ok((old, Some(held)))
}

/// The lock on the files next to the document ends: what this version wrote there is no sign
/// of an older one.
pub(super) fn leave(doc: &DocFile) {
    let mut record = Record::read(doc);
    if record.store == Some(Store::Adjacent)
        && let Ok(files) = read(&Paths::adjacent(doc))
    {
        record.left = Some(trace(&files));
        // Not written: the next writer takes the change for an older folio's and waits longer.
        let _ = record.write(doc);
    }
}

/// The first move of the files. On an error the record still says that the old ones are in use.
fn take(doc: &DocFile, record: &mut Record, old: &Paths, found: &Files, now: i64) -> io::Result<()> {
    // Copies of a move that was broken off; the files next to the document are the ones in use.
    for (name, path) in files(&Paths::own(doc)) {
        if record.taken.get(&name) == Some(&hash(&fs::read(&path)?)) {
            fs::remove_file(path)?;
        }
    }
    record.store = Some(Store::Adjacent);
    record.taken = found.iter().map(|(n, b)| (n.clone(), hash(b))).collect();
    record.write(doc)?;
    combine(doc, record, old, found, true, now)
}

/// Files next to the document after the move: left by a clean-up that was broken off, or
/// written by an older folio since. The own ones stay in use. Returns the old lock while an
/// older folio may write the document.
fn came_back(doc: &DocFile, record: &mut Record, old: &Paths, now: i64) -> Option<File> {
    let locked = modified(&old.lock());
    // The lock first: who holds it now may be writing what is looked at below.
    let held = match lock_file(&old.lock()) {
        Ok(held) => held,
        // In a folder folio may not write, an older folio cannot write the document either.
        Err(e) => {
            record.why = Some(format!("their lock cannot be taken: {e}"));
            let _ = record.write(doc);
            return None;
        }
    };
    let found = read(old);
    let known = |f: &Files| f.iter().all(|(n, b)| record.taken.get(n) == Some(&hash(b)));
    let new = found.as_ref().is_ok_and(|f| !known(f));
    let used = found
        .as_ref()
        .ok()
        .filter(|_| new)
        .and_then(|f| sign(old, f, locked, now));
    let why = in_use(doc, used, now).or_else(|| {
        let moved = found.and_then(|f| match new {
            true => combine(doc, record, old, &f, false, now),
            false => Ok(()),
        });
        moved.err().map(|e| format!("they could not be copied: {e}"))
    });
    if why.is_none() {
        clean(doc, record, old);
    }
    record.why = why;
    let _ = record.write(doc);
    record.why.is_some().then_some(held)
}

/// The agent's or the person's words are in this status, not only what a reader does.
fn says_something(status: &[u8]) -> bool {
    serde_json::from_slice::<Status>(status).map_or(true, |s| s.has_words())
}

/// Adds to `used` what the person typed at the places it has nothing for, and says whether
/// `other` has something else that is left out: another input at the same place, or it cannot
/// be read.
fn join(used: &[u8], other: &[u8]) -> (Vec<u8>, bool) {
    let items = |b: &[u8]| {
        let mut all: Value = serde_json::from_slice(b).ok()?;
        let items = all.get_mut("items")?.as_array_mut().map(std::mem::take)?;
        Some((all, items))
    };
    let apart = (used.to_vec(), true);
    let (Some((mut all, had)), Some((beside, more))) = (items(used), items(other)) else {
        return apart;
    };
    // The same beside the items: one version of the file.
    if all != beside {
        return apart;
    }
    // Two questions may hold to one place: the words selected for them tell them apart.
    let place = |i: &Value| {
        let (at, words) = (i.get("place").cloned(), i.get("selected").cloned());
        let asks = at
            .as_ref()
            .is_some_and(|p| ["ask", "ask_part"].iter().any(|k| p.get(k).is_some()));
        (at, words.filter(|_| asks))
    };
    let at = |i: &Value| had.iter().find(|h| place(h) == place(i));
    let left_out = more.iter().any(|i| at(i).is_some_and(|h| h != i));
    let new: Vec<Value> = more.iter().filter(|i| at(i).is_none()).cloned().collect();
    if new.is_empty() {
        return (used.to_vec(), left_out);
    }
    all["items"] = Value::Array(had.iter().cloned().chain(new).collect());
    match serde_json::to_vec_pretty(&all) {
        Ok(joined) => (joined, left_out),
        Err(_) => apart,
    }
}

/// A service file from two sets: the one of the set in use, and of the other one. `None` for
/// either: that set has none. `known` tells a version both sets had. Returns what is in use
/// from now on, and whether the other has something that is not in it.
fn one(
    file: Service,
    used: Option<&Vec<u8>>,
    other: Option<&Vec<u8>>,
    known: impl Fn(&[u8]) -> bool,
) -> (Option<Vec<u8>>, bool) {
    let stays = used.cloned();
    let Some(theirs) = other.filter(|o| used != Some(*o)) else {
        return (stays, false);
    };
    match file {
        // The document is what counts; it is the same for both.
        Service::Base => (stays.or_else(|| other.cloned()), false),
        Service::Status => match used {
            None => (Some(theirs.clone()), false),
            Some(_) => (stays, !known(theirs) && says_something(theirs)),
        },
        Service::Events => {
            let goes_on = used.is_some_and(|u| u.starts_with(theirs));
            (stays, !goes_on && !theirs.is_empty())
        }
        // The versions of the blocks: the one that goes on from the other has all of them.
        Service::History => match used {
            None => (Some(theirs.clone()), false),
            Some(u) if theirs.starts_with(u) => (Some(theirs.clone()), false),
            Some(u) => (stays, !u.starts_with(theirs) && !known(theirs)),
        },
        // What the person has not read, and what they did with the tasks. Two versions of it do not
        // mix: a task the other one sent is found where it went, by its mark.
        Service::Changes | Service::Tasks => match used {
            None => (Some(theirs.clone()), false),
            Some(_) if known(theirs) => (stays, false),
            Some(u) if known(u) => (Some(theirs.clone()), false),
            Some(_) => (stays, true),
        },
        // The person's words: they do not follow the log.
        Service::Unfinished => match used {
            None => (Some(theirs.clone()), false),
            Some(_) if known(theirs) => (stays, false),
            Some(u) if known(u) => (Some(theirs.clone()), false),
            Some(u) => {
                let (all, left_out) = join(u, theirs);
                (Some(all), left_out)
            }
        },
    }
}

/// Brings `found`, the files next to the document, together with the own ones, checks every
/// copy, and makes the own ones the ones in use. The log that goes on from the other is the
/// one in use; of two that went apart `first` prefers the longer, else the own one. A set with
/// something that is not in use is kept aside.
fn combine(doc: &DocFile, record: &mut Record, old: &Paths, found: &Files, first: bool, now: i64) -> io::Result<()> {
    own_folder(doc.state())?;
    let own = Paths::own(doc);
    let mine = read(&own)?;
    let log = |f: &Files| f.get(Service::Events.name()).cloned().unwrap_or_default();
    let (ours, theirs) = (log(&mine), log(found));
    let lines = |b: &[u8]| b.iter().filter(|b| **b == b'\n').count();
    let take_old = if ours == theirs {
        first
    } else if theirs.starts_with(&ours) {
        true
    } else if ours.starts_with(&theirs) {
        false
    } else {
        first && lines(&theirs) >= lines(&ours)
    };
    let (used, other) = if take_old { (found, &mine) } else { (&mine, found) };
    // Before the first move the record knows only what is moved now.
    let known = |file: Service, b: &[u8]| !first && record.taken.get(file.name()) == Some(&hash(b));
    let all = Service::ALL.map(|s| {
        let (bytes, apart) = one(s, used.get(s.name()), other.get(s.name()), |b| known(s, b));
        (s, bytes, apart)
    });
    let apart: Vec<&str> = all
        .iter()
        .filter(|(.., apart)| *apart)
        .map(|(s, ..)| s.name())
        .collect();
    if !apart.is_empty() {
        keep_aside(doc, record, other, &apart, now)?;
    }
    for (name, bytes) in found.iter().filter(|(n, _)| n.starts_with("conflict-")) {
        if !mine.contains_key(name) {
            copy(&own.inside(name), bytes)?;
        } else if !mine.values().any(|b| b == bytes) {
            let stem = name.trim_end_matches(".md");
            copy(&own.free(|n| format!("{stem}{n}.md")), bytes)?;
        }
    }
    for (file, bytes, _) in &all {
        match bytes {
            Some(b) if mine.get(file.name()) == Some(b) => {}
            Some(b) => copy(&own.place(*file), b)?,
            None if mine.contains_key(file.name()) => fs::remove_file(own.place(*file))?,
            None => {}
        }
    }
    if read(old)? != *found {
        return Err(io::Error::other("somebody writes them without their lock"));
    }
    #[cfg(unix)]
    File::open(doc.state())?.sync_all()?;
    record.taken = found.iter().map(|(n, b)| (n.clone(), hash(b))).collect();
    (record.store, record.why) = (Some(Store::Own), None);
    (record.left, record.used) = (None, None);
    record.write(doc)
}

/// Keeps the set that is not in use in a folder of its own, for its files `apart`. The record
/// names it before anything else is written: a move that was broken off after that still says
/// where they are, and does not keep them twice.
fn keep_aside(doc: &DocFile, record: &mut Record, set: &Files, apart: &[&str], now: i64) -> io::Result<()> {
    let has = |dir: &Path, name: &str| fs::read(dir.join(name)).is_ok_and(|b| set.get(name) == Some(&b));
    if record.kept(doc).iter().any(|d| apart.iter().all(|n| has(d, n))) {
        return Ok(());
    }
    let dir = Paths::own(doc).free(|n| format!("divergent-{}{n}", stamp(now)));
    own_folder(&dir)?;
    for (name, bytes) in set.iter().filter(|(n, _)| !n.starts_with("conflict-")) {
        copy(&dir.join(name), bytes)?;
    }
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned());
    record.divergent.extend(name);
    record.write(doc)
}

/// Writes a copy and reads it again.
fn copy(to: &Path, bytes: &[u8]) -> io::Result<()> {
    write_atomic(to, bytes)?;
    if fs::read(to)? == bytes {
        Ok(())
    } else {
        Err(io::Error::other(format!("the copy {} differs", to.display())))
    }
}

/// Removes the files next to the document that folio's own folder has, and their folder when
/// nothing else is in it. What cannot go now goes at a later write. A document that shares
/// them and still uses them keeps them.
fn clean(doc: &DocFile, record: &Record, old: &Paths) {
    let shared = !siblings(doc).is_empty();
    for (name, path) in files(old).into_iter().filter(|(n, _)| !shared || only_its(n)) {
        if fs::read(&path).is_ok_and(|b| record.taken.get(&name) == Some(&hash(&b))) {
            let _ = fs::remove_file(path);
        }
    }
    // The document's lock goes last: a clean-up that was broken off is told by it.
    let _ = fs::remove_file(old.sending());
    let _ = fs::remove_file(old.lock());
    if !shared {
        // Only an empty folder goes.
        let _ = fs::remove_dir(&old.dir);
    }
}
