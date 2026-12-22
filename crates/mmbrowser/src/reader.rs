// 9.14 reader mode (Ctrl+Alt+R). A small JS heuristic returns the main article as plain
// "kind<TAB>text" lines (no markup); the page is rebuilt here from those lines with escape_html
// and a script-src 'none' CSP, so nothing from the page survives except text and http(s) image
// URLs. The reader replaces the page in the same tab; pressing the key again reloads the original
// URL (remembered per view). Pages with no article are left untouched and a notice is shown.
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use webkit2gtk::glib::{self, object::ObjectType};
use webkit2gtk::{WebView, WebViewExt};

use crate::app::BrowserApp;
use crate::sanitize::{escape_html, HOME_BASE_URI};

/// Largest `<article>`/`<main>`, else the parent holding the most `<p>` text; fewer than 200
/// characters counts as "no article". Title: the article's first h1, then og:title, then
/// document.title (a page script may have rewritten the latter).
const EXTRACT_JS: &str = "(function(){var best=null,n=0,i,e,t,L=[];\
var q=document.querySelectorAll('article,main');\
for(i=0;i<q.length;i++){t=q[i].textContent.length;if(t>n){n=t;best=q[i]}}\
if(!best){var m=new Map();var ps=document.querySelectorAll('p');\
for(i=0;i<ps.length;i++){e=ps[i].parentElement;m.set(e,(m.get(e)||0)+ps[i].textContent.length)}\
m.forEach(function(v,k){if(v>n){n=v;best=k}})}\
if(!best||n<200)return '';\
var h=best.querySelector('h1'),og=document.querySelector('meta[property=\"og:title\"]');\
var ti=((h&&h.textContent)||(og&&og.content)||document.title||'').replace(/\\s+/g,' ').trim();\
L.push('title\\t'+ti);\
var bs=best.querySelectorAll('h1,h2,h3,h4,h5,h6,p,li,img');\
for(i=0;i<bs.length;i++){e=bs[i];if(e.closest('nav,aside,footer,script,style,noscript'))continue;\
t=e.tagName.toLowerCase();\
if(t==='img'){if(/^https?:/i.test(e.src))L.push('img\\t'+e.src)}\
else{var x=(e.textContent||'').replace(/\\s+/g,' ').trim();if(x)L.push(t+'\\t'+x)}}\
return L.join('\\n')})()";

const NO_ARTICLE: &str = "No readable article found on this page";

thread_local! {
    // view -> URL it showed before the reader replaced it.
    static ORIGINAL: RefCell<HashMap<usize, String>> = RefCell::new(HashMap::new());
}

fn key(v: &WebView) -> usize {
    v.as_ptr() as usize
}

/// Rebuild the reader page from extractor output; `None` when it holds no text block.
pub(crate) fn render(raw: &str) -> Option<String> {
    let mut title = String::new();
    let (mut body, mut text) = (String::new(), 0);
    for line in raw.lines() {
        let Some((kind, val)) = line.split_once('\t') else {
            continue;
        };
        let v = escape_html(val);
        match kind {
            "title" => title = v,
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                body += &format!("<{kind}>{v}</{kind}>");
                text += 1;
            }
            "p" => {
                body += &format!("<p>{v}</p>");
                text += 1;
            }
            "li" => {
                body += &format!("<p>\u{2022} {v}</p>");
                text += 1;
            }
            "img" if val.starts_with("http://") || val.starts_with("https://") => {
                body += &format!("<img src=\"{v}\" alt=\"\">");
            }
            _ => {}
        }
    }
    (text > 0).then(|| {
        format!(
            "<!doctype html><meta charset=utf-8>\
<meta http-equiv=\"Content-Security-Policy\" content=\"script-src 'none'\">\
<meta name=referrer content=no-referrer><title>{title}</title>\
<style>body{{background:#1a1816;color:#ece8e4;margin:0}}\
article{{max-width:65ch;margin:0 auto;padding:24px 16px;font:18px/1.65 Georgia,serif}}\
h1,h2,h3,h4,h5,h6{{font-family:system-ui,sans-serif;line-height:1.25}}\
img{{max-width:100%;height:auto}}</style>\
<article><h1>{title}</h1>{body}</article>"
        )
    })
}

pub fn toggle(app: &Rc<BrowserApp>) {
    let Some(view) = crate::page_state::active_view(app) else {
        return;
    };
    let url = view.uri().map(|u| u.to_string()).unwrap_or_default();
    if url == HOME_BASE_URI {
        if let Some(orig) = ORIGINAL.with(|o| o.borrow_mut().remove(&key(&view))) {
            view.load_uri(&orig);
        }
        return;
    }
    if url.is_empty() || crate::sanitize::is_internal_page_uri(&url) {
        return;
    }
    let app = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        let raw = match view
            .evaluate_javascript_future(EXTRACT_JS, None, None)
            .await
        {
            Ok(v) => javascriptcore::ValueExt::to_str(&v).to_string(),
            Err(_) => String::new(),
        };
        // The user may have navigated while the script ran.
        if view.uri().is_none_or(|u| u != url) {
            return;
        }
        match render(&raw) {
            Some(html) => {
                ORIGINAL.with(|o| o.borrow_mut().insert(key(&view), url));
                view.load_html(&html, Some(HOME_BASE_URI));
            }
            None => notice(&app),
        }
    });
}

/// Page untouched: a popover under the URL entry for 3 s; the tooltip text is what the lab reads.
fn notice(app: &BrowserApp) {
    use gtk::prelude::*;
    app.url_entry.set_tooltip_text(Some(NO_ARTICLE));
    let pop = gtk::Popover::new(Some(&app.url_entry));
    let l = gtk::Label::new(Some(NO_ARTICLE));
    l.set_margin(8);
    pop.add(&l);
    l.show();
    pop.popup();
    glib::timeout_add_local_once(std::time::Duration::from_secs(3), move || {
        pop.popdown();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_rebuilds_from_text_only() {
        let raw = "title\tT <b>&\nh2\tHead\np\t<script>alert(1)</script> onerror=x\n\
                   img\thttps://a.test/i.png\" onerror=\"x\nimg\tjavascript:alert(1)\n\
                   img\tdata:image/png;base64,AA\nli\titem\njunk line\nscript\t<script>";
        let h = render(raw).unwrap();
        assert!(h.contains("<title>T &lt;b&gt;&amp;</title>"));
        assert!(h.contains("<h2>Head</h2>"));
        assert!(h.contains("&lt;script&gt;alert(1)&lt;/script&gt; onerror=x"));
        assert!(!h.contains("<script"));
        assert!(h.contains("https://a.test/i.png&quot; onerror=&quot;x"));
        assert!(!h.contains("javascript:") && !h.contains("data:image"));
        assert!(h.contains("script-src 'none'"));
        assert!(render("title\tx\nimg\thttp://a/i.png").is_none());
        assert!(render("").is_none());
    }
}
