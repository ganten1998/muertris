//! About (DESIGN.md 8.3): the name, version, author, repository and license, and the Grimoire kit it runs on.

use crate::abi::Host;
use crate::brand;
use crate::text::{text, Str};
use crate::ui::{Ev, Item};
use crate::App;

pub fn items(app: &App, host: &mut dyn Host) -> Vec<Item> {
    let l = app.lang;
    let mut buf = [0u8; 64];
    let n = host.kit_version(&mut buf).min(buf.len());
    let version = core::str::from_utf8(&buf[..n]).unwrap_or("");
    let level = host.kit_level();
    vec![
        Item::big(brand::NAME),
        Item::note(format!("{} {}", text(l, Str::Version), brand::VERSION)).centred(),
        Item::note(text(l, Str::AboutText)).centred(),
        Item::small(format!("{}: {}", text(l, Str::Author), brand::AUTHOR)).centred(),
        Item::small(format!("{}: {}", text(l, Str::Repository), brand::REPOSITORY)).centred(),
        Item::small(format!("{}: GPL-3.0-or-later", text(l, Str::License))).centred(),
        Item::small(format!("{} {} \u{b7} {} {}", text(l, Str::Grimoire), version, text(l, Str::KitLevel), level))
            .centred(),
    ]
}

pub fn on(app: &mut App, _host: &mut dyn Host, ev: Ev) -> i32 {
    match ev {
        Ev::Back | Ev::Act(_) => {
            app.go(app.about_from);
            1
        }
        _ => 0,
    }
}
