//! `folio share`: the person's devices and their documents (SPEC §10). The window's controls do
//! the same to the same files.

use std::path::Path;

use serde_json::json;

use crate::cli::ShareAction;
use crate::host::catalog::local_time;
use crate::host::share::Share;
use crate::host::share::helper::PATIENCE;
use crate::host::share::overview::{Admitted, Overview, Running};
use crate::host::{self, DocFile, Home, HostError, Me, Result};
use crate::relay::{helper, qr};

pub fn run(action: &ShareAction) -> Result<i32> {
    // An agent the person called answers their questions; whom they let in is theirs to say.
    if Me::from_env().called() {
        return Err(HostError::Refused("only the person shares a document".into()));
    }
    let share = Share::of(&Home::from_env()?);
    let now = host::now();
    match action {
        ShareAction::Address { address: None } => match share.state()?.address {
            Some(a) => println!("{a}"),
            None => {
                return Err(HostError::NotFound(
                    "no service yet: `folio share address ADDRESS`".into(),
                ));
            }
        },
        ShareAction::Address { address: Some(a) } => {
            share.set_address(a, now)?;
        }
        ShareAction::On { file } => {
            share.enable(&document(&share, file, true)?, now)?;
            println!("shared; `folio share invite {}` lets a device in", file.display());
        }
        ShareAction::Invite { file, json } => invite(&share, &document(&share, file, true)?, *json, now)?,
        ShareAction::Cancel { invitation } => {
            if !share.cancel(invitation, now)? {
                return Err(HostError::NotFound(format!("no open invitation {invitation}")));
            }
            println!("cancelled {invitation}");
        }
        ShareAction::Devices { json } => devices(&share.overview(now)?, *json),
        ShareAction::Revoke { device } => {
            let Some(change) = share.revoke(device, now)? else {
                return Err(HostError::NotFound(format!("no device {device}")));
            };
            follow(&share, change)?;
            println!("revoked {device}");
        }
        ShareAction::Off { all: true, .. } => follow(&share, share.disable_all(now)?)?,
        ShareAction::Off { file, .. } => {
            let file = file
                .as_deref()
                .ok_or_else(|| HostError::Usage("give FILE or --all".into()))?;
            follow(&share, share.disable(&document(&share, file, false)?, now)?)?;
        }
        ShareAction::Status { json } => status(&share.overview(now)?, *json),
        ShareAction::Stop => share.stop(now, PATIENCE)?,
        ShareAction::Helper => helper::run(&share)?,
    }
    Ok(0)
}

/// A document to share must read; one to stop sharing may be gone.
fn document(share: &Share, file: &Path, reads: bool) -> Result<DocFile> {
    if reads {
        host::read(file)?;
    }
    share.home().doc(file)
}

/// The right is gone already; this waits until the live sessions are over too.
fn follow(share: &Share, change: u64) -> Result<()> {
    if !share.followed(change, PATIENCE)? {
        eprintln!("folio: the access is off; the helper is slow to end the open sessions");
    }
    Ok(())
}

fn invite(share: &Share, doc: &DocFile, json: bool, now: i64) -> Result<()> {
    let i = share.invite(doc, now)?;
    if json {
        println!("{}", json!({ "id": i.id, "code": i.code, "expires": i.expires }));
        return Ok(());
    }
    if let Some(m) = qr::modules(&i.code) {
        print!("{}", qr::terminal(&m));
    }
    println!("{}", i.code);
    println!(
        "for one device, until {}; whoever has it can open the document",
        local_time(i.expires)
    );
    println!("`folio share cancel {}` makes it void", i.id);
    Ok(())
}

fn word(r: Running) -> &'static str {
    match r {
        Running::Stopped => "stopped",
        Running::Starting => "starting",
        Running::Connecting => "connecting",
        Running::Connected => "connected",
        Running::Lost => "connection lost, trying again",
    }
}

fn print(v: &impl serde::Serialize) {
    println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
}

fn device(d: &Admitted) -> String {
    let state = match (d.documents.is_empty(), d.connected) {
        (true, _) => "no access",
        (_, true) => "connected",
        _ => "away",
    };
    let at = local_time(d.admitted);
    let mut out = format!("{}  {state}  {at}  {} ({})", d.id, d.name, d.kind);
    for p in &d.documents {
        out.push_str(&format!("\n  {}", p.display()));
    }
    out
}

fn devices(o: &Overview, json: bool) {
    if json {
        return print(&o.devices);
    }
    o.devices.iter().for_each(|d| println!("{}", device(d)));
    if o.devices.is_empty() {
        eprintln!("folio: no device was ever let in");
    }
}

fn status(o: &Overview, json: bool) {
    if json {
        return print(o);
    }
    println!("service {}", o.address.as_deref().unwrap_or("-"));
    println!("helper {}", word(o.helper));
    if let Some(p) = &o.problem {
        println!("problem {p}");
    }
    for d in &o.documents {
        let there = if d.there { "" } else { "  (the file is not there)" };
        println!("document {}{there}  devices {}", d.path.display(), d.devices.len());
        for i in &d.invitations {
            println!("  invitation {} until {}", i.id, local_time(i.expires));
        }
    }
    if o.documents.is_empty() {
        println!("nothing is shared");
    }
}
