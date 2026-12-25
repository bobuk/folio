//! Which conversation runs folio, as its environment says, and the binding it gets by itself
//! (SPEC §5.1). An agent that opens a document or listens to it can then be called back, also
//! when it never heard of `folio agent bind`. It allows nothing: the person is asked at the first
//! call, with the rights the agent would have.

use std::io::BufRead;
use std::path::{Path, PathBuf};

use super::binding::{self, Access, Asked, Binding, Env, Kind, var};
use super::home::{self, DocFile};
use super::{limits, owner};

/// The agent and the exact id of its conversation. None when nobody says it, and when two do: an
/// agent that another one started has the variables of both.
fn conversation(env: &Env) -> Option<(Kind, String)> {
    let id = |name| var(env, name)?.into_os_string().into_string().ok();
    let (kind, id) = match (id("CLAUDE_CODE_SESSION_ID"), id("CODEX_THREAD_ID")) {
        (Some(id), None) => (Kind::Claude, id),
        (None, Some(id)) => (Kind::Codex, id),
        _ => return None,
    };
    limits::conversation(kind, &id).ok()?;
    Some((kind, id))
}

/// The folder the conversation began in. Claude Code finds a conversation only from there, and
/// keeps it in `projects/<folder>/<id>.jsonl`, whose lines name the folder.
fn began(id: &str, env: &Env) -> Option<PathBuf> {
    let config = var(env, "CLAUDE_CONFIG_DIR").or_else(|| Some(var(env, "HOME")?.join(".claude")))?;
    let name = format!("{id}.jsonl");
    let mut all = std::fs::read_dir(config.join("projects")).ok()?.flatten();
    let file = all.find_map(|p| std::fs::File::open(p.path().join(&name)).ok())?;
    std::io::BufReader::new(file)
        .lines()
        .take(50)
        .map_while(Result::ok)
        .find_map(|l| {
            Some(PathBuf::from(
                serde_json::from_str::<serde_json::Value>(&l).ok()?["cwd"].as_str()?,
            ))
        })
        .filter(|d| d.is_absolute())
}

/// Binds the conversation that runs this command to `file`, when nobody else is bound. A binding
/// folio made itself goes to the conversation that works with the document now; one that an agent
/// asked for stays. It never fails the command: without a binding the person is told how to call.
pub fn bind(file: &DocFile, env: &Env, cwd: &Path, me: &owner::Me, now: i64) {
    let Some((agent, id)) = conversation(env) else { return };
    if me.called() {
        return;
    }
    let old: Option<Binding> = match file.home().place(file).map(|p| p.read(&p.binding())) {
        Ok(Ok(old)) => old,
        _ => return,
    };
    if old.is_some_and(|b| !b.by_itself || (b.agent == agent && b.conversation.as_deref() == Some(&*id))) {
        return;
    }
    // Codex cannot write an answer from its read-only sandbox ([`limits`]).
    let (from, access) = match agent {
        Kind::Claude => (began(&id, env), Access::Read),
        _ => (None, Access::Edit),
    };
    let asked = Asked {
        agent,
        name: None,
        program: None,
        directory: from.or_else(|| home::project(cwd)).unwrap_or_else(|| cwd.to_path_buf()),
        conversation: Some(id),
        access,
        denied: Vec::new(),
        pass_env: Vec::new(),
    };
    let Ok(mut new) = binding::make(file, &asked, env, now) else {
        return;
    };
    new.by_itself = true;
    let _ = binding::bind(file, &new, me);
}
