// webkit2gtk 2.0 has no `prelude` module; traits re-export at crate root
// (verified against vendored source, lib.rs:39).
use webkit2gtk::WebViewExt;

pub mod scheduler;
pub mod store;

fn main() {
    // Phase 0.3 link check: exercise gtk + webkit2gtk symbols so the linker
    // must resolve against system webkit2gtk-4.1 / gtk-3. Real UI arrives in
    // Phase 1.1.
    //
    // NOTE: no set_process_model() call. Since WebKitGTK 2.40 one web process
    // per WebView is the DEFAULT (the whole ProcessModel API is deprecated);
    // our system runs 2.52, so crash isolation + per-tab process death come
    // for free. See docs/VERIFIED-API.md.
    gtk::init().expect("gtk init");
    let view = webkit2gtk::WebView::new();
    let _ = view.uri();
    println!(
        "link-ok: gtk {}.{}.{} / webkit2gtk-4.1",
        gtk::major_version(),
        gtk::minor_version(),
        gtk::micro_version()
    );
}
