//! The pause screen (DESIGN.md 8.3): a card over the board as it was, with Resume, Restart and Quit to menu, and
//! the controls in a line. Pause again resumes. Its passes are owed by keys, refreshed as Grimoire's screens are,
//! and ask for nothing: the host cleans what play's fast refreshes left.

use crate::abi::{flags, role, Host};
use crate::screens::{play, Screen};
use crate::text::{text, Str};
use crate::ui::{self, Ev, Item, Pos, Sizes};
use crate::App;

const RESUME: usize = 0;
const RESTART: usize = 1;
const QUIT: usize = 2;

pub fn items(app: &App) -> Vec<Item> {
    let l = app.lang;
    vec![
        Item::button(text(l, Str::Resume), true),
        Item::button(text(l, Str::Restart), false),
        Item::button(text(l, Str::QuitToMenu), false),
        Item::small(text(l, Str::PauseKeys)).centred(),
    ]
}

pub fn draw(app: &mut App, host: &mut dyn Host, w: i32, h: i32) {
    let Some(run) = &mut app.run else {
        app.go(Screen::Title);
        return crate::screens::draw(app, host, w, h);
    };
    play::still(run, host, w, h);
    let run = &*run;
    // The board as play left it (a run resumed from the save has shown nothing yet: its first pass is play's).
    let title = play::mode_name(app.lang, run.session().start().mode).to_uppercase();
    play::paint(host, run, &title, app.lang);
    let s = Sizes::read(host);
    let items = items(app);
    let pos: &mut Pos = &mut app.pos[Screen::Pause as usize];
    ui::settle(&items, pos);
    let cw = (w - 2 * s.margin).min(900);
    let pad = 30;
    let inner = cw - 2 * pad;
    let title_h = s.line_title;
    let pages = ui::paginate(host, &items, inner, 0, h, &s);
    let body: i32 = pages.heights.iter().map(|h| h + s.row_gap).sum();
    let ch = pad + title_h + s.gap + body + pad;
    let (cx, cy) = ((w - cw) / 2, ((h - ch) / 2).max(s.margin));
    // (the card is paper whatever the board's ink, so the kit's elements read as they do everywhere)
    host.fill_rect(cx, cy, cw, ch, 255);
    host.card(cx, cy, cw, ch, 0);
    host.kit_text(cx + pad, cy + pad, inner, title_h, text(app.lang, Str::Paused), role::TITLE, flags::CENTER);
    ui::draw_items(host, &items, pos, &pages, cx + pad, cy + pad + title_h + s.gap, inner, &s);
    app.pages = pages;
}

pub fn on(app: &mut App, host: &mut dyn Host, ev: Ev) -> i32 {
    match ev {
        Ev::Act(RESUME) | Ev::Back => play::resume(app, host),
        Ev::Act(RESTART) => play::restart(app, host),
        Ev::Act(QUIT) => play::quit(app, host),
        _ => return 0,
    }
    1
}
