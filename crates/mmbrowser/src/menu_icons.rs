// Toolbar and menu icons drawn with cairo: no emoji glyphs, no icon-theme dependency, and they
// follow the widget's text colour. Square ends, mitred corners and solid blocks, like the MM mark.

use gtk::prelude::*;

#[derive(Clone, Copy)]
pub(crate) enum Icon {
    Keyboard,
    Export,
    Shield,
    Private,
    Tabs,
    Undo,
    Code,
    Braces,
    Reader,
    Contrast,
    Activity,
    NoImage,
    Pin,
    Home,
    Back,
    Forward,
    Reload,
    Plus,
    Close,
    Split,
    Menu,
    Sidebar,
    Bookmark,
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
    use std::f64::consts::PI;
    cr.set_line_width(2.0);
    cr.set_line_cap(gtk::cairo::LineCap::Butt);
    cr.set_line_join(gtk::cairo::LineJoin::Miter);
    match icon {
        Icon::Keyboard => {
            cr.rectangle(1.0, 4.0, 14.0, 9.0);
            for x in [4.0, 7.0, 10.0] {
                block(cr, x, 6.0, 2.0, 2.0);
            }
            block(cr, 5.0, 9.0, 6.0, 2.0);
        }
        Icon::Export => {
            line(cr, &[(8.0, 11.0), (8.0, 5.0)]);
            solid(cr, &[(3.5, 6.0), (12.5, 6.0), (8.0, 1.0)]);
            line(cr, &[(2.0, 9.0), (2.0, 14.0), (14.0, 14.0), (14.0, 9.0)]);
        }
        Icon::Shield => {
            line(
                cr,
                &[
                    (3.0, 2.0),
                    (13.0, 2.0),
                    (13.0, 9.0),
                    (8.0, 14.0),
                    (3.0, 9.0),
                ],
            );
            cr.close_path();
        }
        Icon::Private => {
            // Hat and glasses.
            block(cr, 4.0, 1.0, 8.0, 5.0);
            line(cr, &[(1.0, 7.0), (15.0, 7.0)]);
            cr.rectangle(2.0, 10.0, 4.0, 4.0);
            cr.rectangle(10.0, 10.0, 4.0, 4.0);
            line(cr, &[(6.0, 11.0), (10.0, 11.0)]);
        }
        Icon::Tabs => {
            cr.rectangle(2.0, 6.0, 8.0, 8.0);
            line(cr, &[(5.0, 2.0), (14.0, 2.0), (14.0, 11.0)]);
        }
        Icon::Undo => {
            line(cr, &[(5.0, 5.0), (13.0, 5.0), (13.0, 13.0), (4.0, 13.0)]);
            solid(cr, &[(6.0, 0.5), (6.0, 9.5), (1.0, 5.0)]);
        }
        Icon::Code => {
            line(cr, &[(5.5, 3.5), (1.5, 8.0), (5.5, 12.5)]);
            line(cr, &[(10.5, 3.5), (14.5, 8.0), (10.5, 12.5)]);
        }
        Icon::Braces => {
            line(cr, &[(6.0, 2.0), (4.0, 2.0), (4.0, 14.0), (6.0, 14.0)]);
            line(cr, &[(1.0, 8.0), (4.0, 8.0)]);
            line(cr, &[(10.0, 2.0), (12.0, 2.0), (12.0, 14.0), (10.0, 14.0)]);
            line(cr, &[(12.0, 8.0), (15.0, 8.0)]);
        }
        Icon::Reader => {
            block(cr, 1.0, 2.0, 6.0, 6.0);
            line(cr, &[(9.0, 3.0), (15.0, 3.0)]);
            line(cr, &[(9.0, 7.0), (15.0, 7.0)]);
            line(cr, &[(1.0, 11.0), (15.0, 11.0)]);
            line(cr, &[(1.0, 15.0), (10.0, 15.0)]);
        }
        Icon::Contrast => {
            cr.arc(8.0, 8.0, 6.0, 0.5 * PI, 1.5 * PI);
            let _ = cr.fill();
            cr.arc(8.0, 8.0, 6.0, 0.0, 2.0 * PI);
        }
        Icon::Activity => {
            block(cr, 2.0, 9.0, 3.0, 5.0);
            block(cr, 6.5, 2.0, 3.0, 12.0);
            block(cr, 11.0, 6.0, 3.0, 8.0);
        }
        Icon::Download => {
            line(cr, &[(8.0, 1.0), (8.0, 7.0)]);
            line(cr, &[(2.0, 14.0), (14.0, 14.0)]);
            solid(cr, &[(3.5, 6.0), (12.5, 6.0), (8.0, 11.0)]);
        }
        Icon::Print => {
            line(cr, &[(5.0, 5.0), (5.0, 2.0), (11.0, 2.0), (11.0, 5.0)]);
            block(cr, 1.0, 5.0, 14.0, 6.0);
            line(cr, &[(5.0, 11.0), (5.0, 14.0), (11.0, 14.0), (11.0, 11.0)]);
        }
        Icon::Gear => {
            // Two sliders: what the settings page does, and legible at 16 px.
            line(cr, &[(1.0, 5.0), (15.0, 5.0)]);
            line(cr, &[(1.0, 11.0), (15.0, 11.0)]);
            block(cr, 9.0, 2.0, 3.0, 6.0);
            block(cr, 4.0, 8.0, 3.0, 6.0);
        }
        Icon::NoImage => {
            cr.rectangle(2.0, 3.0, 12.0, 10.0);
            line(cr, &[(2.0, 13.0), (14.0, 3.0)]);
        }
        Icon::Pin => {
            block(cr, 5.0, 1.0, 6.0, 6.0);
            line(cr, &[(3.0, 8.0), (13.0, 8.0)]);
            line(cr, &[(8.0, 8.0), (8.0, 15.0)]);
        }
        Icon::Back => line(cr, &[(10.5, 3.0), (5.5, 8.0), (10.5, 13.0)]),
        Icon::Forward => line(cr, &[(5.5, 3.0), (10.5, 8.0), (5.5, 13.0)]),
        Icon::Reload => {
            cr.arc(8.0, 8.5, 5.0, 0.0, 1.5 * PI);
            solid(cr, &[(8.0, 0.0), (8.0, 7.0), (12.5, 3.5)]);
        }
        Icon::Plus => {
            line(cr, &[(8.0, 3.0), (8.0, 13.0)]);
            line(cr, &[(3.0, 8.0), (13.0, 8.0)]);
        }
        Icon::Close => {
            line(cr, &[(4.0, 4.0), (12.0, 12.0)]);
            line(cr, &[(12.0, 4.0), (4.0, 12.0)]);
        }
        Icon::Split => {
            cr.rectangle(2.0, 3.0, 4.0, 10.0);
            cr.rectangle(10.0, 3.0, 4.0, 10.0);
        }
        Icon::Sidebar => {
            cr.rectangle(2.0, 3.0, 12.0, 10.0);
            block(cr, 2.0, 3.0, 4.0, 10.0);
        }
        Icon::Bookmark => {
            line(
                cr,
                &[
                    (4.0, 2.0),
                    (12.0, 2.0),
                    (12.0, 13.0),
                    (8.0, 9.5),
                    (4.0, 13.0),
                ],
            );
            cr.close_path();
        }
        Icon::Key => {
            cr.rectangle(2.0, 5.0, 5.0, 6.0);
            line(cr, &[(7.0, 8.0), (14.0, 8.0), (14.0, 12.0)]);
            line(cr, &[(10.5, 8.0), (10.5, 11.0)]);
        }
        Icon::Search => {
            cr.arc(6.5, 6.5, 4.5, 0.0, 2.0 * PI);
            line(cr, &[(9.7, 9.7), (14.5, 14.5)]);
        }
        Icon::History => {
            cr.arc(8.0, 8.0, 6.0, 0.0, 2.0 * PI);
            line(cr, &[(8.0, 4.0), (8.0, 9.0), (11.5, 9.0)]);
        }
        Icon::Menu => {
            for y in [4.0, 8.0, 12.0] {
                line(cr, &[(2.0, y), (14.0, y)]);
            }
        }
        Icon::Volume | Icon::Muted => {
            solid(
                cr,
                &[
                    (1.0, 6.0),
                    (4.0, 6.0),
                    (8.0, 2.5),
                    (8.0, 13.5),
                    (4.0, 10.0),
                    (1.0, 10.0),
                ],
            );
            if matches!(icon, Icon::Volume) {
                cr.new_sub_path();
                cr.arc(8.0, 8.0, 5.0, -0.8, 0.8);
            } else {
                line(cr, &[(10.0, 5.5), (15.0, 10.5)]);
                line(cr, &[(15.0, 5.5), (10.0, 10.5)]);
            }
        }
        Icon::Home => {
            line(cr, &[(1.0, 8.5), (8.0, 2.5), (15.0, 8.5)]);
            line(cr, &[(4.0, 7.0), (4.0, 13.0), (12.0, 13.0), (12.0, 7.0)]);
        }
    }
    let _ = cr.stroke();
}

fn line(cr: &gtk::cairo::Context, pts: &[(f64, f64)]) {
    cr.new_sub_path();
    for &(x, y) in pts {
        cr.line_to(x, y);
    }
}

/// Fills a shape at once, keeping the pending outline path out of it.
fn solid(cr: &gtk::cairo::Context, pts: &[(f64, f64)]) {
    let _ = cr.stroke();
    line(cr, pts);
    let _ = cr.fill();
}

fn block(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64) {
    solid(cr, &[(x, y), (x + w, y), (x + w, y + h), (x, y + h)]);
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

#[cfg(test)]
#[path = "menu_icons_tests.rs"]
mod menu_icons_tests;
