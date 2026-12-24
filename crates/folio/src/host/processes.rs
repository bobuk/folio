//! The folio processes of this computer. A folio of this version keeps `running/<pid>` in
//! folio's own folder locked while it lives; an older one (0.1.0 and before) does not, and
//! keeps its files next to the document ([`super::migration`]). An open window holds no lock
//! between two writes, so only the list of processes tells whether an older one still runs.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use super::home::{DocFile, normalize};

/// How the processes named `folio…` are found; an error when that cannot be told.
pub type Scan = fn() -> Result<Vec<Process>, String>;

/// A running program named `folio…`.
#[derive(Clone, Debug)]
pub struct Process {
    pub pid: u32,
    pub args: Args,
    pub cwd: Option<PathBuf>,
}

/// The arguments: apart, or in one line where the system does not keep them apart.
#[derive(Clone, Debug)]
pub enum Args {
    List(Vec<OsString>),
    Line(String),
}

impl Process {
    /// Whether it was started on `file`. In doubt it was: a relative path with no folder to
    /// start from is that file when it has its name.
    pub fn uses(&self, file: &Path) -> bool {
        let name = file.file_name().unwrap_or_default();
        let is = |arg: &Path| match &self.cwd {
            Some(cwd) => normalize(&cwd.join(arg)).is_ok_and(|p| p == file),
            None if arg.is_absolute() => normalize(arg).is_ok_and(|p| p == file),
            None => arg.file_name() == Some(name),
        };
        match &self.args {
            Args::List(args) => args.iter().skip(1).any(|a| is(Path::new(a))),
            Args::Line(line) => may_be_args(line, &name.to_string_lossy()).any(|a| is(Path::new(a))),
        }
    }
}

/// What may be an argument in a line where a space in a path looks like the end of one: every
/// word, and every run of words that ends with `name`.
fn may_be_args<'a>(line: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> {
    let starts = move || std::iter::once(0).chain(line.match_indices(' ').map(|(i, _)| i + 1));
    let ends = line.match_indices(name).map(|(i, n)| i + n.len());
    let whole = ends.filter(|e| line[*e..].is_empty() || line[*e..].starts_with(' '));
    let runs = whole.flat_map(move |e| starts().take_while(move |s| *s < e).map(move |s| &line[s..e]));
    line.split(' ').chain(runs)
}

/// The programs named `folio…` that run now.
pub fn running() -> Result<Vec<Process>, String> {
    if cfg!(target_os = "linux") {
        by_proc()
    } else {
        by_ps(&mut tool)
    }
}

fn is_folio(program: &Path) -> bool {
    program
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with("folio"))
}

#[cfg(unix)]
fn split(cmdline: &[u8]) -> Vec<OsString> {
    use std::os::unix::ffi::OsStringExt;
    let cmdline = cmdline.strip_suffix(b"\0").unwrap_or(cmdline);
    cmdline
        .split(|b| *b == 0)
        .map(|a| OsString::from_vec(a.to_vec()))
        .collect()
}

#[cfg(not(unix))]
fn split(cmdline: &[u8]) -> Vec<OsString> {
    let text = String::from_utf8_lossy(cmdline);
    text.trim_end_matches('\0').split('\0').map(OsString::from).collect()
}

fn by_proc() -> Result<Vec<Process>, String> {
    let mut seen = false;
    let mut out = Vec::new();
    for entry in fs::read_dir("/proc").map_err(|e| format!("/proc: {e}"))?.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else {
            continue;
        };
        seen |= pid == std::process::id();
        let exe = fs::read_link(entry.path().join("exe")).unwrap_or_default();
        let cwd = fs::read_link(entry.path().join("cwd")).ok();
        // Last: a process that ended meanwhile has none, and its folder is no doubt then. The
        // kernel's own have none either.
        let args = match fs::read(entry.path().join("cmdline")) {
            Ok(c) if !c.is_empty() => split(&c),
            _ => continue,
        };
        if is_folio(&exe) || args.first().is_some_and(|a| is_folio(Path::new(a))) {
            let args = Args::List(args);
            out.push(Process { pid, args, cwd });
        }
    }
    if seen {
        Ok(out)
    } else {
        Err("/proc does not show the processes".into())
    }
}

/// Whether a system tool worked and what it printed; an error when it did not start.
type ToolOutput = Result<(bool, String), String>;

/// Runs a system tool. In another locale it would print the letters of a path as codes.
fn tool(program: &str, args: &[&str]) -> ToolOutput {
    let out = Command::new(program)
        .args(args)
        .env("LC_ALL", "en_US.UTF-8")
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    Ok((out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned()))
}

