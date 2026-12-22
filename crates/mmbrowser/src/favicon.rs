use gtk::cairo;
use gtk::prelude::*;
use webkit2gtk::{glib, FaviconDatabaseExt, WebContextExt, WebView, WebViewExt};

const ICON_PX: i32 = 16;

pub(crate) fn tab_icon() -> gtk::Image {
    let img = gtk::Image::new();
    img.set_size_request(ICON_PX, ICON_PX);
    img.set_valign(gtk::Align::Center);
    img.set_no_show_all(true);
    img.hide();
    img
}

pub(crate) fn scale_to_16(src: &cairo::Surface) -> Option<cairo::ImageSurface> {
    let (w, h) = match cairo::ImageSurface::try_from(src.clone()) {
        Ok(i) => (i.width(), i.height()),
        Err(_) => {
            let m = src.map_to_image(None).ok()?;
            (m.width(), m.height())
        }
    };
    if w <= 0 || h <= 0 {
        return None;
    }
    let dst = cairo::ImageSurface::create(cairo::Format::ARgb32, ICON_PX, ICON_PX).ok()?;
    let cr = cairo::Context::new(&dst).ok()?;
    cr.scale(
        f64::from(ICON_PX) / f64::from(w),
        f64::from(ICON_PX) / f64::from(h),
    );
    cr.set_source_surface(src, 0.0, 0.0).ok()?;
    cr.paint().ok()?;
    Some(dst)
}

pub(crate) fn apply_surface(img: &gtk::Image, surface: Option<&cairo::Surface>) {
    if let Some(scaled) = surface.and_then(scale_to_16) {
        img.set_from_surface(Some(&scaled));
        img.show();
    } else {
        img.clear();
        img.hide();
    }
}

pub(crate) fn wire_tab(view: &WebView, img: &gtk::Image) {
    apply_surface(img, view.favicon().as_ref());
    let icon = img.clone();
    view.connect_favicon_notify(move |v| {
        apply_surface(&icon, v.favicon().as_ref());
    });
}

pub(crate) fn load_for_url(url: &str, img: &gtk::Image) {
    let Some(db) = crate::web_ctx::get().favicon_database() else {
        return;
    };
    let icon = img.clone();
    let page_url = url.to_string();
    glib::MainContext::default().spawn_local(async move {
        if let Ok(surf) = db.favicon_future(&page_url).await {
            apply_surface(&icon, Some(&surf));
        }
    });
}

pub(crate) fn build_essential_button(
    label: &str,
    url: &str,
    on_open: &crate::sidebar::Cb<String>,
) -> gtk::Button {
    let b = gtk::Button::new();
    b.set_relief(gtk::ReliefStyle::None);
    b.set_focus_on_click(false);
    b.set_tooltip_text(Some(url));
    let hb = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let icon = tab_icon();
    load_for_url(url, &icon);
    let lbl = gtk::Label::new(Some(label));
    lbl.set_ellipsize(gtk::pango::EllipsizeMode::End);
    lbl.set_width_chars(4);
    lbl.set_max_width_chars(8);
    lbl.set_xalign(0.0);
    hb.pack_start(&icon, false, false, 0);
    hb.pack_start(&lbl, true, true, 0);
    b.add(&hb);
    let (cb, url) = (on_open.clone(), url.to_string());
    b.connect_clicked(move |_| crate::sidebar::fire(&cb, url.clone()));
    b
}
