// Phase 3.2 — config.toml (IMPLEMENTATION.md §6).
//
// File: $XDG_CONFIG_HOME/mmbrowser/config.toml
//   max_live_tabs = 6
//   suspend_after_secs = 90
//   restore_mode = "snapshots"   # snapshots | last-session | empty
//   adblock = true
//
// Contract (ROADMAP 3.2): a bad config must NEVER take the browser down.
// Missing file -> silent defaults (normal first run). Unknown key, wrong
// type, out-of-range value, unparseable TOML -> warn on stderr and use the
// default for that key. Parsing is a pure function returning the warning
// list so `cargo test config::` can assert on it; load() only prints.

/// What to show in tabs at startup (§3 restore policy).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreMode {
    /// Suspended tab strip with snapshot thumbnails (the only mode the
    /// product ships with — Phase 3.1).
    Snapshots,
    /// Reserved: also re-open last focused tab live. Not implemented yet.
    LastSession,
    /// Reserved: start with an empty strip. Not implemented yet.
    Empty,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// I1 budget: how many tabs may hold a WebKitWebProcess at once (§4).
    pub max_live_tabs: usize,
    /// A live tab unfocused this long becomes suspend-eligible (§4).
    pub suspend_after_secs: i64,
    /// Startup restore policy (§6). Only Snapshots is wired today.
    pub restore_mode: RestoreMode,
    /// Content-blocker switch. Parsed now, consumed in Phase 4 (filters.rs).
    pub adblock: bool,
    /// 4.4: where downloads land. None = platform Downloads dir (dirs crate),
    /// overridable at runtime with MM_DOWNLOAD_DIR (labs/CI).
    pub download_dir: Option<String>,
    /// 5.1: MemAvailable threshold in MB below which aggressive tick evicts background tabs.
    /// Default: Some(1500) (1.5 GB). Setting 0 disables backpressure.
    pub mem_backpressure_mb: Option<u64>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            max_live_tabs: 6,
            suspend_after_secs: 90,
            restore_mode: RestoreMode::Snapshots,
            adblock: true,
            download_dir: None,
            mem_backpressure_mb: Some(1500),
        }
    }
}

/// Keys this build knows. Anything else in the file is reported and skipped.
const KNOWN_KEYS: [&str; 6] = [
    "max_live_tabs",
    "suspend_after_secs",
    "restore_mode",
    "adblock",
    "download_dir",
    "mem_backpressure_mb",
];
impl Config {
    /// Pure parse: TOML text -> (config, warnings). Never panics; every
    /// deviation from §6 becomes a warning and the default is kept.
    pub fn parse_str(s: &str) -> (Config, Vec<String>) {
        let mut cfg = Config::default();
        let mut warn: Vec<String> = Vec::new();

        let table: toml::Table = match toml::from_str(s) {
            Ok(t) => t,
            Err(e) => {
                warn.push(format!("config is not valid TOML ({e}); using defaults"));
                return (cfg, warn);
            }
        };

        for key in table.keys() {
            if !KNOWN_KEYS.contains(&key.as_str()) {
                warn.push(format!("unknown key '{key}' ignored"));
            }
        }

        match table.get("max_live_tabs") {
            None => {}
            Some(v) => match v.as_integer() {
                Some(n) if n >= 1 => cfg.max_live_tabs = n as usize,
                Some(n) => warn.push(format!(
                    "max_live_tabs = {n} is out of range (min 1); using {}",
                    cfg.max_live_tabs
                )),
                None => warn.push(format!(
                    "max_live_tabs must be an integer; using {}",
                    cfg.max_live_tabs
                )),
            },
        }

        match table.get("suspend_after_secs") {
            None => {}
            Some(v) => match v.as_integer() {
                Some(n) if n >= 1 => cfg.suspend_after_secs = n,
                Some(n) => warn.push(format!(
                    "suspend_after_secs = {n} is out of range (min 1); using {}",
                    cfg.suspend_after_secs
                )),
                None => warn.push(format!(
                    "suspend_after_secs must be an integer; using {}",
                    cfg.suspend_after_secs
                )),
            },
        }

        match table.get("restore_mode") {
            None => {}
            Some(v) => match v.as_str() {
                Some("snapshots") => cfg.restore_mode = RestoreMode::Snapshots,
                Some("last-session") => {
                    warn.push("restore_mode \"last-session\" is not implemented yet; using \"snapshots\"".into());
                }
                Some("empty") => {
                    warn.push("restore_mode \"empty\" is not implemented yet; using \"snapshots\"".into());
                }
                _ => warn.push(
                    "restore_mode must be \"snapshots\" | \"last-session\" | \"empty\"; using \"snapshots\""
                        .into(),
                ),
            },
        }

        match table.get("adblock") {
            None => {}
            Some(v) => match v.as_bool() {
                Some(b) => cfg.adblock = b,
                None => warn.push(format!(
                    "adblock must be true | false; using {}",
                    cfg.adblock
                )),
            },
        }

        match table.get("download_dir") {
            None => {}
            Some(v) => match v.as_str() {
                Some(s) if !s.trim().is_empty() => cfg.download_dir = Some(s.trim().to_string()),
                Some(_) => {
                    warn.push("download_dir is empty; using the platform Downloads dir".into())
                }
                None => warn.push(
                    "download_dir must be a string path; using the platform Downloads dir".into(),
                ),
            },
        }
        match table.get("mem_backpressure_mb") {
            None => {}
            Some(v) => match v.as_integer() {
                Some(n) if n >= 0 => cfg.mem_backpressure_mb = Some(n as u64),
                Some(n) => warn.push(format!(
                    "mem_backpressure_mb = {n} is out of range (min 0); using {}",
                    cfg.mem_backpressure_mb.unwrap_or(0)
                )),
                None => warn.push(format!(
                    "mem_backpressure_mb must be an integer (MB); using {}",
                    cfg.mem_backpressure_mb.unwrap_or(0)
                )),
            },
        }

        (cfg, warn)
    }

