//! Mode select and the mode's intro page (DESIGN.md 8.3): the nine modes with their descriptions and bests; then
//! one mode's description, its variants as chips, its options, whose board the run counts on, the best on this board,
//! and Start (the coach's: the program a run plays now and how its keys read, 7.13).

use game_core::ENGINE_VERSION;
use game_play::modes::{mode, modes, short_description, Metric, ModeId};
use game_play::records::{BoardKey, RuleSet};
use game_play::settings::{setting_defs, Page};

use crate::abi::Host;
use crate::screens::records::best_line;
use crate::screens::settings::{setting_item, setting_open, setting_step};
use crate::screens::{play, Screen};
use crate::text::{play_or, text, Str};
use crate::ui::{Ev, Item};
use crate::App;

/// A mode's plain description (from `game-play`'s strings).
pub fn description(app: &App, m: ModeId) -> &'static str {
    play_or(app.lang, mode(m).description, "")
}

/// The board a run of `m` would count on now.
pub fn board_now(app: &App, m: ModeId) -> BoardKey {
    let s = &app.save.settings;
    BoardKey { mode: m, variant: play::variant_of(s, m), rules: s.rule_set(m, ENGINE_VERSION) }
}

/// The line that says whose board a run counts on.
pub fn rules_line(r: RuleSet) -> Str {
    match r {
        RuleSet::Standard => Str::StandardRules,
        RuleSet::Arcade => Str::ArcadeRules,
        RuleSet::Custom => Str::CustomRules,
    }
}

/// Two items a mode: its row, and its description with the best under it.
pub fn select_items(app: &App) -> Vec<Item> {
    let mut v = Vec::with_capacity(16);
    for info in modes() {
        v.push(Item::row(play::mode_name(app.lang, info.id)));
        let mut line = play_or(app.lang, short_description(info.id), "").to_string();
        if let Some(best) = best_line(app, board_now(app, info.id)) {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(&best);
        }
        v.push(Item::small(line).centred());
    }
    v
}

pub fn select_on(app: &mut App, _host: &mut dyn Host, ev: Ev) -> i32 {
    match ev {
        Ev::Act(i) => {
            let Some(m) = ModeId::from_index((i / 2) as u8) else { return 0 };
            app.mode = m;
            // (the intro opens on Start)
            app.pos[Screen::ModeIntro as usize] = crate::ui::Pos::PRIMARY;
            app.go(Screen::ModeIntro);
            1
        }
        Ev::Back => {
            app.go(Screen::Title);
            1
        }
        _ => 0,
    }
}

/// What each item of the intro page is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Words,
    Variants,
    Option(game_play::settings::SettingId),
    Start,
}

fn intro_parts(app: &App) -> Vec<Part> {
    let m = app.mode;
    let info = mode(m);
    let mut v = vec![Part::Words];
    if info.variants.len() > 1 {
        v.push(Part::Variants);
    }
    let variant = play::variant_setting(m);
    for d in setting_defs() {
        if d.page == Page::Mode(m) && Some(d.id) != variant {
            v.push(Part::Option(d.id));
        }
    }
    // (whose board a record would go to and the best on it, where the mode keeps records; the coach has its own words)
    if info.metric != Metric::None || m == ModeId::Escuela {
        v.push(Part::Words);
        v.push(Part::Words);
    }
    v.push(Part::Start);
    v
}

/// A variant's label, or its number while `game-play` has no words for it.
pub fn variant_label(app: &App, m: ModeId, k: usize) -> String {
    let info = mode(m);
    match info.variants.get(k) {
        Some(v) => {
            let s = play_or(app.lang, v.label, "");
            if s.is_empty() {
                crate::render::digits::Num::of_u64(k as u64 + 1).as_str().to_string()
            } else {
                s.to_string()
            }
        }
        None => String::new(),
    }
}

