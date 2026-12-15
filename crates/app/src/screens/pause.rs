//! The pause screen (DESIGN.md 8.3): a card over the board as it was, centred, in the ornate frame (pure ink and
//! paper: a pause pass may be refreshed fast), with Resume, Restart and Quit to menu, and the controls in a line.
//! Pause again resumes. Its passes are owed by keys, refreshed as Grimoire's screens are, and ask for nothing: the
//! host cleans what play's fast refreshes left.

use crate::abi::{flags, role, Host};
use crate::render::layout::Rect;
use crate::screens::{play, Screen};
use crate::text::{text, Str};
use crate::ui::{self, Deco, Ev, Item, Pos, Sizes};
use crate::App;

/// The widest the card's content is.
const CARD_W: i32 = 800;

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

pub fn draw(app: &mut App, host: &mut dyn Host, w: i32, h: i32) -> Option<Rect> {
    let Some(run) = &mut app.run else {
        app.go(Screen::Title);
        crate::screens::draw(app, host, w, h);
        return app.block;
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
    let cw = ui::block_w(w, h, &s).min(CARD_W);
    let title_h = s.line_title;
    let pages = ui::paginate(host, &items, cw, 0, h, &s);
    let n = pages.heights.len() as i32;
    let body: i32 = pages.heights.iter().sum::<i32>() + (n - 1).max(0) * s.row_gap;
    // (the card is paper whatever the board's ink, so the kit's elements read as they do everywhere; its frame is
    // ink and paper alone, and no wallpaper: the board is behind)
    let b = ui::block(w, h, cw, title_h + s.gap + body, &s);
    ui::draw_block(host, &b, Deco::FRAME, &[], true, &s);
    let (x, y) = (b.inner.x, b.inner.y);
    host.kit_text(x, y, cw, title_h, text(app.lang, Str::Paused), role::TITLE, flags::CENTER);
    ui::draw_items(host, &items, pos, &pages, x, y + title_h + s.gap, cw, &s);
    app.pages = pages;
    Some(b.frame)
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