    /// Read the real file. Missing file = defaults, no noise (first run).
    /// Anything wrong with it = warn lines on stderr, defaults for the
    /// broken keys. Never panics.
    pub fn load() -> Config {
        let Some(dir) = dirs::config_dir() else {
            eprintln!("[config] no config dir (XDG_CONFIG_HOME/HOME unset); using defaults");
            return Config::default();
        };
        let path = dir.join("mmbrowser/config.toml");
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Config::default(); // first run: silent
            }
            Err(e) => {
                eprintln!(
                    "[config] cannot read {} ({e}); using defaults",
                    path.display()
                );
                return Config::default();
            }
        };
        let (cfg, warn) = Self::parse_str(&text);
        for w in &warn {
            eprintln!("[config] {w}");
        }
        cfg
    }

    /// Threshold in KB for memory backpressure. Returns 0 if disabled.
    pub fn mem_backpressure_threshold_kb(&self) -> u64 {
        self.mem_backpressure_mb.unwrap_or(0).saturating_mul(1024)
    }
}

/// Layer CLI overrides on top of parsed Config (§6).
/// Warns deterministically on invalid CLI values and retains defaults/file values.
pub fn apply_cli_overrides(
    cfg: &Config,
    args: &[String],
) -> (crate::scheduler::SchedCfg, Vec<String>) {
    let mut warns = Vec::new();

    let get_arg = |flag: &str| -> Option<&str> {
        args.iter()
            .position(|x| x == flag)
            .and_then(|i| args.get(i + 1))
            .map(|s| s.as_str())
    };

    let suspend_after_secs = match get_arg("--suspend-after") {
        Some(val) => match val.parse::<i64>() {
            Ok(n) if n >= 1 => n,
            Ok(n) => {
                warns.push(format!(
                    "invalid --suspend-after override '{n}' (min 1); using {}",
                    cfg.suspend_after_secs
                ));
                cfg.suspend_after_secs
            }
            Err(_) => {
                warns.push(format!(
                    "invalid --suspend-after override '{val}' (must be integer); using {}",
                    cfg.suspend_after_secs
                ));
                cfg.suspend_after_secs
            }
        },
        None => cfg.suspend_after_secs,
    };

    let max_live_tabs = match get_arg("--max-live") {
        Some(val) => match val.parse::<usize>() {
            Ok(n) if n >= 1 => n,
            Ok(n) => {
                warns.push(format!(
                    "invalid --max-live override '{n}' (min 1); using {}",
                    cfg.max_live_tabs
                ));
                cfg.max_live_tabs
            }
            Err(_) => {
                warns.push(format!(
                    "invalid --max-live override '{val}' (must be integer); using {}",
                    cfg.max_live_tabs
                ));
                cfg.max_live_tabs
            }
        },
        None => cfg.max_live_tabs,
    };

    let sched = crate::scheduler::SchedCfg {
        suspend_after_ms: suspend_after_secs * 1000,
        max_live: max_live_tabs,
        aggressive: false,
    };
    (sched, warns)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> (Config, Vec<String>) {
        Config::parse_str(s)
    }

    #[test]
    fn defaults_when_empty() {
        let (cfg, warn) = parse("");
        assert_eq!(cfg, Config::default());
        assert!(warn.is_empty(), "empty file must not warn: {warn:?}");
    }

    #[test]
    fn full_valid_file() {
        let (cfg, warn) = parse(
            "max_live_tabs = 3\nsuspend_after_secs = 45\nrestore_mode = \"snapshots\"\nadblock = false\n",
        );
        assert!(warn.is_empty(), "{warn:?}");
        assert_eq!(cfg.max_live_tabs, 3);
        assert_eq!(cfg.suspend_after_secs, 45);
        assert_eq!(cfg.restore_mode, RestoreMode::Snapshots);
        assert!(!cfg.adblock);
    }

    #[test]
    fn unknown_key_warns_but_rest_parses() {
        let (cfg, warn) = parse("max_live_tabs = 2\nfancy_thing = true\n");
        assert_eq!(cfg.max_live_tabs, 2);
        assert_eq!(warn, vec!["unknown key 'fancy_thing' ignored".to_string()]);
    }

    #[test]
    fn garbage_toml_uses_defaults_without_panic() {
        let (cfg, warn) = parse("this is ][ not toml {{{");
        assert_eq!(cfg, Config::default());
        assert!(warn.len() == 1 && warn[0].starts_with("config is not valid TOML"));
    }

    #[test]
    fn wrong_types_warn_and_keep_default() {
        let (cfg, warn) = parse("max_live_tabs = \"six\"\nadblock = \"yes\"\n");
        assert_eq!(cfg.max_live_tabs, 6);
        assert!(cfg.adblock);
        assert_eq!(warn.len(), 2, "{warn:?}");
        assert!(warn[0].contains("max_live_tabs must be an integer"));
        assert!(warn[1].contains("adblock must be true | false"));
    }

    #[test]
    fn out_of_range_clamps_to_defaults() {
        let (cfg, warn) = parse("max_live_tabs = 0\nsuspend_after_secs = -5\n");
        assert_eq!(cfg.max_live_tabs, 6);
        assert_eq!(cfg.suspend_after_secs, 90);
        assert_eq!(warn.len(), 2, "{warn:?}");
        assert!(warn[0].contains("out of range"));
        assert!(warn[1].contains("out of range"));
    }

    #[test]
    fn restore_mode_validated() {
        let (cfg, warn) = parse("restore_mode = \"cinematic\"\n");
        assert_eq!(cfg.restore_mode, RestoreMode::Snapshots);
        assert!(warn[0].contains("restore_mode must be"));

        let (cfg2, warn2) = parse("restore_mode = \"last-session\"\n");
        assert_eq!(cfg2.restore_mode, RestoreMode::Snapshots);
        assert!(warn2[0].contains("not implemented yet"));
    }

    #[test]
    fn download_dir_parsed_and_defaulted() {
        let (cfg, warn) = parse("download_dir = \"/tmp/dl\"\n");
        assert!(warn.is_empty(), "{warn:?}");
        assert_eq!(cfg.download_dir.as_deref(), Some("/tmp/dl"));

        // default: None = platform Downloads dir
        let (cfg2, warn2) = parse("");
        assert_eq!(cfg2.download_dir, None);
        assert!(warn2.is_empty());

        // empty string is rejected (falls back to the platform dir)
        let (cfg3, warn3) = parse("download_dir = \"   \"\n");
        assert_eq!(cfg3.download_dir, None);
        assert!(warn3.len() == 1 && warn3[0].contains("empty"));

        // wrong type warns and keeps the default
        let (cfg4, warn4) = parse("download_dir = 7\n");
        assert_eq!(cfg4.download_dir, None);
        assert!(warn4.len() == 1 && warn4[0].contains("must be a string path"));
    }

    #[test]
    fn cli_overrides_valid_and_invalid() {
        let cfg = Config::default();

        let (sched, warns) = apply_cli_overrides(
            &cfg,
            &[
                "mmbrowser".into(),
                "--max-live".into(),
                "10".into(),
                "--suspend-after".into(),
                "30".into(),
            ],
        );
        assert!(warns.is_empty());
        assert_eq!(sched.max_live, 10);
        assert_eq!(sched.suspend_after_ms, 30_000);

        let (sched, warns) = apply_cli_overrides(
            &cfg,
            &[
                "mmbrowser".into(),
                "--max-live".into(),
                "abc".into(),
                "--suspend-after".into(),
                "xyz".into(),
            ],
        );
        assert_eq!(warns.len(), 2);
        assert_eq!(sched.max_live, cfg.max_live_tabs);
        assert_eq!(sched.suspend_after_ms, cfg.suspend_after_secs * 1000);
    }

    #[test]
    fn mem_backpressure_parsed_and_defaulted() {
        let (cfg, warn) = parse("mem_backpressure_mb = 2048\n");
        assert!(warn.is_empty(), "{warn:?}");
        assert_eq!(cfg.mem_backpressure_mb, Some(2048));
        assert_eq!(cfg.mem_backpressure_threshold_kb(), 2048 * 1024);

        // default: 1500 MB (1.5 GB)
        let (cfg_def, warn_def) = parse("");
        assert_eq!(cfg_def.mem_backpressure_mb, Some(1500));
        assert_eq!(cfg_def.mem_backpressure_threshold_kb(), 1500 * 1024);
        assert!(warn_def.is_empty());

        // disabled via 0
        let (cfg_zero, warn_zero) = parse("mem_backpressure_mb = 0\n");
        assert_eq!(cfg_zero.mem_backpressure_mb, Some(0));
        assert_eq!(cfg_zero.mem_backpressure_threshold_kb(), 0);
        assert!(warn_zero.is_empty());

        // wrong type warns and retains default
        let (cfg_err, warn_err) = parse("mem_backpressure_mb = \"low\"\n");
        assert_eq!(cfg_err.mem_backpressure_mb, Some(1500));
        assert_eq!(warn_err.len(), 1);
        assert!(warn_err[0].contains("must be an integer"));
    }
}
