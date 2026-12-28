//! The installed skill stays the one of this folio: an agent that runs folio with an old copy
//! would not know its newer commands. Only a copy that an earlier folio wrote and nobody changed
//! is written again, and only the user's own ones: a project's copy is a file of its repository.

use std::path::Path;

use sha2::{Digest, Sha256};

use super::{Agent, Places, SKILL};

/// The skills of earlier versions, by the SHA-256 of their text, oldest first. When the skill
/// changes, the hash it had comes here (a test says so).
const OLD: &[&str] = &[
    "3e9dda8ff598ed5efbfbb265deb8a3026d8e28e0d7f63ec198628241bf739611",
    "0bb8bb243ce650318505a3e7598c4a1645070c01b341d86d4c3815e01891db3c",
    "31ae3c4f2d4eb82f2dd7a5d9090587d1b22ad358d8ae75fe2fcee61a27ec5a25",
    "acf6e2da1f98471b609b97f8f19327b71b27f7b5dfc85f66f8c19faa1d870f2b",
    "f7f133722d609c25bfde468d37a2c3de438d370d707a5e446bc3a08bb6271610",
    "b0d3cd8dc3b9d0f0f4360b47c309985849e24e9bb50c628ce7984249a298d6da",
    "fca15b43e679f95dcd00ff5392f56b72afb03bc450833a3ddf162bab4a500197",
    "58b64abc92f15281757a769c12a07821d3658e800817ca0b919882640715885b",
    "b55740e8f65ff07c3d554314425142286f80f150f8cb58056093f0684f4eaf81",
    "6ee5363de274146bb147820dc7523313f86ab949ca54907f146153f651cd1f0f",
    "a702a4cae4a11498635d2435a67f3f6d52200b0bd1a52f728218e89218b6bb0a",
    "41ea4f80a9e36c3f442dfb07a6cc113366f81e59083d2b6c04f508e6406571c0",
    "55fde54fd8627f3d3ddcdd4c7916f766b133f6b5e8b1697cebeecdb743e0bb59",
    "1c4c16399dbdcb921db870f187f79eb752576dc06a42d38b11adf062f3266d23",
    "c503e6fcf6747f7c67d20fc61d17c17f27f319f0c0817b1b02ba671a488e1389",
];

fn hash(text: &str) -> String {
    Sha256::digest(text).iter().map(|b| format!("{b:02x}")).collect()
}

/// Writes the skill over each old copy of the user's agents. It never fails: the command that
/// asked for it goes on.
pub fn refresh(places: &Places) {
    for agent in [Agent::Claude, Agent::Codex] {
        if let Ok(dir) = places.skill_dir(agent, true) {
            one(&dir.join("SKILL.md"));
        }
    }
}

fn one(path: &Path) {
    let old = std::fs::read_to_string(path).is_ok_and(|t| OLD.contains(&hash(&t).as_str()));
    if !old {
        return;
    }
    // A whole file or the old one: an agent may read it right now.
    let new = path.with_file_name(format!(".SKILL.md.{}.new", std::process::id()));
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if std::fs::write(&new, SKILL)
        .and_then(|()| std::fs::rename(&new, target))
        .is_err()
    {
        let _ = std::fs::remove_file(&new);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(home: &Path) -> Places {
        Places {
            cwd: home.to_path_buf(),
            home: Some(home.to_path_buf()),
            claude_config_dir: Some(home.join("second")),
        }
    }

    /// The hash of the skill as it is. When this test fails, put the hash that is here at the end
    /// of [`OLD`], then the new one here.
    #[test]
    fn a_changed_skill_leaves_its_old_hash_behind() {
        assert_eq!(
            hash(SKILL),
            "3c7c40332340f37d31022e9ee8010aef80db7138d1498d1d82b5791456cc9d3e"
        );
        assert!(!OLD.contains(&hash(SKILL).as_str()));
    }

    #[test]
    fn only_a_copy_there_that_nobody_changed_is_written_again() {
        let tmp = tempfile::tempdir().unwrap();
        let places = places(tmp.path());
        let file = |a| places.skill_dir(a, true).unwrap().join("SKILL.md");
        refresh(&places);
        assert!(!file(Agent::Claude).exists(), "it installs nothing");
        let mine = "---\nname: folio\n---\nmy own words\n";
        std::fs::create_dir_all(file(Agent::Claude).parent().unwrap()).unwrap();
        std::fs::write(file(Agent::Claude), mine).unwrap();
        refresh(&places);
        assert_eq!(std::fs::read_to_string(file(Agent::Claude)).unwrap(), mine);
    }
}
