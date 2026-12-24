//! The server of blindrelay, built from the very revision folio depends on.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::Value;

use crate::relay_common::LONG;

/// Where the tests keep what they build, next to other targets of cargo.
pub fn kept() -> &'static Path {
    Path::new(env!("CARGO_TARGET_TMPDIR"))
}

/// Runs `cmd` to its end and gives its output.
pub fn ran(cmd: &mut Command) -> String {
    let o = cmd
        .output()
        .unwrap_or_else(|e| panic!("this test needs {:?}: {e}", cmd.get_program()));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        o.status.success(),
        "{cmd:?}:\n{err}\n{}",
        String::from_utf8_lossy(&o.stdout)
    );
    String::from_utf8(o.stdout).unwrap()
}

/// One at a time, also with another run of the tests.
pub fn alone<T>(name: &str, f: impl FnOnce() -> T) -> T {
    let lock = std::fs::File::create(kept().join(format!("{name}.lock"))).unwrap();
    lock.lock().unwrap();
    f()
}

pub fn cargo() -> Command {
    let mut cmd = Command::new(env!("CARGO"));
    cmd.current_dir(env!("CARGO_MANIFEST_DIR"));
    cmd
}

/// blindrelay's source, as cargo has it for folio.
fn source() -> PathBuf {
    let all = ran(cargo().args(["metadata", "--format-version", "1", "--locked"]));
    let all: Value = serde_json::from_str(&all).unwrap();
    let packages = all["packages"].as_array().unwrap();
    let it = packages
        .iter()
        .find(|p| p["name"] == "blindrelay")
        .expect("folio depends on blindrelay");
    let manifest = Path::new(it["manifest_path"].as_str().unwrap());
    manifest.ancestors().nth(3).unwrap().to_path_buf()
}

/// The program `blindrelay`.
pub fn program() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let source = source();
        let revision = source.file_name().unwrap().to_string_lossy().into_owned();
        let target = kept().join(format!("blindrelay-{revision}"));
        let out = alone("blindrelay", || {
            let mut cmd = cargo();
            cmd.args([
                "build",
                "--locked",
                "--package",
                "blindrelay-server",
                "--message-format",
                "json",
            ]);
            cmd.arg("--manifest-path").arg(source.join("Cargo.toml"));
            ran(cmd.arg("--target-dir").arg(target))
        });
        let messages = out.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok());
        let program = messages
            .filter_map(|m| Some(PathBuf::from(m["executable"].as_str()?)))
            .next_back();
        program.expect("cargo names the program")
    })
}

/// The server while it runs.
pub struct Service {
    process: Child,
    pub port: u16,
    log: Arc<Mutex<String>>,
}

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Service {
    /// Starts it in `dir` with everything it can log, and waits until it listens.
    pub fn start(dir: &Path, args: &[&str]) -> Service {
        let mut cmd = Command::new(program());
        cmd.args(args).current_dir(dir);
        cmd.env("RUST_LOG", "trace").env("NO_COLOR", "1");
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut process = cmd.spawn().unwrap();
        let log = Arc::new(Mutex::new(String::new()));
        let (tell, told) = channel();
        let out: [Box<dyn std::io::Read + Send>; 2] = [
            Box::new(process.stdout.take().unwrap()),
            Box::new(process.stderr.take().unwrap()),
        ];
        for pipe in out {
            let (log, tell) = (log.clone(), tell.clone());
            std::thread::spawn(move || {
                for line in BufReader::new(pipe).split(b'\n').map_while(Result::ok) {
                    let line = String::from_utf8_lossy(&line);
                    if let Some((_, at)) = line.split_once("blindrelay listening on ") {
                        let _ = tell.send(at.trim().rsplit(':').next().and_then(|p| p.parse().ok()));
                    }
                    log.lock().unwrap().push_str(&format!("{line}\n"));
                }
            });
        }
        let mut service = Service { process, port: 0, log };
        let port = told.recv_timeout(LONG).ok().flatten();
        service.port = port.unwrap_or_else(|| panic!("it does not listen: {}", service.log()));
        service
    }

    pub fn log(&self) -> String {
        self.log.lock().unwrap().clone()
    }
}
