//! The page in `tests/relay_client`, made with blindrelay's npm client, and Node in the place of a
//! browser: it takes the page from the service and runs the script the service gave it.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::OnceLock;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::service::{alone, kept, ran};

pub fn client() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/relay_client")
}

/// The packages of `package-lock.json`, installed once for each lock file and outside the sources.
fn packages() -> &'static Path {
    static THERE: OnceLock<PathBuf> = OnceLock::new();
    THERE.get_or_init(|| {
        let files = ["package.json", "package-lock.json"];
        let texts = files.map(|f| std::fs::read(client().join(f)).unwrap());
        let sum = Sha256::digest(texts.concat());
        let name: String = sum[..6].iter().map(|b| format!("{b:02x}")).collect();
        let dir = kept().join(format!("relay-client-{name}"));
        alone("relay-client", || {
            let whole = dir.join("whole");
            if !whole.exists() {
                std::fs::create_dir_all(&dir).unwrap();
                files
                    .iter()
                    .zip(&texts)
                    .for_each(|(f, t)| std::fs::write(dir.join(f), t).unwrap());
                ran(Command::new("npm")
                    .args(["ci", "--no-audit", "--no-fund"])
                    .current_dir(&dir));
                std::fs::write(whole, "").unwrap();
            }
        });
        dir.join("node_modules")
    })
}

/// Puts the page into the folder `to`, ready to be served.
pub fn build(to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    std::fs::copy(client().join("page/index.html"), to.join("index.html")).unwrap();
    let mut esbuild = Command::new(packages().join(".bin/esbuild"));
    esbuild.args(["client.mjs", "--bundle", "--format=esm", "--log-level=warning"]);
    esbuild.arg(format!("--outfile={}", to.join("client.js").display()));
    ran(esbuild.env("NODE_PATH", packages()).current_dir(client()));
}

/// The page, opened.
pub struct Page {
    node: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
}

impl Drop for Page {
    fn drop(&mut self) {
        let _ = self.node.kill();
        let _ = self.node.wait();
    }
}

impl Page {
    pub fn open(url: &str) -> Page {
        let mut cmd = Command::new("node");
        cmd.arg(client().join("drive.mjs")).arg(url);
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut node = cmd.spawn().expect("this test needs node");
        let to = node.stdin.take().unwrap();
        let from = BufReader::new(node.stdout.take().unwrap());
        let mut page = Page { node, to, from };
        assert_eq!(page.hear(), json!({ "ready": true }));
        page
    }

    fn say(&mut self, what: Value) {
        writeln!(self.to, "{what}").unwrap();
    }

    fn hear(&mut self) -> Value {
        let mut line = String::new();
        self.from.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("the page broke off: {e}: {line:?}"))
    }

    /// Lets the device `device` in with a code; its secret key and its id.
    pub fn pair(&mut self, device: &str, code: &str) -> (Vec<u8>, String) {
        self.say(json!({ "command": "pair", "device": device, "code": code }));
        let got = self.hear();
        let hex = got["ok"]["secret"]
            .as_str()
            .unwrap_or_else(|| panic!("not let in: {got}"))
            .to_string();
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap();
        let secret: Vec<u8> = (0..hex.len()).step_by(2).map(byte).collect();
        assert_eq!(secret.len(), 32);
        (secret, got["ok"]["id"].as_str().unwrap().to_string())
    }

    /// Opens a session; false when nobody answers.
    pub fn connect(&mut self, device: &str) -> bool {
        self.say(json!({ "command": "open", "device": device }));
        self.hear().get("ok").is_some()
    }

    pub fn ask(&mut self, device: &str, method: &str, path: &str, body: Option<Value>) {
        let mut line = json!({ "command": "call", "device": device, "method": method, "path": path });
        if let Some(b) = body {
            line["body"] = b;
        }
        self.say(line);
    }

    /// The answer to [`Page::ask`]: status 0 when there was none.
    pub fn answer(&mut self) -> (u16, Value) {
        let mut got = self.hear();
        match got["ok"]["status"].as_u64() {
            Some(s) => (s as u16, got["ok"]["body"].take()),
            None => (0, got),
        }
    }

    pub fn call(&mut self, device: &str, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        self.ask(device, method, path, body);
        self.answer()
    }

    pub fn get(&mut self, device: &str, path: &str) -> Value {
        let (status, body) = self.call(device, "GET", path, None);
        assert_eq!(status, 200, "{path}: {body}");
        body
    }
}
