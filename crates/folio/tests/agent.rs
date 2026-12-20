//! `folio skill` and `folio agent install|uninstall`, each test in its own temp folders; HOME
//! and CLAUDE_CONFIG_DIR are set on the child process only.

use std::path::{Path, PathBuf};

use rstest::rstest;

mod common;
use common::{Run, folio_env};

/// A project (a git repository with a folder inside) and a home, both empty.
struct World {
    _tmp: tempfile::TempDir,
    project: PathBuf,
    inside: PathBuf,
    home: PathBuf,
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    // The child's current folder comes back with links resolved (/private/var on macOS).
    let root = tmp.path().canonicalize().unwrap();
    let project = root.join("project");
    let inside = project.join("src/deep");
    let home = root.join("home");
    std::fs::create_dir_all(project.join(".git")).unwrap();
    std::fs::create_dir_all(&inside).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    World {
        _tmp: tmp,
        project,
        inside,
        home,
    }
}

impl World {
    /// Runs folio inside the project with this home and no CLAUDE_CONFIG_DIR, unless given.
    fn run(&self, args: &[&str], claude_config_dir: Option<&Path>) -> Run {
        folio_env(
            &self.inside,
            args,
            None,
            &[("HOME", Some(&self.home)), ("CLAUDE_CONFIG_DIR", claude_config_dir)],
        )
    }
}

fn repo_skill() -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/folio/SKILL.md");
    std::fs::read_to_string(p).unwrap()
}

fn json(r: &Run) -> serde_json::Value {
    assert_eq!(r.code, 0, "{}", r.err);
    serde_json::from_str(&r.out).unwrap_or_else(|e| panic!("{e}: {}", r.out))
}

#[test]
fn folio_skill_prints_the_repository_s_skill_file() {
    let w = world();
    let r = w.run(&["skill"], None);
    assert_eq!(r.code, 0);
    assert_eq!(r.out, repo_skill());
    assert!(r.out.starts_with("---\nname: folio\ndescription: "));
}

#[rstest]
#[case::claude_project("claude", false, "project/.claude/skills/folio/SKILL.md")]
#[case::claude_global("claude", true, "home/.claude/skills/folio/SKILL.md")]
#[case::codex_project("codex", false, "project/.agents/skills/folio/SKILL.md")]
#[case::codex_global("codex", true, "home/.agents/skills/folio/SKILL.md")]
fn install_writes_the_skill_once_and_uninstall_removes_its_folder(
    #[case] agent: &str,
    #[case] global: bool,
    #[case] place: &str,
) {
    let w = world();
    let root = w.home.parent().unwrap();
    let path = root.join(place);
    let mut args = vec!["agent", "install", agent, "--json"];
    if global {
        args.push("--global");
    }

    let first = json(&w.run(&args, None));
    assert_eq!(first["agent"], agent);
    assert_eq!(first["scope"], if global { "global" } else { "project" });
    assert_eq!(first["written"], true);
    assert_eq!(Path::new(first["path"].as_str().unwrap()), path);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), repo_skill());

    let again = json(&w.run(&args, None));
    assert_eq!(again["written"], false, "the same skill again is not written");

    args[1] = "uninstall";
    let gone = json(&w.run(&args, None));
    assert_eq!((gone["removed"].clone(), gone.get("kept")), (true.into(), None));
    assert!(!path.parent().unwrap().exists());
    let none = json(&w.run(&args, None));
    assert_eq!(
        (none["removed"].clone(), none["kept"].clone()),
        (false.into(), "absent".into())
    );
}

#[test]
fn a_global_claude_install_goes_to_claude_config_dir_when_it_is_set() {
    let w = world();
    let config = w.home.parent().unwrap().join("claude-config");
    let r = json(&w.run(&["agent", "install", "claude", "--global", "--json"], Some(&config)));
    let path = config.join("skills/folio/SKILL.md");
    assert_eq!(Path::new(r["path"].as_str().unwrap()), path);
    assert!(path.exists());
    assert!(!w.home.join(".claude").exists());
}

#[test]
fn install_replaces_an_older_folio_skill() {
    let w = world();
    let path = w.project.join(".claude/skills/folio/SKILL.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "---\nname: folio\ndescription: old\n---\nold\n").unwrap();
    let r = w.run(&["agent", "install", "claude"], None);
    assert_eq!((r.code, r.out.clone()), (0, format!("installed {}\n", path.display())));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), repo_skill());
}

#[rstest]
#[case("claude", ".claude")]
#[case("codex", ".agents")]
fn uninstall_leaves_a_foreign_skill_alone(#[case] agent: &str, #[case] dir: &str) {
    let w = world();
    let folder = w.project.join(dir).join("skills/folio");
    std::fs::create_dir_all(&folder).unwrap();
    let foreign = "---\nname: other\ndescription: not folio's\n---\n";
    std::fs::write(folder.join("SKILL.md"), foreign).unwrap();
    std::fs::write(folder.join("notes.md"), "mine").unwrap();
    let r = json(&w.run(&["agent", "uninstall", agent, "--json"], None));
    assert_eq!(
        (r["removed"].clone(), r["kept"].clone()),
        (false.into(), "not_folio".into())
    );
    assert_eq!(std::fs::read_to_string(folder.join("SKILL.md")).unwrap(), foreign);
    assert!(folder.join("notes.md").exists());
}

#[test]
fn outside_a_repository_the_project_is_the_current_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let r = folio_env(
        tmp.path(),
        &["agent", "install", "codex"],
        None,
        &[("HOME", Some(&home))],
    );
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(tmp.path().join(".agents/skills/folio/SKILL.md").exists());
}

#[test]
fn an_unknown_agent_is_bad_usage() {
    let w = world();
    assert_eq!(w.run(&["agent", "install", "gemini"], None).code, 2);
}
