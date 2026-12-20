//! The agent skill: `skills/folio/SKILL.md`, built into the binary, and where
//! `folio agent install|uninstall` puts it for each agent.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::host::{HostError, Result};

/// The skill, as the repository has it in `skills/folio/SKILL.md`.
pub const SKILL: &str = include_str!("../../../skills/folio/SKILL.md");

/// An agent that reads skills.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    /// Claude Code: `.claude/skills`.
    Claude,
    /// Codex and other agents that read `.agents/skills`.
    Codex,
}

/// What the paths start from: the folders the environment names.
#[derive(Clone, Debug, Default)]
pub struct Places {
    pub cwd: PathBuf,
    pub home: Option<PathBuf>,
    pub claude_config_dir: Option<PathBuf>,
}

impl Places {
    /// From this process: the current folder, `HOME` and `CLAUDE_CONFIG_DIR` (empty is unset).
    pub fn from_env() -> Result<Places> {
        let var = |k| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        Ok(Places {
            cwd: std::env::current_dir()?,
            home: var("HOME"),
            claude_config_dir: var("CLAUDE_CONFIG_DIR"),
        })
    }

    fn home(&self) -> Result<&Path> {
        self.home
            .as_deref()
            .ok_or_else(|| HostError::Usage("HOME is not set".into()))
    }

    /// The project: the nearest folder up with `.git` or `.jj`, else the current folder.
    pub fn project(&self) -> &Path {
        self.cwd
            .ancestors()
            .find(|d| d.join(".git").exists() || d.join(".jj").exists())
            .unwrap_or(&self.cwd)
    }

    /// The skill's folder for `agent`, in the project or (`global`) for the user.
    pub fn skill_dir(&self, agent: Agent, global: bool) -> Result<PathBuf> {
        let base = match (agent, global) {
            (Agent::Claude, false) => self.project().join(".claude"),
            (Agent::Claude, true) => match &self.claude_config_dir {
                Some(d) => d.clone(),
                None => self.home()?.join(".claude"),
            },
            (Agent::Codex, false) => self.project().join(".agents"),
            (Agent::Codex, true) => self.home()?.join(".agents"),
        };
        Ok(base.join("skills/folio"))
    }
}

/// What an install or uninstall did.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Report {
    pub agent: Agent,
    pub scope: &'static str,
    /// The skill file.
    pub path: PathBuf,
    /// Install: the file was written (it was missing or differed).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub written: Option<bool>,
    /// Uninstall: the folder was removed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub removed: Option<bool>,
    /// Uninstall: why nothing was removed (`absent`, `not_folio`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept: Option<&'static str>,
}

fn scope(global: bool) -> &'static str {
    if global { "global" } else { "project" }
}

/// Puts the skill where `agent` reads it; writes only when the file differs.
pub fn install(places: &Places, agent: Agent, global: bool) -> Result<Report> {
    let path = places.skill_dir(agent, global)?.join("SKILL.md");
    let written = std::fs::read_to_string(&path).ok().as_deref() != Some(SKILL);
    if written {
        std::fs::create_dir_all(path.parent().expect("a folder"))?;
        std::fs::write(&path, SKILL)?;
    }
    Ok(Report {
        agent,
        scope: scope(global),
        path,
        written: Some(written),
        removed: None,
        kept: None,
    })
}

/// Removes the skill's folder, only when its SKILL.md is folio's.
pub fn uninstall(places: &Places, agent: Agent, global: bool) -> Result<Report> {
    let dir = places.skill_dir(agent, global)?;
    let path = dir.join("SKILL.md");
    let kept = match std::fs::read_to_string(&path) {
        Err(_) => Some("absent"),
        Ok(text) if !is_folio(&text) => Some("not_folio"),
        Ok(_) => {
            std::fs::remove_dir_all(&dir)?;
            None
        }
    };
    Ok(Report {
        agent,
        scope: scope(global),
        path,
        written: None,
        removed: Some(kept.is_none()),
        kept,
    })
}

/// The skill's front matter says `name: folio`.
pub fn is_folio(text: &str) -> bool {
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return false;
    }
    lines.take_while(|l| l.trim_end() != "---").any(|l| {
        l.split_once(':')
            .is_some_and(|(k, v)| k.trim() == "name" && v.trim() == "folio")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[test]
    fn the_built_in_skill_is_folio_s() {
        assert!(is_folio(SKILL));
        assert!(SKILL.lines().any(|l| l.starts_with("description: ")));
    }

    #[rstest]
    #[case("---\nname: folio\ndescription: x\n---\nbody", true)]
    #[case("---\ndescription: x\nname:  folio \n---\n", true)]
    #[case("---\nname: spruce\n---\nname: folio\n", false)]
    #[case("name: folio\n", false)]
    #[case("", false)]
    fn only_a_front_matter_name_folio_is_folio_s(#[case] text: &str, #[case] ours: bool) {
        assert_eq!(is_folio(text), ours);
    }

    #[test]
    fn the_project_is_the_nearest_repository_up_else_the_current_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let deep = tmp.path().join("repo/a/b");
        std::fs::create_dir_all(&deep).unwrap();
        let places = Places {
            cwd: deep.clone(),
            ..Places::default()
        };
        assert_eq!(places.project(), deep);
        std::fs::create_dir(tmp.path().join("repo/.jj")).unwrap();
        assert_eq!(places.project(), tmp.path().join("repo"));
    }

    #[test]
    fn a_global_install_with_no_home_is_a_usage_error() {
        let places = Places::default();
        let e = install(&places, Agent::Codex, true).unwrap_err();
        assert_eq!(e.exit_code(), 2);
    }
}
