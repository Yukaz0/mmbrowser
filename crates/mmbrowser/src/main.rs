use gtk::prelude::*;
// webkit2gtk 2.0 re-exports auto::traits at crate root (no `prelude` module) —
// verified against vendored crate source, lib.rs:39.
use webkit2gtk::{WebContextExt, WebViewExt};

fn main() {
    // Phase 0.3 link check: exercise gtk + webkit2gtk symbols so the linker
    // must resolve against system webkit2gtk-4.1 / gtk-3. Real UI arrives in
    // Phase 1.1.
    gtk::init().expect("gtk init");
    let ctx = webkit2gtk::WebContext::new();
    ctx.set_process_model(webkit2gtk::ProcessModel::MultipleSecondaryProcesses);
    let view = webkit2gtk::WebView::with_context(&ctx);
    let _ = view.uri();
    println!(
        "link-ok: gtk {}.{}.{} / webkit2gtk-4.1",
        gtk::major_version(),
        gtk::minor_version(),
        gtk::micro_version()
    );
}
