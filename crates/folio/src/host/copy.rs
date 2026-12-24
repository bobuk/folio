//! A clean copy in a new file (`folio export`, and the window): folio-core makes the text, this
//! writes it where nothing is yet. The document and what is kept about it are only read.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use folio_core::markdown::{Include, clean_copy};

use super::{HostError, Result, home, read, store, writable};

/// A name for a clean copy beside `file` that nothing has yet: `plan.clean.md`, `plan.clean-2.md`.
pub fn free_name(file: &Path) -> PathBuf {
    let name = |p: Option<&OsStr>| p.unwrap_or_default().to_string_lossy().into_owned();
    let (stem, ext) = (name(file.file_stem()), name(file.extension()));
    let ext = if ext.is_empty() { "md".to_string() } else { ext };
    let names = (1u32..).map(|n| match n {
        1 => file.with_file_name(format!("{stem}.clean.{ext}")),
        n => file.with_file_name(format!("{stem}.clean-{n}.{ext}")),
    });
    let mut free = names.filter(|p| p.symlink_metadata().is_err());
    free.next().expect("the numbers do not end")
}

/// Writes the clean copy of `file` to `output`, a path where nothing is; returns its full path.
pub fn export(file: &Path, output: &Path, with: Include) -> Result<PathBuf> {
    let p = writable(file, read(file)?)?;
    let text = clean_copy(&p, with);
    let taken = |why: &str| HostError::Refused(format!("{} {why}; nothing is written", output.display()));
    let to = std::path::absolute(output)?;
    if to.file_name().is_none() {
        return Err(taken("is not a file name"));
    }
    if home::normalize(output)? == home::normalize(file)? {
        return Err(taken("is the document itself"));
    }
    // Also a link that leads nowhere: a write must not go where it points.
    if to.symlink_metadata().is_ok() {
        return Err(taken("is there already"));
    }
    if !to.parent().is_some_and(Path::is_dir) {
        return Err(taken("is in a folder that does not exist"));
    }
    match store::write_new(&to, &text) {
        Ok(true) => Ok(to),
        Ok(false) => Err(taken("is there already")),
        Err(e) => Err(HostError::Io(io::Error::new(
            e.kind(),
            format!("the copy is not saved: {} cannot be written: {e}", output.display()),
        ))),
    }
}
