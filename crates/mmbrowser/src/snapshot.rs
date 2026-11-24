use crate::capture::with_timeout;
use gtk::prelude::*;
use std::path::Path;
use std::time::Duration;
use webkit2gtk::{SnapshotOptions, SnapshotRegion, WebViewExt};

pub(crate) fn is_safe_snapshot_path(snap_dir: &Path, expected_id: i64, path: &Path) -> bool {
    let expected_filename = format!("{expected_id}.png");
    if path.file_name().and_then(|f| f.to_str()) != Some(&expected_filename) {
        return false;
    }
    let parent = match path.parent() {
        Some(p) => p,
        None => return false,
    };
    let Ok(canonical_snap_dir) = std::fs::canonicalize(snap_dir) else {
        return parent == snap_dir;
    };
    let Ok(canonical_parent) = std::fs::canonicalize(parent) else {
        return parent == snap_dir || parent == canonical_snap_dir;
    };
    canonical_parent == canonical_snap_dir
}

/// Snapshot the visible region -> PNG bytes, 2s timeout.
pub(crate) async fn capture_snapshot(view: &webkit2gtk::WebView) -> Option<Vec<u8>> {
    let fut = view.snapshot_future(SnapshotRegion::Visible, SnapshotOptions::NONE);
    let res = with_timeout(fut, Duration::from_secs(2)).await;
    let surface = res?.ok()?;
    let mut png: Vec<u8> = Vec::new();
    surface.write_to_png(&mut png).ok()?;
    Some(png)
}

pub(crate) fn write_png(path: &Path, png: &[u8]) {
    if png.is_empty() {
        return;
    }
    if let Err(e) = std::fs::write(path, png) {
        eprintln!("[suspend] snapshot write failed: {e:?}");
    }
}

pub(crate) fn snapshot_pane(path: &Path) -> gtk::Widget {
    use gtk::{Image, Label, Orientation};
    let v = gtk::Box::new(Orientation::Vertical, 6);
    let hint = if path.exists() {
        let img = Image::from_file(path);
        img.set_vexpand(true);
        img.set_hexpand(true);
        v.pack_start(&img, true, true, 0);
        Label::new(Some("suspended — this tab is not using any RAM"))
    } else {
        // 7.7: never-loaded startup tab (or a restore whose snapshot is gone).
        Label::new(Some(
            "not loaded yet — click this tab to open it (uses no RAM)",
        ))
    };
    hint.style_context().add_class("suspend-hint");
    v.pack_start(&hint, false, false, 0);
    v.show_all();
    v.upcast::<gtk::Widget>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_snapshot_path_eligibility() {
        let snap_dir = std::path::Path::new("/tmp/mmbrowser/snapshots");
        let safe = snap_dir.join("42.png");
        assert!(is_safe_snapshot_path(snap_dir, 42, &safe));

        let wrong_id = snap_dir.join("43.png");
        assert!(!is_safe_snapshot_path(snap_dir, 42, &wrong_id));

        let etc = std::path::Path::new("/etc/passwd");
        assert!(!is_safe_snapshot_path(snap_dir, 42, etc));

        let traversal = snap_dir.join("../passwd");
        assert!(!is_safe_snapshot_path(snap_dir, 42, &traversal));
    }

    #[test]
    fn tampered_database_path_not_deleted() {
        let snap_dir = std::env::temp_dir().join(format!("mmb-snap-test-{}", std::process::id()));
        std::fs::create_dir_all(&snap_dir).unwrap();
        let sensitive = std::env::temp_dir().join("mmb-test-passwd.txt");
        std::fs::write(&sensitive, "secret").unwrap();

        let tampered = sensitive.clone();
        assert!(!is_safe_snapshot_path(&snap_dir, 1, &tampered));

        assert!(sensitive.exists());
        let content = std::fs::read_to_string(&sensitive).unwrap();
        assert_eq!(content, "secret");

        std::fs::remove_file(&sensitive).ok();
        std::fs::remove_dir_all(&snap_dir).ok();
    }

    #[test]
    fn missing_snapshot_file_handled_gracefully() {
        let snap_dir = std::env::temp_dir().join(format!("mmb-snap-test2-{}", std::process::id()));
        std::fs::create_dir_all(&snap_dir).unwrap();
        let target = snap_dir.join("99.png");
        if target.exists() {
            std::fs::remove_file(&target).unwrap();
        }
        assert!(is_safe_snapshot_path(&snap_dir, 99, &target));
        let res = std::fs::remove_file(&target);
        assert!(res.is_err());
        assert_eq!(res.unwrap_err().kind(), std::io::ErrorKind::NotFound);
        std::fs::remove_dir_all(&snap_dir).ok();
    }
}
