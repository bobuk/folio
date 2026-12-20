//! Themes from files (CM decision 149): CM's own token file (`.toml`), a VS Code colour theme
//! (`.json`, comments and trailing commas allowed) or a base16 scheme (`.yaml`). A VS Code or
//! base16 theme has one look; it serves both the light and the dark one. Ported from CM.app
//! (`crates/cm-app/src/theme_import.rs`).

use std::path::Path;

use rune::Color;

use crate::theme::{Loaded, Tokens, color, try_parse};

/// Loads a theme file by its kind.
pub fn load(path: &Path) -> Result<Loaded, String> {
    let src = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let (name, light, dark) = match ext.as_str() {
        "toml" => {
            let (l, d) = try_parse(&src)?;
            (stem, l, d)
        }
        "json" => {
            let (n, t) = vscode(&src)?;
            (n.unwrap_or(stem), t.clone(), t)
        }
        "yaml" | "yml" => {
            let (n, t) = base16(&src)?;
            (n.unwrap_or(stem), t.clone(), t)
        }
        _ => {
            return Err(format!("{}: not a .toml, .json or .yaml theme", path.display()));
        }
    };
    Ok(Loaded {
        name,
        path: path.display().to_string(),
        light,
        dark,
    })
}

/// A VS Code theme: `colors` give the background, the text and the accent.
pub fn vscode(src: &str) -> Result<(Option<String>, Tokens), String> {
    let v: serde_json::Value = serde_json::from_str(&strip_jsonc(src)).map_err(|e| format!("VS Code theme: {e}"))?;
    let colors = v.get("colors").ok_or("VS Code theme: no `colors`")?;
    let pick = |keys: &[&str]| -> Option<Color> {
        keys.iter()
            .find_map(|k| colors.get(*k).and_then(|c| c.as_str()))
            .and_then(|c| color(c).ok())
    };
    let bg = pick(&["editor.background", "sideBar.background"]).ok_or("VS Code theme: no editor.background")?;
    let fg = pick(&["editor.foreground", "foreground"]).ok_or("VS Code theme: no editor.foreground")?;
    let accent = pick(&["focusBorder", "button.background", "textLink.foreground"]).unwrap_or(fg);
    let holds = pick(&["editorError.foreground", "errorForeground"]).unwrap_or(accent);
    let look = pick(&["descriptionForeground", "editorLineNumber.foreground"]).unwrap_or(fg);
    let hue = |k: &str| pick(&[k]).unwrap_or(look);
    let columns = [
        look,
        hue("terminal.ansiCyan"),
        hue("terminal.ansiBlue"),
        hue("terminal.ansiMagenta"),
        hue("terminal.ansiYellow"),
        hue("terminal.ansiGreen"),
    ];
    let name = v.get("name").and_then(|n| n.as_str()).map(str::to_owned);
    Ok((
        name,
        Tokens {
            bg,
            fg,
            accent,
            holds,
            look,
            columns,
        },
    ))
}

/// A base16 scheme: `base00` … `base0F`.
pub fn base16(src: &str) -> Result<(Option<String>, Tokens), String> {
    let mut name = None;
    let mut base = [None; 16];
    for line in src.lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let k = k.trim();
        let v = v.split('#').next().unwrap_or("").trim().trim_matches(['"', '\'']);
        if k == "scheme" || k == "name" {
            name = Some(v.to_owned());
        } else if let Some(n) = k.strip_prefix("base0").and_then(|h| u8::from_str_radix(h, 16).ok()) {
            let hex = if v.starts_with('#') {
                v.to_owned()
            } else {
                format!("#{v}")
            };
            base[n as usize] = color(&hex).ok();
        }
    }
    let b = |i: usize| base[i].ok_or(format!("base16 theme: no base0{i:X}"));
    let tokens = Tokens {
        bg: b(0x0)?,
        fg: b(0x5)?,
        accent: b(0xD)?,
        holds: b(0x8)?,
        look: b(0x3)?,
        columns: [b(0x3)?, b(0xC)?, b(0xD)?, b(0xE)?, b(0xA)?, b(0xB)?],
    };
    Ok((name, tokens))
}

/// JSON with comments and trailing commas, as VS Code writes it, made plain JSON.
fn strip_jsonc(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    let mut in_str = false;
    while let Some(c) = chars.next() {
        if in_str {
            out.push(c);
            if c == '\\' {
                if let Some(n) = chars.next() {
                    out.push(n);
                }
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                in_str = true;
                out.push(c);
            }
            ('/', Some('/')) => {
                for n in chars.by_ref() {
                    if n == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut prev = ' ';
                for n in chars.by_ref() {
                    if prev == '*' && n == '/' {
                        break;
                    }
                    prev = n;
                }
            }
            _ => out.push(c),
        }
    }
    // Trailing commas before } or ].
    let mut clean = String::with_capacity(out.len());
    let bytes: Vec<char> = out.chars().collect();
    for (i, c) in bytes.iter().enumerate() {
        if *c == ',' {
            let next = bytes[i + 1..].iter().find(|x| !x.is_whitespace());
            if matches!(next, Some('}') | Some(']')) {
                continue;
            }
        }
        clean.push(*c);
    }
    clean
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vscode_theme_with_comments_imports() {
        let src = r##"{
            // Night
            "name": "Night", "type": "dark",
            "colors": { "editor.background": "#101418", "editor.foreground": "#d8dee9",
                        "focusBorder": "#88c0d0", /* trailing */ },
        }"##;
        let (name, t) = vscode(src).unwrap();
        assert_eq!(name.as_deref(), Some("Night"));
        assert_eq!(t.bg, color("#101418").unwrap());
        assert_eq!(t.accent, color("#88c0d0").unwrap());
    }

    #[test]
    fn a_base16_scheme_imports_and_a_missing_colour_is_named() {
        let mut src = String::from("scheme: \"Ocean\"\n");
        for i in 0..16 {
            src.push_str(&format!("base0{i:X}: \"{:02x}{:02x}{:02x}\"\n", i * 10, i * 12, i * 14));
        }
        let (name, t) = base16(&src).unwrap();
        assert_eq!(name.as_deref(), Some("Ocean"));
        assert_eq!(t.bg, color("#000000").unwrap());
        let broken = src.replace("base0D", "baseXX");
        assert!(base16(&broken).unwrap_err().contains("base0D"));
    }

    #[test]
    fn files_load_by_their_kind() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("mine.toml");
        std::fs::write(&p, include_str!("../themes/colour.toml")).unwrap();
        let t = load(&p).unwrap();
        assert_eq!(t.name, "mine");
        let bad = dir.path().join("x.txt");
        std::fs::write(&bad, "").unwrap();
        assert!(load(&bad).is_err());
    }
}
