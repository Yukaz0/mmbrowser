use super::*;
use gtk::cairo::{Context, Format, ImageSurface};

const ALL: [Icon; 31] = [
    Icon::Keyboard,
    Icon::Export,
    Icon::Shield,
    Icon::Private,
    Icon::Tabs,
    Icon::Undo,
    Icon::Code,
    Icon::Braces,
    Icon::Reader,
    Icon::Contrast,
    Icon::Activity,
    Icon::NoImage,
    Icon::Pin,
    Icon::Home,
    Icon::Back,
    Icon::Forward,
    Icon::Reload,
    Icon::Plus,
    Icon::Close,
    Icon::Split,
    Icon::Menu,
    Icon::Sidebar,
    Icon::Bookmark,
    Icon::Key,
    Icon::Search,
    Icon::History,
    Icon::Download,
    Icon::Print,
    Icon::Gear,
    Icon::Volume,
    Icon::Muted,
];

fn pixels(icon: Icon) -> Vec<u8> {
    let mut surface = ImageSurface::create(Format::ARgb32, SIZE, SIZE).unwrap();
    let cr = Context::new(&surface).unwrap();
    draw(&cr, icon);
    drop(cr);
    let data = surface.data().unwrap().to_vec();
    data
}

#[test]
fn every_icon_looks_different() {
    let drawn: Vec<_> = ALL.iter().map(|i| pixels(*i)).collect();
    for a in 0..drawn.len() {
        assert!(drawn[a].iter().any(|p| *p != 0), "icon {a} is empty");
        for b in 0..a {
            let differing = drawn[a]
                .chunks(4)
                .zip(drawn[b].chunks(4))
                .filter(|(x, y)| x[3].abs_diff(y[3]) > 100)
                .count();
            assert!(
                differing >= 16,
                "icons {b} and {a} differ in {differing} px"
            );
        }
    }
}

#[test]
fn menu_uses_each_icon_once() {
    let mut used: Vec<&str> = include_str!("burger.rs")
        .split("Icon::")
        .skip(1)
        .filter_map(|s| s.split(|c: char| !c.is_alphanumeric()).next())
        .collect();
    let total = used.len();
    used.sort_unstable();
    used.dedup();
    assert!(total > 15);
    assert_eq!(used.len(), total, "an icon is used for two menu items");
}