/// The lines `<pid> <words>` of `ps`.
fn by_pid(ps: &str) -> impl Iterator<Item = (u32, &str)> {
    ps.lines()
        .filter_map(|l| l.trim().split_once(char::is_whitespace))
        .filter_map(|(pid, rest)| Some((pid.parse().ok()?, rest.trim())))
}

/// The current folder of each process in the fields `p<pid>` and `n<folder>` of `lsof`.
fn folders(lsof: &str) -> BTreeMap<u32, PathBuf> {
    let mut pid = None;
    let mut out = BTreeMap::new();
    for line in lsof.lines() {
        if let Some(p) = line.strip_prefix('p') {
            pid = p.parse().ok();
        } else if let (Some(p), Some(dir)) = (pid, line.strip_prefix('n')) {
            out.insert(p, PathBuf::from(dir));
        }
    }
    out
}

/// macOS: `ps` for the programs, `lsof` for their current folders and `ps` for their arguments.
fn by_ps(tool: &mut dyn FnMut(&str, &[&str]) -> ToolOutput) -> Result<Vec<Process>, String> {
    let (worked, all) = tool("/bin/ps", &["-axww", "-o", "pid=,comm="])?;
    if !worked {
        return Err("/bin/ps does not show the processes".into());
    }
    let ours = by_pid(&all).filter(|(pid, program)| *pid != std::process::id() && is_folio(Path::new(program)));
    let pids: Vec<String> = ours.map(|(pid, _)| pid.to_string()).collect();
    if pids.is_empty() {
        return Ok(Vec::new());
    }
    // Both say that they failed when one of these ended meanwhile, and still show the others. The
    // arguments last: who still has some was there when the folders were asked for.
    let pids = pids.join(",");
    let lsof = tool("/usr/sbin/lsof", &["-a", "-p", &pids, "-d", "cwd", "-Fpn"]);
    let mut dirs = folders(&lsof.map(|(_, o)| o).unwrap_or_default());
    let (_, lines) = tool("/bin/ps", &["-ww", "-o", "pid=,command=", "-p", &pids])?;
    let process = |(pid, line): (u32, &str)| Process {
        pid,
        args: Args::Line(line.to_string()),
        cwd: dirs.remove(&pid),
    };
    Ok(by_pid(&lines).map(process).collect())
}

/// This process's marks, held until it ends: one for each folder of folio's own files.
static MARKS: Mutex<Vec<(PathBuf, File)>> = Mutex::new(Vec::new());

fn marks(state: &Path) -> PathBuf {
    state.join("running")
}

fn open(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).truncate(false).write(true).open(path)
}

#[cfg(unix)]
fn same_file(f: &File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let id = |m: io::Result<fs::Metadata>| m.ok().map(|m| (m.dev(), m.ino()));
    let there = id(fs::metadata(path));
    there.is_some() && there == id(f.metadata())
}

#[cfg(not(unix))]
fn same_file(_: &File, path: &Path) -> bool {
    path.exists()
}

/// Says that this process is a folio that knows folio's own folder `state`, and drops the
/// marks of processes that ended.
pub(super) fn register(state: &Path) -> io::Result<()> {
    let mut held = MARKS.lock().unwrap_or_else(|p| p.into_inner());
    if held.iter().any(|(s, _)| s == state) {
        return Ok(());
    }
    let dir = marks(state);
    fs::create_dir_all(&dir)?;
    let mine = dir.join(std::process::id().to_string());
    for old in fs::read_dir(&dir)?.flatten().map(|e| e.path()).filter(|p| *p != mine) {
        if let Ok(f) = File::open(&old)
            && f.try_lock().is_ok()
        {
            let _ = fs::remove_file(&old);
        }
    }
    loop {
        let f = open(&mine)?;
        f.lock()?;
        // Another process may have dropped it as a mark of an earlier process with this id.
        if same_file(&f, &mine) {
            held.push((state.to_path_buf(), f));
            return Ok(());
        }
    }
}

fn registered(state: &Path, pid: u32) -> bool {
    pid == std::process::id() || File::open(marks(state).join(pid.to_string())).is_ok_and(|f| f.try_lock().is_err())
}

