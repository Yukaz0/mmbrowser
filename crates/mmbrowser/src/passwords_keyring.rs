use std::io::Write;
use std::process::{Command, Stdio};

const SECRET_TOOL: &str = "/usr/bin/secret-tool";

pub fn keyring_store(origin: &str, username: &str, password: &str) -> Result<(), String> {
    let label = format!("mmbrowser: {origin}");
    let mut child = Command::new(SECRET_TOOL)
        .args([
            "store",
            "--label",
            &label,
            "service",
            "mmbrowser",
            "origin",
            origin,
            "username",
            username,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("secret-tool unavailable: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(password.as_bytes())
            .map_err(|e| format!("failed writing secret to stdin: {e}"))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("secret-tool failed: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            "OS keyring rejected store (is keyring unlocked?)".to_string()
        } else {
            err
        })
    }
}

pub fn keyring_lookup(origin: &str, username: &str) -> Result<Option<String>, String> {
    let out = Command::new(SECRET_TOOL)
        .args([
            "lookup",
            "service",
            "mmbrowser",
            "origin",
            origin,
            "username",
            username,
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("secret-tool unavailable: {e}"))?;
    if out.status.success() {
        let pw = String::from_utf8_lossy(&out.stdout)
            .trim_end_matches(['\r', '\n'])
            .to_string();
        return Ok(if pw.is_empty() { None } else { Some(pw) });
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if err.is_empty() && out.status.code() == Some(1) {
        return Ok(None);
    }
    Err(if err.is_empty() {
        "OS keyring lookup failed".to_string()
    } else {
        err
    })
}

pub fn keyring_delete(origin: &str, username: &str) -> Result<(), String> {
    let out = Command::new(SECRET_TOOL)
        .args([
            "clear",
            "service",
            "mmbrowser",
            "origin",
            origin,
            "username",
            username,
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("secret-tool unavailable: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            "OS keyring delete failed".to_string()
        } else {
            err
        })
    }
}

pub fn js_string_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            _ => out.push(c),
        }
    }
    out
}

pub fn parse_auth_json(raw: &str) -> Option<(String, String)> {
    let u = extract_json_str(raw, "u")?;
    let p = extract_json_str(raw, "p")?;
    Some((u, p))
}

fn extract_json_str(raw: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let idx = raw.find(&needle)?;
    let rest = raw[idx + needle.len()..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let mut chars = rest.strip_prefix('"')?.chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    if let Ok(code) = u32::from_str_radix(&hex, 16) {
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                    }
                }
                other => out.push(other),
            },
            _ => out.push(c),
        }
    }
    None
}

pub fn canonical_js_origin(origin: &str) -> &str {
    if let Some(base) = origin.strip_suffix(":80") {
        if base.starts_with("http://") {
            return base;
        }
    }
    if let Some(base) = origin.strip_suffix(":443") {
        if base.starts_with("https://") {
            return base;
        }
    }
    origin
}

pub fn build_autofill_js(origin: &str, username: &str, password: &str) -> String {
    let (o_js, u_js, p_js) = (
        js_string_escape(canonical_js_origin(origin)),
        js_string_escape(username),
        js_string_escape(password),
    );
    format!(
        "(function(){{\
         if(window.location.origin!==\"{o_js}\")return;\
         var sv=function(el,val){{if(!el)return;\
           var d=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value');\
           if(d&&d.set)d.set.call(el,val);else el.value=val;\
           el.dispatchEvent(new Event('input',{{bubbles:true}}));\
           el.dispatchEvent(new Event('change',{{bubbles:true}}));}};\
         var pw=document.querySelector('input[type=\"password\"]');if(!pw)return;\
         var sc=pw.form||document;\
         var u=sc.querySelector('input[autocomplete=\"username\"],input[type=\"email\"]');\
         if(!u){{var a=sc.querySelectorAll('input');for(var i=0;i<a.length;i++){{\
           if(a[i]===pw)break;var t=(a[i].type||'text').toLowerCase();\
           if((t==='text'||t==='email'||t==='tel')&&a[i].offsetParent!==null)u=a[i];}}}}\
         if(u)sv(u,\"{u_js}\");sv(pw,\"{p_js}\");}})();"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_auth_json_handles_escapes() {
        let raw = r#"{"u":"alice@example.com","p":"s3\"cr\\et\n!"}"#;
        let (u, p) = parse_auth_json(raw).unwrap();
        assert_eq!(u, "alice@example.com");
        assert_eq!(p, "s3\"cr\\et\n!");
    }

    #[test]
    fn js_string_escape_blocks_breakout() {
        assert_eq!(
            js_string_escape("a\"b\\c\nd\r\u{2028}\u{2029}"),
            "a\\\"b\\\\c\\nd\\r\\u2028\\u2029"
        );
    }

    #[test]
    fn autofill_js_rechecks_canonical_origin() {
        assert_eq!(canonical_js_origin("https://a.test:443"), "https://a.test");
        assert_eq!(canonical_js_origin("http://a.test:80"), "http://a.test");
        assert_eq!(
            canonical_js_origin("https://a.test:8443"),
            "https://a.test:8443"
        );
        let js = build_autofill_js("https://a.test:443", "bob", "pw");
        assert!(js.contains("if(window.location.origin!==\"https://a.test\")return;"));
    }
}
