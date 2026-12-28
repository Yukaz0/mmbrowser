// Renews the block lists in the background, with the scripts that install.sh puts in lib/mmbrowser.
// The next start compiles the new rules (engine::cache_is_stale).
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::rules_json_path;

const FRESH: Duration = Duration::from_secs(4 * 24 * 60 * 60);

/// A copy run from the build folder has no script beside it and renews nothing.
fn script() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let file = exe.parent()?.join("../lib/mmbrowser/fetch-filters.sh");
    file.is_file().then_some(file)
}

/// True when the rules are missing, old, or from before the installed script: an update can
/// change how the lists are converted.
fn is_due(rules: &Path, script: &Path) -> bool {
    let date = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
    let Some(made) = date(rules) else { return true };
    let fresh = made.elapsed().is_ok_and(|age| age < FRESH);
    !fresh || date(script).is_some_and(|installed| installed > made)
}

pub fn start() {
    let Some(script) = script() else { return };
    let rules = rules_json_path();
    std::thread::spawn(move || {
        // Not at once: the first pages come first.
        std::thread::sleep(Duration::from_secs(20));
        loop {
            if is_due(&rules, &script) {
                match crate::update::run(Command::new("bash").arg(&script).arg(&rules)) {
                    Ok(_) => eprintln!("[adblock] new lists; they are used from the next start"),
                    Err(e) => eprintln!("[adblock] lists not renewed: {e}"),
                }
            }
            // Also the wait after a failure.
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn lists_are_due_when_missing_old_or_older_than_the_script() {
        let dir = std::env::temp_dir().join(format!("mmb-refresh-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (rules, script) = (dir.join("rules"), dir.join("script"));
        let day = Duration::from_secs(24 * 60 * 60);
        let aged = |p: &Path, age: Duration| {
            let f = std::fs::File::create(p).unwrap();
            f.set_modified(SystemTime::now() - age).unwrap();
        };
        aged(&script, 30 * day);
        assert!(is_due(&rules, &script));
        aged(&rules, 3 * day);
        assert!(!is_due(&rules, &script));
        aged(&rules, 5 * day);
        assert!(is_due(&rules, &script));
        aged(&rules, 3 * day);
        aged(&script, 2 * day);
        assert!(is_due(&rules, &script));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
