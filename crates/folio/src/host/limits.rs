//! Whether folio can keep the limits of a binding (SPEC §5.1). Each kind of agent has its own
//! way; a limit with none, and one of the agent's own settings that a start would lose, refuse
//! the call: folio never starts an agent with more than it can say.
//!
//! The settings of the agent and of the project are read only to take rights away.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::binding::{Access, Binding, Env, Home, Kind, var};

type Checked<T> = std::result::Result<T, String>;

/// Files that usually hold secrets: Claude Code never reads them for a called conversation.
const SECRETS: [&str; 7] = [
    "Read(**/.env)",
    "Read(**/.env.*)",
    "Read(**/*.pem)",
    "Read(**/*.key)",
    "Read(**/id_rsa*)",
    "Read(**/id_ed25519*)",
    "Read(**/.netrc)",
];

/// The exact id of a conversation in the agent's form. A name or «the last one» is refused.
pub fn conversation(agent: Kind, id: &str) -> Checked<()> {
    let uuid = id.len() == 36
        && id.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        });
    let word = !id.is_empty()
        && id.len() <= 200
        && !id.starts_with('-')
        && id.chars().all(|c| c.is_ascii_graphic() && c != '"' && c != '\\');
    match agent {
        Kind::Claude | Kind::Codex if !uuid => Err(format!(
            "«{id}» is not the exact id of a conversation; leave --conversation out when there is none"
        )),
        Kind::Other if !word => Err("--conversation is an id: visible ASCII characters, no spaces".into()),
        _ => Ok(()),
    }
}

/// Every rule the agent must be started with to keep the limits of `b`, or why folio cannot.
pub fn check(b: &Binding, home: &Home, env: &Env) -> Checked<Vec<String>> {
    if let Some(id) = &b.conversation {
        conversation(b.agent, id)?;
    }
    for name in &b.pass_env {
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        if name.is_empty() || !name.chars().all(word) || name.starts_with("FOLIO") {
            return Err(format!("«{name}» is not the name of a variable to pass"));
        }
    }
    let folder = Path::new(&b.directory);
    if b.access == Access::Edit && real(home.path()).starts_with(folder) {
        return Err(format!(
            "the agent could change folio's own records: they are in the folder {}",
            b.directory
        ));
    }
    match b.agent {
        Kind::Claude => claude(b, folder, env),
        Kind::Codex => codex(b, folder, env),
        Kind::Other if !b.denied.is_empty() => Err("folio cannot keep --deny for this program".into()),
        Kind::Other => Ok(Vec::new()),
    }
}

/// The real path of what may not be there yet: links of the part that is there resolved.
fn real(path: &Path) -> PathBuf {
    for up in path.ancestors() {
        if let (Ok(found), Ok(rest)) = (std::fs::canonicalize(up), path.strip_prefix(up)) {
            return found.join(rest);
        }
    }
    path.to_path_buf()
}

/// The text of a settings file; `None` when there is none.
fn settings(path: &Path) -> Checked<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("the limits in {} cannot be read: {e}", path.display())),
    }
}

/// Where the agent of this user keeps its settings.
fn config(env: &Env, name: &str, folder: &str) -> Checked<PathBuf> {
    var(env, name)
        .or_else(|| Some(var(env, "HOME")?.join(folder)))
        .ok_or_else(|| "HOME is not set".into())
}

/// Claude Code starts with `--restricted`: no settings of the user or the project, so nothing
/// there gives it a right or a hook. What they forbid is passed on as `--disallowedTools`.
fn claude(b: &Binding, folder: &Path, env: &Env) -> Checked<Vec<String>> {
    let mut all = b.denied.clone();
    all.extend(SECRETS.map(str::to_string));
    let user = config(env, "CLAUDE_CONFIG_DIR", ".claude")?;
    for path in [
        user.join("settings.json"),
        folder.join(".claude/settings.json"),
        folder.join(".claude/settings.local.json"),
    ] {
        let Some(text) = settings(&path)? else { continue };
        let v: Value =
            serde_json::from_str(&text).map_err(|_| format!("the limits in {} cannot be read", path.display()))?;
        let lost = |what: &str| format!("{what} in {} would not hold for a called agent", path.display());
        if v["permissions"]["defaultMode"] == "plan" && b.access == Access::Edit {
            return Err(lost("the plan mode"));
        }
        if v["sandbox"]["filesystem"]["denyRead"]
            .as_array()
            .is_some_and(|d| !d.is_empty())
        {
            return Err(lost("sandbox.filesystem.denyRead"));
        }
        if guards(&v["hooks"]["PreToolUse"], b.access) {
            return Err(lost("a PreToolUse hook"));
        }
        // Paths of a project's file start from the project, of the user's from its folder.
        let from = if path.starts_with(folder.join(".claude")) {
            folder
        } else {
            &user
        };
        for (key, asks) in [("deny", false), ("ask", true)] {
            for rule in v["permissions"][key].as_array().into_iter().flatten() {
                let rule = rule.as_str().ok_or_else(|| lost("a rule"))?;
                // Commands are a closed list for a called agent: what asked before is not in it.
                if !(asks && rule.starts_with("Bash")) {
                    all.push(rooted(rule, from));
                }
            }
        }
    }
    let mut out: Vec<String> = Vec::new();
    for rule in all {
        if matches!(rule.as_str(), "Bash" | "Bash(*)" | "Bash(:*)") || rule.starts_with("Bash(folio") {
            return Err(format!("the rule {rule} forbids folio's own commands"));
        }
        if !is_rule(&rule) {
            return Err(format!("«{rule}» is not a rule folio can keep"));
        }
        if !out.contains(&rule) {
            out.push(rule);
        }
    }
    Ok(out)
}

