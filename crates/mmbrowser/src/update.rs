// 10.33 Automatic update from the GitHub releases, shared by the Linux and Windows builds (D15).
//
// Once a day: read the newest version number, download its package, compare the checksum, install.
// The running browser is not disturbed; the new version is used from the next start.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub(crate) const KEY: &str = "auto_update";
const RELEASES: &str = "https://github.com/Yukaz0/mmbrowser/releases";
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
#[cfg(windows)]
const PACKAGE: &str = "mmbrowser-windows-x64.zip";
#[cfg(not(windows))]
const PACKAGE: &str = "mmbrowser-linux-x64.tar.gz";

static ON: AtomicBool = AtomicBool::new(false);
static INSTALLED: OnceLock<String> = OnceLock::new();

/// The stored setting; on unless the user turned it off.
pub(crate) fn enabled(stored: Option<&str>) -> bool {
    stored != Some("0")
}

/// The Settings switch. It takes effect within a minute, without a restart.
pub(crate) fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// The version that is installed and waits for a restart.
pub(crate) fn waiting() -> Option<&'static str> {
    INSTALLED.get().map(String::as_str)
}

/// Starts the daily check. Does nothing for a copy that was not put there by the installer.
pub(crate) fn start(on: bool) {
    set(on);
    let Some(target) = install_dir() else { return };
    clean(&target);
    std::thread::spawn(move || {
        let mut last: Option<Instant> = None;
        while waiting().is_none() {
            // Not at once: the first pages come first.
            std::thread::sleep(Duration::from_secs(if last.is_none() { 15 } else { 60 }));
            if !ON.load(Ordering::Relaxed) || last.is_some_and(|t| t.elapsed() < DAY) {
                continue;
            }
            last = Some(Instant::now());
            match update(&target) {
                Ok(Some(v)) => {
                    eprintln!("[update] {v} installed; it is used from the next start");
                    let _ = INSTALLED.set(v);
                }
                Ok(None) => {}
                Err(e) => eprintln!("[update] {e}"),
            }
        }
    });
}

/// `1.2.3` or `v1.2.3` as numbers. Anything else is refused, so it is safe in a path or address.
fn version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
    let v = [(); 3].map(|()| parts.next().and_then(|p| p.parse().ok()));
    match (v, parts.next()) {
        ([Some(a), Some(b), Some(c)], None) => Some([a, b, c]),
        _ => None,
    }
}

/// The checksum of `file` in the output format of sha256sum.
fn listed_sum<'a>(sums: &'a str, file: &str) -> Option<&'a str> {
    sums.lines()
        .filter_map(|l| l.split_once(char::is_whitespace))
        .find(|(_, name)| name.trim_start().trim_start_matches('*') == file)
        .map(|(sum, _)| sum)
}

