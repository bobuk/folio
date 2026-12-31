//! A watch in front of the service: it passes everything on and keeps it, so a test can look at
//! what the service was sent and what it sent.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// One way of one connection, as it was sent.
type Bytes = Arc<Mutex<Vec<u8>>>;

/// How many times something went by, and who waits for the next time.
type News = Arc<(Mutex<usize>, Condvar)>;

pub struct Wire {
    pub port: u16,
    ways: Arc<Mutex<Vec<Bytes>>>,
    news: News,
}

impl Wire {
    /// Listens on a port of its own and passes on to `port`.
    pub fn before(port: u16) -> Wire {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let wire = Wire {
            port: listener.local_addr().unwrap().port(),
            ways: Arc::default(),
            news: News::default(),
        };
        let (ways, news) = (wire.ways.clone(), wire.news.clone());
        std::thread::spawn(move || {
            for client in listener.incoming().map_while(Result::ok) {
                let Ok(service) = TcpStream::connect(("127.0.0.1", port)) else {
                    continue;
                };
                let back = (service.try_clone().unwrap(), client.try_clone().unwrap());
                for (from, to) in [(client, service), back] {
                    let kept = Bytes::default();
                    ways.lock().unwrap().push(kept.clone());
                    let news = news.clone();
                    std::thread::spawn(move || pass(from, to, &kept, &news));
                }
            }
        });
        wire
    }

    /// All that went by, as it was sent, and again with the frames of the WebSockets opened.
    pub fn seen(&self) -> Seen {
        // The list is free while they are read, so a new connection does not wait for that.
        let ways = self.ways.lock().unwrap().clone();
        let mut seen = Seen::default();
        for way in &ways {
            seen.add(&way.lock().unwrap());
        }
        seen
    }

    /// Waits until `is` holds of what went by; false: not in `limit`. It looks only when something new
    /// went by: a loop over `seen` keeps the locks to itself, and what it waits for cannot come through.
    pub fn sees(&self, limit: Duration, is: impl Fn(&Seen) -> bool) -> bool {
        let begun = Instant::now();
        let (count, more) = &*self.news;
        loop {
            let before = *count.lock().unwrap();
            if is(&self.seen()) {
                return true;
            }
            let left = limit.saturating_sub(begun.elapsed());
            if left.is_zero() {
                return false;
            }
            let now = count.lock().unwrap();
            drop(more.wait_timeout_while(now, left, |n| *n == before).unwrap());
        }
    }
}

fn pass(mut from: TcpStream, mut to: TcpStream, kept: &Bytes, (count, more): &(Mutex<usize>, Condvar)) {
    let mut buffer = [0; 16 * 1024];
    while let Ok(n @ 1..) = from.read(&mut buffer) {
        // Kept first: what somebody has already got is always seen.
        kept.lock().unwrap().extend_from_slice(&buffer[..n]);
        *count.lock().unwrap() += 1;
        more.notify_all();
        if to.write_all(&buffer[..n]).is_err() {
            break;
        }
    }
    let _ = to.shutdown(Shutdown::Write);
}

#[derive(Default)]
pub struct Seen {
    pub bytes: Vec<u8>,
    /// Frames with data.
    pub frames: usize,
}

impl Seen {
    pub fn add(&mut self, way: &[u8]) {
        self.bytes.extend_from_slice(way);
        self.bytes.push(b'\n');
        let Some(end) = way.windows(4).position(|w| w == b"\r\n\r\n") else {
            return;
        };
        let head = String::from_utf8_lossy(&way[..end]).to_lowercase();
        if !head.contains("upgrade: websocket") {
            return;
        }
        let mut rest = &way[end + 4..];
        while let Some((frame, next)) = frame(rest) {
            self.frames += usize::from(!frame.is_empty());
            self.bytes.extend_from_slice(&frame);
            rest = next;
        }
        self.bytes.push(b'\n');
    }

    /// The first line of each GET.
    pub fn asked(&self) -> Vec<String> {
        let all = self.bytes.split(|b| *b == b'\n').filter(|l| l.starts_with(b"GET "));
        all.map(|l| String::from_utf8_lossy(l).trim_end().to_string()).collect()
    }

    /// How many times the file at `path` was asked for. A browser that was given a proxy and leaves it
    /// out may still ask as it asks a proxy, with the whole address, and the service answers that too.
    /// So WebKit on GitHub's Mac seemed never to ask for its worker, while its own log had five installs.
    pub fn asked_for(&self, path: &str) -> usize {
        let file = |line: &String| {
            let address = line.split(' ').nth(1)?;
            let whole = address.strip_prefix("http://");
            Some(
                whole
                    .map_or(address, |a| a.find('/').map_or("/", |at| &a[at..]))
                    .to_string(),
            )
        };
        self.asked().iter().filter(|l| file(l).as_deref() == Some(path)).count()
    }

