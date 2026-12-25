// An extension package from the Chrome Web Store: find it, download it, unpack it for WebView2.
//
// WebView2 loads an extension only from an unpacked folder that stays in place unchanged.
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::update::{run, sha256, tool};

const STORE: &str = "https://chromewebstore.google.com/detail/";

/// An unpacked package that waits for the user's yes.
pub struct Package {
    pub id: String,
    pub version: String,
    pub name: String,
    /// What it may do, one per line.
    pub access: String,
    /// Why it will probably not work here, or empty.
    pub warning: &'static str,
    pub dir: PathBuf,
}

pub fn is_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// The extension a store page is about. The id is safe in a path and in an address.
pub fn store_id(url: &str) -> Option<&str> {
    let path = url.strip_prefix(STORE)?.split(['?', '#']).next()?;
    path.split('/').take(2).find(|p| is_id(p))
}

/// One length-delimited protobuf field: its number, its bytes and what follows.
fn field(b: &[u8]) -> Option<(u64, &[u8], &[u8])> {
    fn varint(b: &[u8]) -> Option<(u64, &[u8])> {
        let mut n = 0;
        for (i, x) in b.iter().take(5).enumerate() {
            n |= u64::from(x & 0x7f) << (7 * i);
            if x & 0x80 == 0 {
                return Some((n, &b[i + 1..]));
            }
        }
        None
    }
    let (tag, b) = varint(b)?;
    let (len, b) = varint(b)?;
    let (value, rest) = b.split_at_checked(usize::try_from(len).ok()?)?;
    (tag & 7 == 2).then_some((tag >> 3, value, rest))
}

/// The public key that makes the extension's id, and the zip archive inside a CRX3 file.
fn parts<'a>(crx: &'a [u8], id: &str) -> Option<(&'a [u8], &'a [u8])> {
    let rest = crx.strip_prefix(b"Cr24\x03\0\0\0")?;
    let (len, rest) = rest.split_first_chunk::<4>()?;
    let (mut header, zip) = rest.split_at_checked(u32::from_le_bytes(*len) as usize)?;
    while let Some((n, proof, rest)) = field(header) {
        // 2 and 3 are the RSA and ECDSA proofs; field 1 of a proof is its key.
        if let (2 | 3, Some((1, key, _))) = (n, field(proof))
            && id_of(key)? == id
        {
            return Some((key, zip));
        }
        header = rest;
    }
    None
}

/// Chromium's extension id: the first half of the key's SHA-256, with a to p as the hex digits.
fn id_of(key: &[u8]) -> Option<String> {
    let sum = sha256(key)?;
    let letter = |c: char| char::from(b'a' + c.to_digit(16).unwrap_or(0) as u8);
    Some(sum.chars().take(32).map(letter).collect())
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - c.len()));
        for i in 0..4 {
            out.push(if i > c.len() {
                '='
            } else {
                ABC[(n >> (18 - 6 * i)) as usize & 63].into()
            });
        }
    }
    out
}

fn read_json(file: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("{}: {e}", file.display()))
}

pub fn manifest(dir: &Path) -> Result<Value, String> {
    read_json(&dir.join("manifest.json"))
}

/// The name for people: `__MSG_key__` stands for a text in the default language.
fn name(m: &Value, dir: &Path) -> String {
    let raw = m["name"].as_str().unwrap_or("Extension without a name");
    let look_up = || {
        let key = raw.strip_prefix("__MSG_")?.strip_suffix("__")?;
        let lang = m["default_locale"]
            .as_str()
            .filter(|l| l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))?;
        let texts = read_json(&dir.join("_locales").join(lang).join("messages.json")).ok()?;
        let (_, text) = texts
            .as_object()?
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))?;
        text["message"].as_str().map(str::to_string)
    };
    look_up().unwrap_or_else(|| raw.to_string())
}

/// The sites and browser functions the manifest asks for.
fn access(m: &Value) -> String {
    let texts = |v: &Value| -> Vec<String> {
        let list = v.as_array().into_iter().flatten();
        list.filter_map(|s| s.as_str().map(str::to_string))
            .collect()
    };
    let is_site = |s: &String| s.contains("://") || s == "<all_urls>";
    let (mut sites, mut can): (Vec<_>, Vec<_>) =
        texts(&m["permissions"]).into_iter().partition(is_site);
    sites.extend(texts(&m["host_permissions"]));
    for script in m["content_scripts"].as_array().into_iter().flatten() {
        sites.extend(texts(&script["matches"]));
    }
    let every = |s: &String| s == "<all_urls>" || s.contains("://*/");
    if sites.iter().any(every) {
        sites = vec!["ALL websites".into()];
    }
    sites.sort();
    sites.dedup();
    can.sort();
    let mut out = String::new();
    if !sites.is_empty() {
        out += &format!("Read and change your data on: {}\n", sites.join(", "));
    }
    if !can.is_empty() {
        out += &format!("Use: {}\n", can.join(", "));
    }
    out
}

/// Tab sound capture needs a click on a toolbar button, which WebView2 does not have (D16).
fn warning(m: &Value) -> &'static str {
    let asks = |p: &Value| p == "tabCapture";
    if m["permissions"]
        .as_array()
        .is_some_and(|l| l.iter().any(asks))
    {
        "WARNING: this extension will probably not work in mmbrowser. \
         It captures the sound or picture of a tab, which is not supported here."
    } else {
        ""
    }
}