pub fn intro_items(app: &App) -> Vec<Item> {
    let m = app.mode;
    let info = mode(m);
    let lang = app.lang;
    let parts = intro_parts(app);
    let mut v = Vec::with_capacity(parts.len());
    let mut words_seen = 0;
    for p in parts {
        match p {
            Part::Words => {
                words_seen += 1;
                match words_seen {
                    1 => {
                        let mut d = description(app, m).to_string();
                        if !info.fixed.is_empty() {
                            let names: Vec<String> = info
                                .fixed
                                .iter()
                                .map(|&id| {
                                    crate::screens::settings::setting_label(lang, game_play::settings::setting_def(id))
                                })
                                .collect();
                            if !d.is_empty() {
                                d.push('\n');
                            }
                            d.push_str(&format!("{}: {}.", names.join(", "), text(lang, Str::SetByMode)));
                        }
                        v.push(Item::note(d).centred());
                    }
                    // (the coach: the program a run would play now, and how its keys read and count; it has no
                    // records)
                    2 if m == ModeId::Escuela => {
                        let rules = app.save.settings.rules();
                        let line = crate::coach::program_line(lang, app.save.coach.book(&rules));
                        v.push(Item::small(line).centred());
                    }
                    3 if m == ModeId::Escuela => {
                        let arcade = app.save.settings.arcade();
                        v.push(Item::small(text(lang, if arcade { Str::CoachHelpArcade } else { Str::CoachHelp })));
                    }
                    2 => v.push(Item::small(text(lang, rules_line(board_now(app, m).rules))).centred()),
                    _ => {
                        let best =
                            best_line(app, board_now(app, m)).unwrap_or_else(|| text(lang, Str::NoRecord).into());
                        v.push(Item::small(best).centred());
                    }
                }
            }
            Part::Variants => {
                let chips = (0..info.variants.len()).map(|k| variant_label(app, m, k)).collect();
                let sel = play::variant_of(&app.save.settings, m) as usize;
                v.push(Item::chips("", chips, Some(sel)));
            }
            Part::Option(id) => v.push(setting_item(app, game_play::settings::setting_def(id))),
            Part::Start => v.push(Item::button(text(lang, Str::Start), true)),
        }
    }
    v
}

pub fn intro_on(app: &mut App, host: &mut dyn Host, ev: Ev) -> i32 {
    let parts = intro_parts(app);
    let m = app.mode;
    match ev {
        Ev::Back => {
            if app.dirty {
                crate::persist::write(host, &mut app.save);
                app.dirty = false;
            }
            app.go(Screen::ModeSelect);
            1
        }
        Ev::Act(i) | Ev::Step(i, _) | Ev::Big(i, _) | Ev::Part(i, _) => match parts.get(i) {
            Some(Part::Start) => {
                if app.dirty {
                    // (the save is written before the run is live: never during it)
                    crate::persist::write(host, &mut app.save);
                    app.dirty = false;
                }
                play::start(app, host, m);
                1
            }
            Some(Part::Variants) => {
                let Some(id) = play::variant_setting(m) else { return 0 };
                let n = mode(m).variants.len() as i32;
                let cur = play::variant_of(&app.save.settings, m) as i32;
                let to = match ev {
                    Ev::Part(_, k) => k as i32,
                    Ev::Step(_, d) => (cur + d).rem_euclid(n),
                    _ => (cur + 1).rem_euclid(n),
                };
                app.save.settings.set(id, to as u32);
                app.dirty = true;
                1
            }
            Some(Part::Option(id)) if setting_open(app, *id, ev, Screen::ModeIntro) => 1,
            Some(Part::Option(id)) if setting_step(app, *id, ev) => {
                app.dirty = true;
                1
            }
            _ => 0,
        },
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mode_has_an_intro_that_ends_on_start() {
        let mut app = App::new();
        for m in ModeId::ALL {
            app.mode = m;
            let items = intro_items(&app);
            assert!(matches!(items.last().map(|i| &i.kind), Some(crate::ui::Kind::Button { primary: true })));
            assert_eq!(items.len(), intro_parts(&app).len());
            // (the options on the page are the mode's own, the variant as chips)
            let options = items.iter().filter(|i| i.focusable()).count();
            let variants = usize::from(mode(m).variants.len() > 1);
            let want = mode(m).options.len() - usize::from(play::variant_setting(m).is_some()) + variants + 1;
            assert_eq!(options, want, "{m:?}");
        }
        assert_eq!(select_items(&app).len(), 2 * ModeId::ALL.len());
    }
}
