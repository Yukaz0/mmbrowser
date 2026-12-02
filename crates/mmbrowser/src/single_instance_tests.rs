use super::*;

fn v(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

#[test]
fn only_bare_or_single_url_forwards() {
    assert_eq!(normal_launch_url(&v(&["m"])), Some(String::new()));
    assert_eq!(normal_launch_url(&v(&["m", "a.com"])), Some("a.com".into()));
    assert_eq!(normal_launch_url(&v(&["m", "--tab-list"])), None);
    assert_eq!(normal_launch_url(&v(&["m", "--lab-x", "u"])), None);
    assert_eq!(normal_launch_url(&v(&["m", "a", "b"])), None);
}

#[test]
fn peer_uid_matches_current_user_and_umask_binds_private() {
    let dir = std::env::temp_dir().join(format!("mmb-sock-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ensure_private_dir(&dir));
    let path = dir.join("test.sock");
    let listener = {
        let _g = UmaskGuard::set(0o077);
        UnixListener::bind(&path).unwrap()
    };
    let mode = std::fs::symlink_metadata(&path).unwrap().mode() & 0o777;
    assert_eq!(mode & 0o077, 0);
    let _client = UnixStream::connect(&path).unwrap();
    let (server, _) = listener.accept().unwrap();
    assert_eq!(peer_uid(&server), Some(my_uid()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn private_dir_rejects_symlink() {
    let base = std::env::temp_dir().join(format!("mmb-sym-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("real")).unwrap();
    let link = base.join("link");
    std::os::unix::fs::symlink(base.join("real"), &link).unwrap();
    assert!(!ensure_private_dir(&link));
    let _ = std::fs::remove_dir_all(&base);
}