/// A folio of an older version that has the document open, if one runs; an error when that
/// cannot be told.
pub(super) fn older_user(doc: &DocFile) -> Result<Option<u32>, String> {
    let all = doc.home().processes()?;
    let state = doc.home().state();
    Ok(all
        .into_iter()
        .find(|p| p.uses(doc) && !registered(state, p.pid))
        .map(|p| p.pid))
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn process(args: Args, cwd: Option<&str>) -> Process {
        let cwd = cwd.map(PathBuf::from);
        Process { pid: 1, args, cwd }
    }

    #[rstest]
    #[case::relative(&["folio", "open", "docs/plan.md"], Some("/nowhere/app"), true)]
    #[case::up(&["folio", "open", "../plan.md"], Some("/nowhere/app/docs/x"), true)]
    #[case::full(&["folio", "open", "/nowhere/app/docs/plan.md"], None, true)]
    #[case::another_folder(&["folio", "open", "plan.md"], Some("/nowhere/app"), false)]
    #[case::another_file(&["folio", "open", "plan.txt"], Some("/nowhere/app/docs"), false)]
    #[case::another_project(&["folio", "open", "plan.md"], Some("/nowhere/other"), false)]
    #[case::the_name_in_other_words(&["folio", "ask", "a.md", "goal", "See plan.md"], Some("/nowhere/app"), false)]
    #[case::a_folder_we_may_not_see(&["folio", "open", "plan.md"], None, true)]
    fn a_process_uses_the_file_of_its_arguments(#[case] args: &[&str], #[case] cwd: Option<&str>, #[case] want: bool) {
        let file = Path::new("/nowhere/app/docs/plan.md");
        let list = Args::List(args.iter().map(OsString::from).collect());
        assert_eq!(process(list, cwd).uses(file), want, "apart");
        let line = Args::Line(args.join(" "));
        assert_eq!(process(line, cwd).uses(file), want, "in one line");
    }

    #[rstest]
    #[case("мои планы/план один.md", "/nowhere", true)]
    #[case("../мои планы/план один.md", "/nowhere/app", true)]
    #[case("план один.md", "/nowhere/app", false)]
    #[case("один.md", "/nowhere/мои планы", false)]
    fn a_path_with_spaces_is_found_in_one_line(#[case] arg: &str, #[case] cwd: &str, #[case] want: bool) {
        let line = Args::Line(format!("/opt/My Tools/folio open --size 15 {arg} --mode dark"));
        let file = Path::new("/nowhere/мои планы/план один.md");
        assert_eq!(process(line, Some(cwd)).uses(file), want);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_of_another_name_is_the_file_it_leads_to() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().canonicalize().unwrap();
        let file = dir.join("plan.md");
        fs::write(&file, "x").unwrap();
        std::os::unix::fs::symlink(&file, dir.join("link.md")).unwrap();
        for args in [
            Args::Line("folio open link.md".into()),
            Args::List(["folio", "open", "link.md"].map(OsString::from).into()),
        ] {
            assert!(process(args, dir.to_str()).uses(&file));
        }
    }

    #[test]
    fn the_tools_name_programs_and_folders_with_spaces_in_their_path() {
        let ps = "    1 /sbin/launchd\n  612 /opt/My Tools/folio\n 7001 folio\n  613 /opt/folio/bin/vim\n";
        let folios = by_pid(ps).filter(|(_, program)| is_folio(Path::new(program)));
        assert_eq!(folios.map(|(pid, _)| pid).collect::<Vec<_>>(), [612, 7001]);
        let lsof = "p612\nfcwd\nn/nowhere/мои планы\np7001\nfcwd\nn/\n";
        let want = [(612, "/nowhere/мои планы".into()), (7001, "/".into())];
        assert_eq!(folders(lsof), BTreeMap::from(want));
    }

    /// Its folder could not be told, and it would count for every file of that name.
    #[rstest]
    fn a_process_that_ends_while_folio_looks_is_not_in_the_list(#[values(1, 2)] calls: usize) {
        let mut n = 0;
        let mut tool = |program: &str, args: &[&str]| {
            n += 1;
            let alive: &[u32] = if n <= calls { &[612, 7001] } else { &[612] };
            let line = |pid: &u32| match (program, args) {
                ("/usr/sbin/lsof", _) => format!("p{pid}\nfcwd\nn/nowhere/app\n"),
                (_, ["-axww", ..]) => format!("{pid} /opt/folio\n"),
                _ => format!("{pid} /opt/folio answer plan.md\n"),
            };
            Ok((true, alive.iter().map(line).collect()))
        };
        let all = by_ps(&mut tool).unwrap();
        assert_eq!(all.iter().map(|p| p.pid).collect::<Vec<_>>(), [612]);
        assert_eq!(all[0].cwd.as_deref(), Some(Path::new("/nowhere/app")));
    }

    #[test]
    fn this_process_shows_in_the_list_of_the_system() {
        // The test program is named `folio-<hash>`.
        let all = running().unwrap();
        assert!(cfg!(not(target_os = "linux")) || all.iter().any(|p| p.pid == std::process::id()));
    }
}
