// --lab-print: print the first live view to a PDF via a preconfigured
// "Print to File" PrintSettings (no dialog) and check the output.
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use webkit2gtk::{glib, PrintOperation, PrintOperationExt};

use crate::app::BrowserApp;

pub fn run(app: &Rc<BrowserApp>) {
    let app = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        glib::timeout_future(Duration::from_secs(3)).await;
        let view = app.tabs.borrow().values().find_map(|t| t.view.clone());
        let out = std::env::temp_dir().join(format!("mmb-lab-print-{}.pdf", std::process::id()));
        let _ = std::fs::remove_file(&out);
        let state = Rc::new(Cell::new(0u8)); // 1 = finished, 2 = failed
        if let Some(view) = &view {
            let st = gtk::PrintSettings::new();
            st.set_printer("Print to File");
            st.set("output-file-format", Some("pdf"));
            st.set(
                "output-uri",
                Some(gtk::gio::File::for_path(&out).uri().as_str()),
            );
            let op = PrintOperation::new(view);
            op.set_print_settings(&st);
            let s = Rc::clone(&state);
            op.connect_finished(move |_| s.set(1));
            let s = Rc::clone(&state);
            op.connect_failed(move |_, e| {
                eprintln!("[lab-print] failed: {e}");
                s.set(2);
            });
            op.print();
            for _ in 0..300 {
                if state.get() != 0 {
                    break;
                }
                glib::timeout_future(Duration::from_millis(100)).await;
            }
        }
        let head = std::fs::read(&out)
            .map(|b| b.starts_with(b"%PDF"))
            .unwrap_or(false);
        let size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
        let ok = view.is_some() && state.get() == 1 && head && size > 0;
        println!(
            "[lab-print] view={} state={} pdf_header={head} bytes={size} SUMMARY: {}",
            view.is_some(),
            state.get(),
            if ok { "PASS" } else { "FAIL" }
        );
        let _ = std::fs::remove_file(&out);
        gtk::main_quit();
    });
}