fn update(target: &Path) -> Result<Option<String>, String> {
    // MMB_UPDATE_URL replaces the address for tests, as MMB_URL does in install.sh.
    let own = std::env::var("MMB_UPDATE_URL").ok();
    let (base, protocols) = match &own {
        Some(u) => (u.as_str(), "=http,https"),
        None => (RELEASES, "=https"),
    };
    let curl = |args: &[&str]| {
        let common = ["-sSfL", "--proto", protocols, "--connect-timeout", "20"];
        run(tool("curl")
            .args(common)
            .args(["--max-time", "900"])
            .args(args))
    };

    // releases/latest redirects to releases/tag/v1.2.3.
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let latest = format!("{base}/latest");
    let at = curl(&["-I", "-o", null, "-w", "%{url_effective}", &latest])?;
    let newest = at
        .rsplit('/')
        .next()
        .and_then(version)
        .ok_or_else(|| format!("no version number in {at}"))?;
    if Some(newest) <= version(env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    let name = newest.map(|n| n.to_string()).join(".");

    let work = dirs::data_local_dir()
        .ok_or("no data folder")?
        .join("mmbrowser")
        .join("update");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let done = (|| {
        let from = format!("{base}/download/v{name}");
        let file = work.join(PACKAGE);
        let sums = curl(&[&format!("{from}/SHA256SUMS")])?;
        curl(&["-o", &file.to_string_lossy(), &format!("{from}/{PACKAGE}")])?;
        let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
        let sum = sha256(&bytes).ok_or("cannot compute the checksum")?;
        if listed_sum(&sums, PACKAGE) != Some(sum.as_str()) {
            return Err(format!("{PACKAGE} {name}: wrong checksum, not installed"));
        }
        run(tool("tar").arg("-xf").arg(&file).arg("-C").arg(&work))?;
        // Turned off during the download: leave everything as it was.
        if !ON.load(Ordering::Relaxed) {
            return Ok(None);
        }
        install(&work.join("mmbrowser"), target)?;
        Ok(Some(name))
    })();
    let _ = std::fs::remove_dir_all(&work);
    done
}

pub(crate) fn run(c: &mut Command) -> Result<String, String> {
    let name = c.get_program().to_string_lossy().into_owned();
    let out = c.output().map_err(|e| format!("{name}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        let why = String::from_utf8_lossy(&out.stderr);
        Err(format!("{name}: {}", why.trim()))
    }
}

/// Linux: only the copy install.sh made in the home folder; packages and builds are left alone.
#[cfg(not(windows))]
fn install_dir() -> Option<PathBuf> {
    let prefix = PathBuf::from(std::env::var_os("HOME")?).join(".local");
    let own = prefix.join("bin/mmbrowser").canonicalize().ok()?;
    (std::env::current_exe().ok()?.canonicalize().ok()? == own).then_some(prefix)
}

#[cfg(not(windows))]
fn clean(_: &Path) {}

#[cfg(not(windows))]
pub(crate) fn tool(name: &str) -> Command {
    Command::new(name)
}

#[cfg(not(windows))]
pub(crate) fn sha256(bytes: &[u8]) -> Option<String> {
    use gtk::glib::{Checksum, ChecksumType};
    let mut c = Checksum::new(ChecksumType::Sha256)?;
    c.update(bytes);
    c.string()
}

#[cfg(not(windows))]
fn install(new: &Path, prefix: &Path) -> Result<(), String> {
    // A release built for newer system libraries does not start here; then the old one stays.
    run(Command::new(new.join("crates/mmbrowser/target/release/mmbrowser")).arg("--version"))?;
    run(Command::new("bash")
        .arg(new.join("scripts/install.sh"))
        .arg("--no-build")
        .arg("--prefix")
        .arg(prefix))
    .map(drop)
}

#[cfg(windows)]
const FILES: [&str; 2] = ["WebView2Loader.dll", "mmbrowser.exe"];

/// Windows: only the folder install.ps1 uses; a copy unpacked by hand is left alone.
#[cfg(windows)]
fn install_dir() -> Option<PathBuf> {
    let own = dirs::data_local_dir()?.join("Programs").join("mmbrowser");
    let exe = std::env::current_exe().ok()?;
    (exe.parent()?.canonicalize().ok()? == own.canonicalize().ok()?).then_some(own)
}

/// Removes what the last update replaced; the files were in use then.
#[cfg(windows)]
fn clean(dir: &Path) {
    for f in FILES {
        let _ = std::fs::remove_file(dir.join(format!("{f}.old")));
    }
}

/// curl and tar are part of Windows 10 and later. The full path keeps a planted copy out.
#[cfg(windows)]
pub(crate) fn tool(name: &str) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let mut c = Command::new(
        Path::new(&root)
            .join("System32")
            .join(format!("{name}.exe")),
    );
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

#[cfg(windows)]
pub(crate) fn sha256(bytes: &[u8]) -> Option<String> {
    use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
    let mut out = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut out) }
        .ok()
        .ok()?;
    Some(out.iter().map(|b| format!("{b:02x}")).collect())
}

/// Windows lets a program in use be renamed, not overwritten.
#[cfg(windows)]
fn install(new: &Path, dir: &Path) -> Result<(), String> {
    let at = |f: &str, end: &str| dir.join(format!("{f}{end}"));
    let text = |e: std::io::Error| format!("cannot replace the program files: {e}");
    // Everything that can fail for lack of space happens before the first rename.
    for f in FILES {
        std::fs::copy(new.join(f), at(f, ".new")).map_err(text)?;
    }
    let swap = || {
        for f in FILES {
            std::fs::rename(dir.join(f), at(f, ".old"))?;
            std::fs::rename(at(f, ".new"), dir.join(f))?;
        }
        Ok(())
    };
    swap().map_err(|e| {
        for f in FILES {
            if at(f, ".old").exists() {
                let _ = std::fs::rename(at(f, ".old"), dir.join(f));
            }
            let _ = std::fs::remove_file(at(f, ".new"));
        }
        text(e)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers_and_refuse_anything_else() {
        assert!(version("v0.10.0") > version("0.9.9"));
        assert_eq!(version("v1.2.3"), Some([1, 2, 3]));
        for bad in ["latest", "1.2", "1.2.3.4", "1.2.3-rc1", "../1.2.3", ""] {
            assert_eq!(version(bad), None, "{bad}");
        }
        assert!(version(env!("CARGO_PKG_VERSION")).is_some());
    }

    #[test]
    fn checksums_are_found_by_exact_file_name() {
        let sums = "aa  other.zip\nbb  mmbrowser.zip\ncc *star.zip\n";
        assert_eq!(listed_sum(sums, "mmbrowser.zip"), Some("bb"));
        assert_eq!(listed_sum(sums, "star.zip"), Some("cc"));
        assert_eq!(listed_sum(sums, "browser.zip"), None);
        assert_eq!(
            sha256(b"abc").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
    }

    #[test]
    fn on_unless_turned_off() {
        assert!(enabled(None) && enabled(Some("1")) && !enabled(Some("0")));
    }
}
