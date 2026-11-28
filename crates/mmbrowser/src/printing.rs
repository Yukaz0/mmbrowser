// 9.3 Print / Save as PDF: the GTK print dialog already offers "Print to File".
use std::rc::Rc;
use webkit2gtk::{PrintOperation, PrintOperationExt};

use crate::app::BrowserApp;

/// Open the print dialog for the focused live view; no-op on a suspended tab.
pub(crate) fn print_active(app: &Rc<BrowserApp>) {
    // The view is cloned out of `app.tabs` here; run_dialog spins a nested
    // main loop, so no RefCell borrow may be alive across it.
    let Some(view) = crate::page_state::active_view(app) else {
        return;
    };
    let op = PrintOperation::new(&view);
    op.connect_failed(|_, e| eprintln!("[print] failed: {e}"));
    op.run_dialog(Some(&app.window));
}
