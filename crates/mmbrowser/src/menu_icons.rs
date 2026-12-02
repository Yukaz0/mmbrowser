// Burger-menu icons drawn with cairo: no emoji glyphs, no icon-theme dependency,
// and they follow the widget's text colour so they match any GTK theme.

use gtk::prelude::*;

#[derive(Clone, Copy)]
pub(crate) enum Icon {
    Keyboard,
    Save,
    NoImage,
    Pin,
    Home,
    Back,
    Forward,
    Reload,
    Plus,
    Close,
    Split,
    Dots,
    Sidebar,
    Star,
    Key,
    Search,
    History,
    Download,
    Print,
    Gear,
    Volume,
    Muted,
}

const SIZE: i32 = 16;

fn draw(cr: &gtk::cairo::Context, icon: Icon) {
    cr.set_line_width(1.5);
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    cr.set_line_join(gtk::cairo::LineJoin::Round);
    match icon {
        Icon::Keyboard => {
            rounded_rect(cr, 1.5, 3.5, 13.0, 9.0, 2.0);
            for x in [4.5, 7.0, 9.5, 12.0] {
                dot(cr, x, 6.5);
            }
            cr.move_to(5.0, 10.0);
            cr.line_to(11.0, 10.0);
        }
        Icon::Save | Icon::Download => {
            cr.move_to(8.0, 2.0);
            cr.line_to(8.0, 10.0);
            cr.move_to(4.5, 6.8);
            cr.line_to(8.0, 10.2);
            cr.line_to(11.5, 6.8);
            cr.move_to(2.0, 11.0);
            cr.line_to(2.0, 14.0);
            cr.line_to(14.0, 14.0);
            cr.line_to(14.0, 11.0);
        }
        Icon::Print => {
            rounded_rect(cr, 1.5, 6.0, 13.0, 6.0, 2.0);
            cr.move_to(4.5, 6.0);
            cr.line_to(4.5, 2.0);
            cr.line_to(11.5, 2.0);
            cr.line_to(11.5, 6.0);
            cr.move_to(4.5, 9.5);
            cr.line_to(11.5, 9.5);
            cr.line_to(11.5, 14.0);
            cr.line_to(4.5, 14.0);
            cr.close_path();
        }
        Icon::Gear => {
            cr.arc(8.0, 8.0, 3.0, 0.0, 2.0 * std::f64::consts::PI);
            for (x0, y0, x1, y1) in [
                (8.0, 1.5, 8.0, 4.0),
                (8.0, 12.0, 8.0, 14.5),
                (1.5, 8.0, 4.0, 8.0),
                (12.0, 8.0, 14.5, 8.0),
            ] {
                cr.move_to(x0, y0);
                cr.line_to(x1, y1);
            }
        }
        Icon::NoImage => {
            rounded_rect(cr, 1.5, 2.5, 13.0, 11.0, 2.0);
            cr.move_to(2.5, 13.5);
            cr.line_to(13.5, 2.5);
        }
        Icon::Pin => {
            cr.move_to(5.5, 2.0);
            cr.line_to(10.5, 2.0);
            cr.line_to(10.0, 6.0);
            cr.line_to(12.0, 8.5);
            cr.line_to(4.0, 8.5);
            cr.line_to(6.0, 6.0);
            cr.close_path();
            cr.move_to(8.0, 8.5);
            cr.line_to(8.0, 14.0);
        }
        Icon::Back | Icon::Forward => {
            let (a, b) = if matches!(icon, Icon::Back) {
                (10.5, 5.5)
            } else {
                (5.5, 10.5)
            };
            cr.move_to(a, 3.0);
            cr.line_to(b, 8.0);
            cr.line_to(a, 13.0);
        }
        Icon::Reload => {
            cr.arc(8.0, 8.0, 5.0, 0.0, 1.5 * std::f64::consts::PI);
            cr.move_to(7.5, 1.2);
            cr.line_to(9.5, 3.0);
            cr.line_to(7.5, 4.8);
        }
        Icon::Plus => {
            cr.move_to(8.0, 3.0);
            cr.line_to(8.0, 13.0);
            cr.move_to(3.0, 8.0);
            cr.line_to(13.0, 8.0);
        }
        Icon::Close => {
            cr.move_to(4.0, 4.0);
            cr.line_to(12.0, 12.0);
            cr.move_to(12.0, 4.0);
            cr.line_to(4.0, 12.0);
        }
        Icon::Split => {
            rounded_rect(cr, 1.5, 2.5, 13.0, 11.0, 2.0);
            cr.move_to(8.0, 2.5);
            cr.line_to(8.0, 13.5);
        }
        Icon::Sidebar => {
            rounded_rect(cr, 1.5, 2.5, 13.0, 11.0, 2.0);
            cr.move_to(5.5, 2.5);
            cr.line_to(5.5, 13.5);
        }
        Icon::Star => {
            let pts = [
                (8.0, 1.8),
                (9.8, 5.8),
                (14.2, 6.3),
                (10.9, 9.2),
                (11.8, 13.6),
                (8.0, 11.4),
                (4.2, 13.6),
                (5.1, 9.2),
                (1.8, 6.3),
                (6.2, 5.8),
            ];
            cr.move_to(pts[0].0, pts[0].1);
            for &(x, y) in &pts[1..] {
                cr.line_to(x, y);
            }
            cr.close_path();
        }
        Icon::Key => {
            cr.arc(5.5, 8.0, 3.2, 0.0, 2.0 * std::f64::consts::PI);
            cr.move_to(8.7, 8.0);
            cr.line_to(14.5, 8.0);
            cr.move_to(12.0, 8.0);
            cr.line_to(12.0, 10.6);
            cr.move_to(14.0, 8.0);
            cr.line_to(14.0, 10.2);
        }
        Icon::Search => {
            cr.arc(7.0, 7.0, 4.2, 0.0, 2.0 * std::f64::consts::PI);
            cr.move_to(10.2, 10.2);
            cr.line_to(14.0, 14.0);
        }
        Icon::History => {
            cr.arc(8.0, 8.0, 5.5, 0.0, 2.0 * std::f64::consts::PI);
            cr.move_to(8.0, 4.8);
            cr.line_to(8.0, 8.2);
            cr.line_to(10.8, 9.6);
        }
        Icon::Dots => {
            cr.set_line_width(2.2);
            for x in [3.5, 8.0, 12.5] {
                dot(cr, x, 8.0);
            }
        }
        Icon::Volume | Icon::Muted => {
            cr.move_to(2.0, 6.0);
            cr.line_to(5.0, 6.0);
            cr.line_to(8.5, 3.0);
            cr.line_to(8.5, 13.0);
            cr.line_to(5.0, 10.0);
            cr.line_to(2.0, 10.0);
            cr.close_path();
            if matches!(icon, Icon::Volume) {
                cr.new_sub_path();
                cr.arc(8.5, 8.0, 3.0, -0.7, 0.7);
                cr.new_sub_path();
                cr.arc(8.5, 8.0, 5.2, -0.7, 0.7);
            } else {
                cr.move_to(10.8, 5.8);
                cr.line_to(14.5, 10.2);
                cr.move_to(14.5, 5.8);
                cr.line_to(10.8, 10.2);
            }
        }
        Icon::Home => {
            cr.move_to(1.5, 8.0);
            cr.line_to(8.0, 2.0);
            cr.line_to(14.5, 8.0);
            cr.move_to(3.5, 7.0);
            cr.line_to(3.5, 14.0);
            cr.line_to(12.5, 14.0);
            cr.line_to(12.5, 7.0);
            cr.move_to(6.5, 14.0);
            cr.line_to(6.5, 10.0);
            cr.line_to(9.5, 10.0);
            cr.line_to(9.5, 14.0);
        }
    }
    let _ = cr.stroke();
}

fn rounded_rect(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    use std::f64::consts::{FRAC_PI_2, PI};
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, FRAC_PI_2, PI);
    cr.arc(x + r, y + r, r, PI, PI + FRAC_PI_2);
    cr.close_path();
}

fn dot(cr: &gtk::cairo::Context, x: f64, y: f64) {
    cr.move_to(x, y);
    cr.line_to(x + 0.01, y);
}

/// A 16x16 icon widget tinted with the parent's foreground colour.
pub(crate) fn icon_widget(icon: Icon) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_size_request(SIZE, SIZE);
    area.set_valign(gtk::Align::Center);
    area.connect_style_updated(|w| w.queue_draw());
    area.connect_draw(move |w, cr| {
        let ctx = w.style_context();
        let c = ctx.color(ctx.state());
        cr.set_source_rgba(c.red(), c.green(), c.blue(), c.alpha());
        draw(cr, icon);
        gtk::glib::Propagation::Proceed
    });
    area
}
