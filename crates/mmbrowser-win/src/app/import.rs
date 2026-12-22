// Bookmarks from Brave, Chrome and Edge, read from the file each profile keeps them in.
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::library::is_web;
use super::*;

const BROWSERS: [(&str, &str); 3] = [
    ("Brave", "BraveSoftware/Brave-Browser"),
    ("Chrome", "Google/Chrome"),
    ("Edge", "Microsoft/Edge"),
];
/// The second one holds what a signed-in Google account syncs.
const FILES: [&str; 2] = ["Bookmarks", "AccountBookmarks"];
const MAX_BYTES: u64 = 50 * 1024 * 1024;

/// Address, title, time added (Unix ms), folder.
type Item = (String, String, i64, String);

/// Every profile that has bookmarks, with the name to show for it.
fn sources(local: &Path) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    for (name, dir) in BROWSERS {
        let profiles = std::fs::read_dir(local.join(dir).join("User Data"));
        let mut dirs: Vec<PathBuf> = profiles
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| FILES.iter().any(|f| p.join(f).is_file()))
            .collect();
        dirs.sort();
        for p in dirs {
            let profile = p.file_name().unwrap_or_default().to_string_lossy();
            let label = match &*profile {
                "Default" => name.to_string(),
                other => format!("{name}, {other}"),
            };
            found.push((label, p));
        }
    }
    found
}

/// All web bookmarks under `node`; `folder` is the path to it.
fn collect(node: &Value, folder: &str, out: &mut Vec<Item>) {
    let text = |k: &str| node[k].as_str().unwrap_or_default();
    if text("type") == "url" {
        if is_web(text("url")) {
            // Microseconds since 1601.
            let added = text("date_added").parse::<i64>().unwrap_or(0) / 1000 - 11_644_473_600_000;
            out.push((
                text("url").into(),
                text("name").into(),
                added.max(0),
                folder.into(),
            ));
        }
        return;
    }
    for child in node["children"].as_array().into_iter().flatten() {
        if child["type"] == "folder" {
            // `/` separates the levels of a folder path.
            let name = child["name"].as_str().unwrap_or_default().replace('/', "-");
            collect(child, &format!("{folder}/{name}"), out);
        } else {
            collect(child, folder, out);
        }
    }
}

fn parse(json: &str) -> Result<Vec<Item>, String> {
    let all: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    // The bookmarks bar, "Other bookmarks" and "Mobile bookmarks" are roots, not folders.
    for root in all["roots"]
        .as_object()
        .into_iter()
        .flat_map(|r| r.values())
    {
        collect(root, "", &mut out);
    }
    Ok(out)
}

fn read(profile: &Path) -> Result<Vec<Item>, String> {
    let mut out = Vec::new();
    for file in FILES.map(|f| profile.join(f)) {
        let Ok(info) = std::fs::metadata(&file) else {
            continue;
        };
        if info.len() > MAX_BYTES {
            return Err("the file is too large".into());
        }
        out.extend(parse(
            &std::fs::read_to_string(&file).map_err(|e| e.to_string())?,
        )?);
    }
    Ok(out)
}

impl App {
    /// Names of the browsers that can be imported from.
    pub(super) fn import_names() -> Vec<String> {
        let dir = dirs::data_local_dir().unwrap_or_default();
        sources(&dir).into_iter().map(|(name, _)| name).collect()
    }

    pub(super) fn import(&mut self, name: &str) {
        let dir = dirs::data_local_dir().unwrap_or_default();
        let Some((_, profile)) = sources(&dir).into_iter().find(|(n, _)| n == name) else {
            return;
        };
        let done = read(&profile).and_then(|items| {
            let rows: Vec<_> = items
                .iter()
                .map(|(u, t, ms, f)| (u.as_str(), t.as_str(), *ms, f.as_str()))
                .collect();
            let new = self
                .store
                .bookmark_import(&rows)
                .map_err(|e| e.to_string())?;
            Ok((new, rows.len() - new))
        });
        let note = match done {
            Ok((new, 0)) => format!("{new} bookmarks imported from {name}."),
            Ok((new, old)) => {
                format!("{new} bookmarks imported from {name}, {old} were already here.")
            }
            Err(e) => format!("Cannot import from {name}: {e}"),
        };
        self.js(&format!("find();imported({})", js_str(&note)));
        self.push();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"checksum":"x","roots":{
        "bookmark_bar":{"name":"Bookmarks bar","type":"folder","children":[
            {"type":"url","name":"Top","url":"https://top.test/","date_added":"13400000000000000"},
            {"type":"folder","name":"A/B","children":[
                {"type":"folder","name":"Deep","children":[
                    {"type":"url","name":"In","url":"https://in.test/","date_added":"oops"}]}]},
            {"type":"url","name":"Script","url":"javascript:alert(1)","date_added":"0"}]},
        "other":{"type":"folder","name":"Other","children":[
            {"type":"url","name":"O","url":"http://o.test/"}]},
        "synced":{"type":"folder","name":"Mobile"}},"version":1}"#;

    #[test]
    fn reads_folders_dates_and_only_web_addresses() {
        let mut got = parse(SAMPLE).unwrap();
        got.sort();
        let row = |u: &str, t: &str, ms, f: &str| (u.into(), t.into(), ms, f.into());
        assert_eq!(
            got,
            vec![
                row("http://o.test/", "O", 0, ""),
                row("https://in.test/", "In", 0, "/A-B/Deep"),
                row("https://top.test/", "Top", 1_755_526_400_000, ""),
            ]
        );
        assert!(parse("not json").is_err());
        assert!(parse("[]").unwrap().is_empty());
    }

    #[test]
    fn finds_profiles_that_have_bookmarks() {
        let dir = std::env::temp_dir().join(format!("mmb-import-{}", std::process::id()));
        let user = dir.join("BraveSoftware/Brave-Browser/User Data");
        for p in ["Default", "Profile 1", "Empty"] {
            std::fs::create_dir_all(user.join(p)).unwrap();
        }
        std::fs::write(user.join("Default/Bookmarks"), SAMPLE).unwrap();
        std::fs::write(user.join("Profile 1/AccountBookmarks"), SAMPLE).unwrap();
        let names: Vec<String> = sources(&dir).into_iter().map(|s| s.0).collect();
        assert_eq!(names, ["Brave", "Brave, Profile 1"]);
        assert_eq!(read(&user.join("Default")).unwrap().len(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