/// Downloads extension `id` and unpacks it into `work`, which is emptied first. Blocks.
pub fn fetch(id: &str, engine: &str, work: &Path) -> Result<Package, String> {
    let text = |e: std::io::Error| e.to_string();
    let _ = std::fs::remove_dir_all(work);
    let dir = work.join("new");
    std::fs::create_dir_all(&dir).map_err(text)?;
    // Not a documented address, but the one Chromium itself downloads from.
    // MMB_CRX_URL replaces it for tests, as MMB_UPDATE_URL does in update.rs.
    let own = std::env::var("MMB_CRX_URL").ok();
    let (base, protocols) = match &own {
        Some(u) => (u.as_str(), "=http,https"),
        None => ("https://clients2.google.com/service/update2/crx", "=https"),
    };
    let from =
        format!("{base}?response=redirect&acceptformat=crx3&prodversion={engine}&x=id%3D{id}%26uc");
    let file = work.join("package.crx");
    run(tool("curl")
        .args(["-sSfL", "--proto", protocols, "--connect-timeout", "20"])
        .args(["--max-time", "300", "-o"])
        .arg(&file)
        .arg(from))?;
    // An extension the store will not give out is an empty answer, not an error.
    let crx = std::fs::read(&file).unwrap_or_default();
    let (key, zip) = parts(&crx, id).ok_or(
        "The Chrome Web Store gave no package for it. It may not support this engine version.",
    )?;
    let archive = work.join("package.zip");
    std::fs::write(&archive, zip).map_err(text)?;
    run(tool("tar").arg("-xf").arg(&archive).arg("-C").arg(&dir))?;
    // Store data. WebView2 refuses names that start with an underscore, except _locales.
    let _ = std::fs::remove_dir_all(dir.join("_metadata"));

    let mut m = manifest(&dir)?;
    let version = m["version"].as_str().unwrap_or_default().to_string();
    if version.is_empty() || !version.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return Err("The package has no valid version number.".into());
    }
    let (name, access, warning) = (name(&m, &dir), access(&m), warning(&m));
    // Without the key the id would come from the folder, and settings would be lost on a move.
    m["key"] = base64(key).into();
    std::fs::write(dir.join("manifest.json"), m.to_string()).map_err(text)?;
    Ok(Package {
        id: id.to_string(),
        version,
        name,
        access,
        warning,
        dir,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "eimadpbcbfnmbkopoojfekhnkhdbieeh";

    #[test]
    fn only_store_pages_have_an_id() {
        let at = |s: &str| store_id(s).map(str::to_string);
        assert_eq!(
            at(&format!("{STORE}dark-reader/{ID}?hl=id")),
            Some(ID.into())
        );
        assert_eq!(at(&format!("{STORE}{ID}#x")), Some(ID.into()));
        assert_eq!(
            at("https://chromewebstore.google.com/category/extensions"),
            None
        );
        assert_eq!(at(&format!("{STORE}dark-reader/{}", &ID[1..])), None);
        assert_eq!(at(&format!("{STORE}x/y/{ID}")), None);
        for host in ["chromewebstore.google.com.evil.test", "evil.test"] {
            assert_eq!(at(&format!("https://{host}/detail/x/{ID}")), None);
        }
    }

    #[test]
    fn a_package_must_carry_the_key_of_its_id() {
        let key = b"some public key";
        let id = id_of(key).unwrap();
        assert!(is_id(&id));
        let proof = [&[0x0a, key.len() as u8][..], key].concat();
        let other = [0x12, 3, 0x0a, 1, b'x'];
        let header = [&other[..], &[0x12, proof.len() as u8], &proof].concat();
        let crx = [
            b"Cr24\x03\0\0\0",
            &(header.len() as u32).to_le_bytes()[..],
            &header,
            b"PK zip",
        ]
        .concat();
        assert_eq!(parts(&crx, &id), Some((&key[..], &b"PK zip"[..])));
        assert_eq!(parts(&crx, ID), None);
        for n in 0..crx.len() - 6 {
            assert_eq!(parts(&crx[..n], &id), None, "cut at {n}");
        }
    }

    #[test]
    fn base64_pads() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
    }

    #[test]
    fn access_names_sites_and_functions() {
        let m = serde_json::json!({
            "permissions": ["storage", "https://a.test/*"],
            "content_scripts": [{"matches": ["https://b.test/*"]}],
        });
        assert_eq!(
            access(&m),
            "Read and change your data on: https://a.test/*, https://b.test/*\nUse: storage\n"
        );
        let all = serde_json::json!({"host_permissions": ["https://*/*", "https://a.test/*"]});
        assert_eq!(access(&all), "Read and change your data on: ALL websites\n");
    }

    #[test]
    fn tab_capture_is_warned_about() {
        let volume = serde_json::json!({"permissions": ["activeTab", "tabCapture"]});
        assert!(warning(&volume).starts_with("WARNING"));
        for quiet in [
            serde_json::json!({"permissions": ["storage", "tabs"]}),
            serde_json::json!({}),
        ] {
            assert_eq!(warning(&quiet), "");
        }
    }
}
