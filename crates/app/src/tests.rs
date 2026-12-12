//! The app's screens driven through `RecHost`: navigation, key routing, the pacer in play, budgets, the save.

use crate::abi::RecHost;
use crate::App;

#[test]
fn the_title_draws() {
    let mut h = RecHost::new(1860, 2402);
    let mut app = App::new();
    app.draw(&mut h, 1860, 2402);
    assert!(h.status_line.starts_with("screen=title"));
}
