use super::*;
use crate::download_path::reserve_unique_path;

#[test]
fn download_filename_sanitization_rules() {
    assert_eq!(sanitize_download_filename("normal.pdf"), "normal.pdf");
    assert_eq!(sanitize_download_filename("../../etc/passwd"), "passwd");
    assert_eq!(sanitize_download_filename("..\\..\\boot.ini"), "boot.ini");
    assert_eq!(sanitize_download_filename(".hidden"), "hidden");
    assert_eq!(sanitize_download_filename("   "), "download");
    assert_eq!(sanitize_download_filename("\x00bad\x1fname"), "badname");
    assert_eq!(
        sanitize_download_filename("invoice\u{202E}fdp.exe"),
        "invoicefdp.exe"
    );
    assert_eq!(
        sanitize_download_filename("\u{2066}a\u{200F}b\u{061C}\u{2069}.txt"),
        "ab.txt"
    );
}

#[test]
fn reserve_unique_path_uses_o_excl_and_skips_symlinks() {
    let d = std::env::temp_dir().join(format!("test-uniq-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    assert_eq!(reserve_unique_path(&d, "a.txt").unwrap(), d.join("a.txt"));
    assert_eq!(
        reserve_unique_path(&d, "a.txt").unwrap(),
        d.join("a (1).txt")
    );
    assert_eq!(
        reserve_unique_path(&d, "a.txt").unwrap(),
        d.join("a (2).txt")
    );
    assert_eq!(reserve_unique_path(&d, "noext").unwrap(), d.join("noext"));
    assert_eq!(
        reserve_unique_path(&d, "noext").unwrap(),
        d.join("noext (1)")
    );
    assert_eq!(
        reserve_unique_path(&d, "x.tar.gz").unwrap(),
        d.join("x.tar.gz")
    );
    assert_eq!(
        reserve_unique_path(&d, "x.tar.gz").unwrap(),
        d.join("x.tar (1).gz")
    );
    let sym = d.join("link.txt");
    std::os::unix::fs::symlink(d.join("nonexistent-target"), &sym).unwrap();
    assert_eq!(
        reserve_unique_path(&d, "link.txt").unwrap(),
        d.join("link (1).txt")
    );
    assert!(!d.join("nonexistent-target").exists());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn download_dir_resolution_never_falls_back_to_tmp() {
    let temp = std::env::temp_dir().join(format!("test-dl-{}", std::process::id()));
    let resolved = resolve_download_dir(Some(temp.to_str().unwrap()));
    assert_eq!(resolved, temp);
    let _ = std::fs::remove_dir_all(&temp);
    let no_cfg = resolve_download_dir(None);
    assert_ne!(no_cfg, PathBuf::from("/tmp"));
}

#[test]
fn prompt_policy_gates_page_downloads() {
    assert!(needs_confirm_prompt(true));
    assert!(!needs_confirm_prompt(false));
}