/// `Tool` or `Tool(words)`, in one line.
fn is_rule(rule: &str) -> bool {
    let (tool, rest) = rule.split_at(rule.find('(').unwrap_or(rule.len()));
    let word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '*');
    tool.starts_with(|c: char| c.is_ascii_alphabetic())
        && tool.chars().all(word)
        && (rest.is_empty() || (rest.len() > 2 && rest.ends_with(')')))
        && !rule.chars().any(char::is_control)
}

/// A file rule on `/path`, which means the folder of its settings file, as an absolute one.
fn rooted(rule: &str, from: &Path) -> String {
    let files = ["Read(", "Edit(", "Write(", "Glob(", "Grep(", "NotebookEdit("];
    for tool in files {
        if let Some(path) = rule.strip_prefix(tool)
            && path.starts_with('/')
            && !path.starts_with("//")
        {
            return format!("{tool}/{}{path}", from.display());
        }
    }
    rule.to_string()
}

/// A hook may refuse a tool the called agent has. `--restricted` does not run it, so its limit
/// would be lost; one on commands alone is no loss, since those are a closed list.
fn guards(hooks: &Value, access: Access) -> bool {
    let tools: &[&str] = match access {
        Access::Read => &["Read", "Grep", "Glob"],
        Access::Edit => &["Read", "Grep", "Glob", "Edit", "Write"],
    };
    hooks.as_array().into_iter().flatten().any(|h| {
        let matcher = h["matcher"].as_str().unwrap_or("");
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '|' | ' ');
        matcher.is_empty() || !matcher.chars().all(plain) || matcher.split('|').any(|m| tools.contains(&m.trim()))
    })
}

/// Codex keeps its limits with its sandbox: writes in the folder alone, no network, nothing
/// outside of it on a rule or an approval.
fn codex(b: &Binding, folder: &Path, env: &Env) -> Checked<Vec<String>> {
    if !b.denied.is_empty() {
        return Err("Codex has no way to keep --deny".into());
    }
    if b.access == Access::Read {
        return Err(
            "Codex's read-only sandbox does not let folio's commands write an answer; bind it with --access edit"
                .into(),
        );
    }
    if !Path::new(&b.document).starts_with(folder) {
        return Err(format!(
            "Codex's sandbox writes only in {}, and the document is elsewhere",
            b.directory
        ));
    }
    let home = config(env, "CODEX_HOME", ".codex")?;
    let path = home.join("config.toml");
    let lost = |what: &str| format!("{what} in {} would not hold for a called agent", path.display());
    if let Some(text) = settings(&path)? {
        let v: toml::Table = text
            .parse()
            .map_err(|_| format!("the limits in {} cannot be read", path.display()))?;
        if v.contains_key("permissions") || v.contains_key("default_permissions") {
            return Err(lost("the permission profile"));
        }
        if v.get("sandbox_mode").and_then(|m| m.as_str()) == Some("read-only") {
            return Err(lost("the read-only sandbox"));
        }
        let own = v.get("sandbox_workspace_write").and_then(|t| t.as_table());
        let excludes = |t: &toml::Table| {
            t.iter()
                .any(|(k, v)| k.starts_with("exclude_") && v.as_bool() == Some(true))
        };
        if own.is_some_and(excludes) {
            return Err(lost("the sandbox without temporary folders"));
        }
    }
    let rules = home.join("rules");
    for f in std::fs::read_dir(&rules).into_iter().flatten().flatten() {
        let text = settings(&f.path())?.unwrap_or_default();
        if text.contains("forbidden") || text.contains("prompt") {
            return Err(format!(
                "the command rules in {} would not hold for a called agent",
                rules.display()
            ));
        }
    }
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case(Kind::Claude, "0f4c2a9e-1b7d-4c55-9a31-5d2f8e6b7c10", true)]
    #[case(Kind::Codex, "0f4c2a9e-1b7d-4c55-9a31-5d2f8e6b7c10", true)]
    #[case::a_name(Kind::Claude, "my plan", false)]
    #[case::the_last_one(Kind::Codex, "--last", false)]
    #[case::none(Kind::Claude, "", false)]
    #[case(Kind::Other, "chat/42", true)]
    #[case::a_flag(Kind::Other, "--yolo", false)]
    #[case::two_lines(Kind::Other, "a\nb", false)]
    fn a_conversation_is_named_by_its_exact_id(#[case] agent: Kind, #[case] id: &str, #[case] good: bool) {
        assert_eq!(conversation(agent, id).is_ok(), good);
    }

    #[test]
    fn a_rule_from_a_settings_file_keeps_its_root() {
        let from = Path::new("/work/app");
        assert_eq!(rooted("Read(/secrets/**)", from), "Read(//work/app/secrets/**)");
        assert_eq!(rooted("Read(//etc/**)", from), "Read(//etc/**)");
        assert_eq!(rooted("Bash(/bin/ls)", from), "Bash(/bin/ls)");
        assert_eq!(rooted("Edit(src/**)", from), "Edit(src/**)");
    }

    #[rstest]
    #[case(r#"[{"matcher": "Bash"}]"#, false)]
    #[case(r#"[{"matcher": "Edit|Write"}]"#, true)]
    #[case(r#"[{"hooks": []}]"#, true)]
    #[case(r#"[{"matcher": "mcp__.*"}]"#, true)]
    #[case("null", false)]
    fn a_hook_on_a_tool_the_agent_gets_is_a_limit(#[case] hooks: &str, #[case] guard: bool) {
        assert_eq!(guards(&serde_json::from_str(hooks).unwrap(), Access::Edit), guard);
    }
}
