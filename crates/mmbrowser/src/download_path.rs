// Where a download is written.
use std::fs::OpenOptions;
use std::io;
use std::path::{Path, PathBuf};

use webkit2gtk::DownloadExt;

const MAX_UNIQUE_ATTEMPTS: usize = 10_000;

/// Atomically reserve "name", "stem (1).ext", ... with O_CREAT | O_EXCL so symlinks
/// and concurrent downloads cannot hijack the destination.
pub(crate) fn reserve_unique_path(dir: &Path, name: &str) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    for n in 0..=MAX_UNIQUE_ATTEMPTS {
        let candidate = if n == 0 {
            dir.join(name)
        } else {
            dir.join(format!("{stem} ({n}){ext}"))
        };
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(_) => return Ok(candidate),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free download filename",
    ))
}

/// Where a download goes, as the user decided.
pub(crate) enum Target {
    /// This name, or the next free one.
    Free(PathBuf),
    /// Exactly this file; the file dialog asked about replacing it.
    Exact(PathBuf),
}

/// Starts writing. The flag is true when the file did not exist before.
pub(crate) fn start(d: &webkit2gtk::Download, to: Target) -> io::Result<(PathBuf, bool)> {
    let (path, new) = match to {
        Target::Free(p) => {
            let dir = p.parent().unwrap_or(Path::new("/"));
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            (reserve_unique_path(dir, &name)?, true)
        }
        Target::Exact(p) => {
            let new = !p.exists();
            (p, new)
        }
    };
    d.set_allow_overwrite(true);
    d.set_destination(&path.to_string_lossy());
    Ok((path, new))
}