    /// Whether `what` is there: as it is, in hex, or in base64 beginning at any bit of it.
    pub fn has(&self, what: &[u8]) -> bool {
        assert!(what.len() >= 8, "too short to look for");
        let hex: String = what.iter().map(|b| format!("{b:02x}")).collect();
        let mut forms = vec![what.to_vec(), hex.to_uppercase().into_bytes(), hex.into_bytes()];
        for before in 0..3 {
            let code = base64(before, what);
            forms.push(code.replace('+', "-").replace('/', "_").into_bytes());
            forms.push(code.into_bytes());
        }
        forms.iter().any(|f| self.bytes.windows(f.len()).any(|w| w == f))
    }
}

/// The payload of the first frame with its mask taken off, and what follows it. `None` when the
/// frame did not go through whole.
fn frame(b: &[u8]) -> Option<(Vec<u8>, &[u8])> {
    let (head, b) = b.split_at_checked(2)?;
    assert_eq!(head[0] & 0x70, 0, "a frame with an extension: the watch cannot open it");
    let long = match head[1] & 0x7f {
        126 => 2,
        127 => 8,
        _ => 0,
    };
    let (size, b) = b.split_at_checked(long)?;
    let size = match long {
        0 => (head[1] & 0x7f) as usize,
        _ => size.iter().fold(0, |n, b| n << 8 | *b as usize),
    };
    let (mask, b) = b.split_at_checked(if head[1] & 0x80 != 0 { 4 } else { 0 })?;
    let (load, b) = b.split_at_checked(size)?;
    let open = |(i, byte): (usize, &u8)| byte ^ mask.get(i % 4).unwrap_or(&0);
    Some((load.iter().enumerate().map(open).collect(), b))
}

/// The characters of base64 that `what` alone decides, when `before` other bytes stand before it.
fn base64(before: usize, what: &[u8]) -> String {
    let bits = [&vec![0; before], what].concat();
    let six = |i: usize| {
        let bit = |n: usize| bits.get(n / 8).map_or(0, |b| b >> (7 - n % 8) & 1) as usize;
        (0..6).fold(0, |v, k| v << 1 | bit(i * 6 + k))
    };
    let whole = (before * 8).div_ceil(6)..bits.len() * 8 / 6;
    whole.map(|i| LETTERS[six(i)] as char).collect()
}

/// Without this the other cases could pass with a watch that sees nothing.
pub fn it_finds_what_is_open() {
    let head = b"GET /v1/device/x HTTP/1.1\r\nUpgrade: websocket\r\n\r\n";
    let masked = |text: &[u8]| {
        let mask = [7, 99, 200, 31];
        let load: Vec<u8> = text.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]).collect();
        [&[0x82, 0xfe], &(load.len() as u16).to_be_bytes()[..], &mask, &load].concat()
    };
    let long = "-".repeat(200);
    let sent = |text: &str| {
        let mut seen = Seen::default();
        seen.add(
            &[
                &head[..],
                &masked(long.as_bytes()),
                &masked(format!("{text}{long}").as_bytes()),
            ]
            .concat(),
        );
        assert_eq!(seen.frames, 2);
        seen
    };
    let word = b"sentinel-word";
    assert!(sent("a sentinel-word here").has(word), "in a masked frame");
    assert!(!sent("another word here").has(word));
    assert!(sent("73656e74696e656c2d776f7264").has(word), "in hex");
    // `printf 'sentinel-word' | base64`, then with `x` and `xy` before it.
    for code in ["c2VudGluZWwtd29yZA==", "eHNlbnRpbmVsLXdvcmQ=", "eHlzZW50aW5lbC13b3Jk"] {
        assert!(sent(code).has(word), "in base64: {code}");
    }
    let mut open = Seen::default();
    open.add(b"GET /?q=sentinel-word HTTP/1.1\r\n\r\n");
    assert!(open.has(word), "in a plain request");
    let mut asked = Seen::default();
    asked.add(b"GET /sw.js HTTP/1.1\r\nHost: a\r\n\r\nGET http://127.0.0.1:1/sw.js HTTP/1.1\r\n\r\n");
    asked.add(b"GET /sw.json HTTP/1.1\r\nReferer: http://127.0.0.1:1/sw.js \r\n\r\n");
    assert_eq!(
        asked.asked_for("/sw.js"),
        2,
        "with its path, and with the whole address"
    );
}
