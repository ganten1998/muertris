# Device test

The owner's checklist for a build on a device (DESIGN.md 8.9). Sessions build and test natively and in
`host-sim`; only the owner installs. Tick each line on each device tried: Kindle Scribe (portrait and landscape)
and Supernote Manta at least.

## Install

- [ ] `make check` passed on the commit being tried (or at least `make pack`).
- [ ] Grimoire's Developer mode is on (Settings > System).
- [ ] Copy `dist/muertris/` into the device's `grimoire/packages/import/` (on a Kindle
      `/mnt/us/grimoire/packages/import/`), open the Package Store, and install Muertris from the import list.
- [ ] Muertris opens on its Title: the Gotico wordmark (its M two lancets glazed in gray, a swash of jewels under
      it, the middle jewel in the middle of the screen), a double rule, the rows, all in the ornate frame (an iron
      boss at each corner, papel picado scallops, a marigold at the top and the foot) and centred on the screen
      both ways, the marigold wallpaper around it in light gray, and the screen border along the screen's edges
      (Verja, a wrought-iron gate, by default). No status bar. The
      rows, and every menu's buttons and rows (Settings, the mode list, Pause, Results), are short and centred,
      each label centred in its box, with no icons; rows with a switch and the selects keep the column's width.
- [ ] Every menu and panel is one framed block centred on the screen, in portrait and in landscape: Settings and
      each of its pages, the mode list, an intro, Results, Records, Help, About, Controls, a key capture, the
      number pad, the pause card. A long list keeps its pages (the pager at the block's foot) and the frame does
      not jump as the pages turn.
- [ ] In play the header shows the mode's name in the game's pixel capitals (the same letters as TIME and the
      clear words), not the theme's blackletter.
- [ ] The icon in the launcher is the marigold. Nowhere in the game is there a skull or a bone.

## Keys and controllers

With Settings > Shortcuts **on** (on a Kindle, Grimoire reads a keyboard or a controller only then):

- [ ] Keyboard, menus: arrows move, Enter, keypad Enter and Space choose, Backspace goes back, Page Up and Page
      Down jump or take a number's big step.
- [ ] Keyboard, play: Left, Right, Down, Space, Up or X, Z, A, C, F1 or P, R held, as Help says.
- [ ] A controller: the D-pad moves in menus and play, South chooses, East goes back, Start pauses, Select held
      restarts, the face and shoulder buttons do what Settings > Controls shows.
- [ ] Settings > Controls: change a key, press it again to clear it, bind a key used elsewhere (a toast says it
      moved), let the capture time out (6 s, nothing changes), Reset to defaults.
- [ ] Shift and Ctrl alone do nothing (Grimoire does not pass a lone modifier yet: DESIGN.md 12.1). C holds and Z
      rotates left.
- [ ] A Bluetooth keyboard or controller: note whether it pairs on this Grimoire. Some pair only with Grimoire 2.4
      or later (Help says so); on 2.3 a USB or 2.4 GHz dongle keyboard is the fallback.
- [ ] Two keys on one action: bind X and Up both to Rotate right, roll from one to the other (press X, press Up,
      let X go): the piece turns twice, once a press.
- [ ] A lost release: hold Left on a controller and switch the controller off (or pull a USB keyboard) while it is
      held; switch it back on. The piece may slide on; one press and release of Left (or Pause and Resume) stops
      it. Within 2 s of the lost press that press moves nothing itself (it is taken as a key repeat); later it is
      a new press and moves a column.
- [ ] Typed milliseconds (0.3.0): on Settings > Handling, DAS, ARR and DCD show a field with "300 ms" and the like,
      and Left and Right do nothing there. Enter (or South, or a tap) opens the number pad on the setting's
      value; type 185 on the keyboard and press Enter: DAS reads "185 ms (12 frames)". Type a digit on the page itself: the
      pad opens with that digit. Type 20 and press Enter: "Out of range: 50 to 500 ms" and the pad stays; Esc
      leaves the value as it was. With a controller: the D-pad moves over the keys, South presses one, West
      deletes, Start sets the value, East cancels. By touch: tap the digits and OK; tap the field to empty it.
      The same on Rules (lock delay, entry delay, line clear delay) and Screen (pace).
- [ ] Handling at the defaults (0.3.7: DAS 100 ms, six frames, ARR instant; a save still at its version's
      defaults, 0.3.4's 70 and 0, 0.3.3's 100 and 10 or 0.2.1's 300 and 100, takes them once): the DAS field
      reads "100 ms (6 frames)". A quick tap of Left or Right moves one column, however fast the taps come; held
      past about a tenth of a second, the piece goes to the wall. Type 70: the field reads "70 ms (5 frames)".
- [ ] Settings > Handling > Tap meter (0.3.8): with no run kept it says to play one. Play a run with quick taps
      and changes of direction, then open it: "In play, the longest of N taps", the slips if any ("Slides let go
      at once and taken back"), and "DAS 100 ms (6 frames) is longer than every tap", or how many taps are as long
      as DAS. "Set DAS to ..." sets the shortest DAS longer than every tap and slip in play (the focus is on it:
      Enter sets it); then a run at that DAS: no tap slides, no slam when changing direction. Taps of Left and
      Right made on the meter show small (in ms, the newest eight) and change nothing offered; Clear the taps
      empties them; Esc goes back to Handling.
- [ ] The Tap meter with a run whose keys were read ten times a second (0.3.14): "Saved runs left out: N. Their keys
      reached the game late and in groups, so how long each tap lasted is not known.", no "Set DAS to" while no other
      run is saved, and with one, a DAS from its taps alone. On a device whose keyboard is read as its keys come, the
      line is not there.
- [ ] On the desktop (Grimoire answering its display's frame): play moves as smoothly as the display refreshes,
      whatever Screen pace says; no pulse mark under the stats; Screen clean never pauses play; menus show their
      shading at once.
- [ ] Quick double and triple taps of Left or Right at DAS 80 (0.3.5): each tap moves one column, none slides
      to the wall, on the Kindle too; a hold of a quarter second still slides.
- [ ] With Grimoire 2.5.0 (keys timed by the host, 0.3.6): the same taps and holds come out the same on the
      Kindle as on the desktop, at the same DAS.
- [ ] A direction pressed during the countdown or an entry delay and still held as the piece appears moves it one
      column as it appears (then to the wall once DAS is past); one let go before the piece appears moves
      nothing.
- [ ] A key held down does not move the piece faster than DAS and ARR say, on every keyboard tried (a host that
      passed the system's key repeat on would show here as a column a repeat).

With Settings > Shortcuts **off**:

- [ ] Note what still reaches the game (on a Kindle: nothing from a keyboard or a controller is expected).

## Leaving and coming back

- [ ] Esc in play leaves the app. Open it again: the Title offers Continue; Continue opens the run on the pause
      screen as it was (board, next, hold, time), and Resume plays on.
- [ ] The two-finger swipe does the same.
- [ ] Pause, then leave from the pause screen: the same.
- [ ] Pause and move the focus to Quit to menu: only Quit to menu is filled black, Resume is drawn plain. Resume,
      pause again: the card opens on Resume. On an intro, with the focus on an option, Start is plain; on the
      results, only the focused button is filled.
- [ ] On an intro with the focus on Start, the chosen variant is a plain chip with a bar under its label; up to
      the variants, that chip alone is filled. On Records only the line with the focus has a filled chip. Play a
      run that makes the board, Again, then one that does not (top out a race): both results open on Again.
- [ ] Results on a window too small for them on one page (a desktop window of about 1200 x 900, if this Grimoire
      has one; the devices' screens show them on one): they open on the result's page (the end in words, the
      time, "New best!" or the place) with no button filled, and Enter or R plays again. Every page sits in the
      middle of the frame, as far under the rule as over the pager, the short ones too. Down goes on to the
      statistics and Again, then Watch replay, Records and Menu; Up from Again comes back to the result's page.
- [ ] Sleep the device mid-run and wake it: the run waits on the pause screen, nothing was played while asleep.
- [ ] Leave from the Title (the Leave row): the app closes; settings changed before are still there next time.

## The panel

Play a few minutes at each pace (Settings > Screen > Pace) on the Scribe and on the Manta:

- [ ] Pace 150: do moves arrive in bursts (several steps at once after a stall)? Then the pace is too low for
      this device.
- [ ] Pace 200 (the default).
- [ ] Pace 250.
- [ ] Pace 50 (0.2.2) on the Manta with a Grimoire that lets apps ask for passes 50 ms apart (Grimoire #542: kit
      metric 52 answers 50). Passes come about every 60 ms and the board may change in each: do moves look
      smoother than at 100, or does the board fall behind the keys (its refreshes queuing) or arrive in bursts?
      Then 100 or 150 suits this panel better. Note which.
- [ ] Pace 50 on the Manta, as above, right after a clear under a stack of 7 rows or more, and in Tierra as the
      rubble rises under a tall stack: does the next move lag (the piece shows late after its key), more than at
      100? A board change that tall is a large frame the panel takes 180 ms over, and at 50 the next one or two
      board passes come while it shows (DESIGN.md 8.5 rule 2). Note which pace lags.
- [ ] Pace 50 on the Scribe, or on a Grimoire without #542: it plays exactly as 100 (the setting shows 50, the
      passes come about every 120 ms).
- [ ] No full-screen flash during play.
- [ ] The pass gap: with Grimoire's app status readable (the `app.status` query, or its log), the play line shows
      `gap=` (ms between the last two passes). Note the usual values during play: at pace 100 and above about 100
      to 140, at pace 50 on a Grimoire whose floor is 50 about 50 to 90; either keeps every refresh fast. Above
      150 the chain is lost and refreshes go Ui (gray flashes, a Full every 30th).
- [ ] Clear words mid-run (Quad, a twist, Streak, Combo, Clean board): black capitals, no gray smear left after
      they clear 1.5 s later; Spanish "CUÁDRUPLE" shows its accent.
- [ ] Pausing cleans the screen (one clean of the parts that changed) within a second or so.
- [ ] Ghosting: 40 lines with Screen clean at pauses only; then with it every 10 lines. Note how the board looks
      after each, and that each rest comes right at the clear that passes 10, 20, 30 (the key pressed just after
      it is not played).
- [ ] The pulse marks (small squares low in the left column) change while nothing else does, and the panel
      never cleans in the middle of play.
- [ ] On a Grimoire that holds the clean (0.3.14; kit metric 53 answers 1, DESIGN.md 8.5 rule 5): the marks stand still
      after the first half second of a run and after each pause. Turn Settings > Looks > Time off, let a piece hang still for
      five seconds: nothing flashes, and the next key shows at once. Then a minute of play with no pause: no flash of
      the board, and no key slower than the ones before it.
- [ ] The same, for a run of more than six minutes with no pause and no rest: nothing flashes at any time.
- [ ] The same Grimoire at Screen pace 200: a direction held shows the piece at the wall as soon as the slide comes,
      as at 100. At 100, as before.
- [ ] The same Grimoire with Keep the board fast off: the board is cleaned while a piece hangs still, as before.
- [ ] The well has no background (0.3.0's finish). Start a run with Settings > Looks > Grid on Lines, then Dots,
      then None: for the second before the first piece the well is bare (only the grid's lines or dots; Next
      shows the coming pieces and TIME reads 0:00), with no mark in its middle; when the first piece comes, nothing
      is left behind it anywhere in the well, at once and in every pass after.
- [ ] The first pass (0.3.10, DESIGN.md 8.4): play that begins or goes on from a pass at full depth shows the
      well without the piece and its ghost for that pass, and they come with the next fast one, about 0.4 s later;
      the clock (TIME) and gravity wait until then. Those passes: a resume from the pause screen (Continue from the
      Title comes back that way too), a run started or played again with Settings > General > Countdown off, and
      the replay of such a run. Check that the piece appears where it was (nothing fell while it was unseen), and
      that no trace of the piece or its ghost stays where they first showed once they move, with Settings >
      Screen > Keep the board fast on and off.
- [ ] With Settings > Screen > Keep the board fast off: start a race and resume one from the pause screen; play
      draws as it goes (until 0.3.10 the screen stood still after the first pass, the game going on unseen).
- [ ] The end banner: end a race at its goal ("¡Meta!"), top one out ("Fin"), and let Vela's candle burn down
      ("¡Tiempo!"). A band of paper as wide as the well crosses its middle, with a double rule
      near its top and its foot, a marigold on each with paper between its petals and the blocks beyond the band,
      and the word centred in it both ways; it never covers the header or the side columns, and its edges fall
      between rows (no sliver of a block along them). It shows
      clean (the panel cleans the part play wore once, soon after it appears), stands about 2.5 s, then the
      results come, centred on the screen. In portrait and in landscape, at both field heights and with hold in
      each place.

## Looks

- [ ] Every skin (Tones, Hollow, Dotted, Symbols, Solid) is legible at the default board size and at the
      smallest. In Symbols each piece shows its own mark (I three stripes, O a ring, T a plus, S a diamond, Z a
      triangle, J two checked quarters, L four dots): tell them apart at a glance, on the board and in Next.
- [ ] Hold size (Small, Standard, Large, As the board) and Hold place (Left, top; Left, bottom; Right, above
      Next; Right, below Next) in Settings > Looks: each draws hold where it says, at its size, nothing
      overlapping the board, the statistics, Next or the pause mark, in portrait and landscape.
- [ ] Next size (0.3.2, Settings > Looks): Standard (the default, as in 0.3.1), Large, Larger, As the board. Set
      Rules > Previews to 6 and play a run at each size, glancing at Next from the corner of your eye while you
      watch the board: say which size you can read there without looking over, and whether a larger one crowds
      the screen. Try Larger and As the board with each Hold place, in portrait and landscape: all six pieces show,
      nothing overlaps the clear words, hold or the pause mark; where the column is short the later pieces come
      smaller than the first.
- [ ] Entry above the field (0.3.2). Stack up the middle until there is one empty row at the top, then let an O
      (or any piece) come: it enters over the well's top edge, drawn in the two rows over the frame, with its
      ghost on the stack, and the run goes on (0.3.1 said Fin there). Move it aside and drop it. A piece that
      locks with a cell still over the top ends the run with Fin; one that clears lines and comes back under
      the top plays on. The rows over the well never smudge the frame or the header, and an initial rotation
      or hold still works as a piece enters there. Note whether the entry feels right or too high.
- [ ] Wallpaper (Settings > Looks): None, Marigolds, Papel picado, Candles, Talavera tiles, Petals. Each is a
      light gray pattern around the menus' block, the same on both sides and as many rows over it as under it;
      none on the pause card or in play. Right after a run ends or after a pause from play the wallpaper may come
      a moment (about 2 s) after the menu, in one more refresh; it never shows as black specks.
- [ ] Screen border (Settings > Looks): Verja (the default), Catedral, Tracería, None. The border runs along the
      screen's edges on every menu and panel (the Title, the lists, every settings page, an intro, Results,
      Records, Help, About, Controls, a key capture, the number pad), around the wallpaper, with no gap and no
      overlap anywhere along it, the same on both sides; never in play or on the pause card. With a border, the
      menus' frame has the border's small ornament at its corners in place of the Talavera tiles (Tracería's a
      ring with a clear middle, the frame's rules running into it); with None every menu looks as it did in
      0.3.0. Moving the focus never refreshes the border (nothing flashes along the edges). Catedral's glass,
      columns and corner roses are gray: right after a run ends or after a pause from play they may come a moment
      (about 2 s) after the menu, as the wallpaper does, and never show as black specks. In portrait and in
      landscape every block stays centred inside the border; on a small screen a long list may have a page more,
      and no page opens on a setting's help line (Screen border's help stands under it). Note which border reads
      best on each device.
- [ ] Garbage rows (Cripta) read apart from the pieces in every skin.
- [ ] Ghost styles (Outline, Dots, Corners) and grids (None, Dots, Lines).
- [ ] Light on dark (Settings > Looks): play, pause card, the end banner.
- [ ] Both field heights (22 and 24 rows; 0.3.11: Settings > Rules > Field height offers these two, 22 first).
- [ ] The height carried over (0.3.11, engine 7). Installed over 0.3.10 with Field height at 20 rows, the setting
      reads 22 rows and a new run shows 22 rows; at 24 it stays 24. A replay kept from 0.3.9 or 0.3.10 at 20 rows
      still plays back on its 20 rows to its end.
- [ ] Landscape on the Scribe: the board, hold, next and stats all fit, nothing overlaps the pause mark.

## Modes, records, replays

- [ ] Each of the nine modes starts from its intro page with its variant chips and options.
- [ ] A Carrera 40-line race ends with the results: the time, the statistics, a new best; Again (and R) plays
      again.
- [ ] The record shows on Records with its date; Watch replay plays the run back as it was.
- [ ] Changing a rule (Settings > Rules) moves the next record to the custom board, and the intro page says so.
- [ ] Spanish (Settings > General > Language): every screen reads in Spanish.

## The Arcade style (0.3.13)

Settings > Handling > Control style, Arcade. On the Manta and the Kindle Scribe, with a keyboard, then a controller,
Vigilia first, with the DAS, ARR and soft drop you play the Standard style with.
- [ ] **It is as fast as Standard.** The pieces slide, fall and follow each other exactly as they do in the Standard
      style. Change DAS, ARR, the soft drop factor and the lock delay with Arcade chosen: the next run has each.
- [ ] **The drop key, then soft drop.** Hard drop takes the piece to the floor and does not lock it; it can still
      slide and turn there. Soft drop on it locks it at once. Held, the drop key keeps the piece down when it slides
      off a ledge. Both work while a direction is held.
- [ ] Soft drop held falls at your soft drop speed, locks the piece as it lands, and goes on to the next one. Does that
      ever cost a piece you did not mean to drop? If so, at which level and soft drop factor?
- [ ] With the soft drop factor at Instant, soft drop held locks one piece; the next goes to the floor and does not
      lock until soft drop is let go or pressed again (or its lock delay runs out). The same in Catrina, and wherever a
      piece is on the stack within a tenth of a second: in Vigilia at 20 x from level 9, sooner over a high stack. A
      normal tap of soft drop locks one piece everywhere.
- [ ] **The turns.** T, J, L, S and Z enter with their flat side up; a turn on the floor never lifts a piece. The 180
      key turns left, as Rotate left does. By a wall or the stack a turn moves the piece one column at most, right
      before left, never up or down.
- [ ] Next and Hold show the T, the J and the L with the flat side up, as they enter.
- [ ] Settings > Rules: 180 rotation and Kicks read as words with "(Arcade)" and cannot be changed; every other row can,
      and the Tap meter is there on Handling. Back in the Standard style the two are what they were.
- [ ] The intro says "Arcade rules: records go to the Arcade board"; the results the same; Records has Standard,
      Arcade and Custom. A changed DAS does not make an Arcade run custom; a changed lock delay, or Previews at 3, does.
- [ ] Finesse counts in the Arcade style too: the drop key then soft drop is clean, and so is soft drop alone.
- [ ] Late in a climb, in either style, pieces with too little time for their fewest keys are not judged: the count
      stands still from about level 17, sooner over a high stack. The results say of how many pieces the percent is
      ("finesse 97% of 180").
- [ ] The Tap meter reads the taps of Arcade runs as well.
- [ ] Leave the app in the middle of an Arcade run and come back: Continue goes on as it was. An Arcade run left by
      0.3.11 goes on in its old way, with no finesse shown; one left by 0.3.12 is gone, in either style.
- [ ] Watch replay plays an Arcade run back as it was; one kept from 0.3.11 plays back in its old way. Records made
      with 0.3.12 are still listed, gray, with no replay to watch.
- [ ] Taller, in both styles: hold soft drop as a piece comes in, let go, then undo: the piece stands at the top and
      falls by itself only as the gravity has it.
- [ ] Standard: as before in everything.

## The finesse coach (Escuela, 0.3.10)

On the Kindle Scribe (portrait and landscape, a keyboard, then a controller) and on the Manta:
- [ ] The intro (the last mode) says "Every spot in order, from drill 1/162." and how keys read and count; Gravity
      None by default; Hold, Initial hold, Randomizer and Ghost are set by the mode.
- [ ] Start: the long piece enters with no ghost under it (Settings > Look > Ghost on, in each style: still none);
      a dashed outline in the well shows where it goes (pure black); under NEXT, the caption KEYS and the keys as Settings > Controls names them
      (arrows for the arrow keys, "|" on the side of a key held to the wall: "|← Space"), readable at arm's length.
- [ ] Play a drill with the keys shown: the result line says "Fewest keys", the board empties, the next drill's
      outline and keys come. DRILL and FEWEST count up in the stats column.
- [ ] Play one with a stray tap (left, then right, then the keys): "4 keys, fewest 2:" and the right keys under
      it. Drop one where it enters when its place is elsewhere: "Wrong spot:" and the right keys.
- [ ] Hold a direction to the wall for a "|" key: it counts as one key. Press two keys at once: they count as two.
- [ ] On a controller: the keys shown turn to the controller's names (D-pad arrows, East, South, West) after its
      first key, and back to the keyboard's after a key there.
- [ ] Settings > Rules > Rotate 180 off, then on: a flipped T drill shows two turns, then one.
- [ ] Control style Arcade: every drill ends with the drop key then soft drop ("Space ↓"), one key more;
      soft drop held alone is as right. The program starts from drill 1: the style keeps its own book, and back in
      the Standard style the program is where it was.
- [ ] The key line and the result line stay in their place outside the well; between drills only the piece and
      the outline change in the well, with no flash and no trace of the last outline.
- [ ] Pause, Quit to menu: the intro's line moves on ("from drill 9/162" after eight drills). Leave the app in
      the middle of a drill and come back: Continue resumes the drill with its keys and count.
- [ ] Play the whole program (or Restart near its end): the results show the drills with the fewest keys, the
      time, keys a piece and "Most missed:" with up to three places and their keys. Again: the intro said "Your
      most missed spots first", and those drills come first.
- [ ] Spanish: "Escuela", "Entrenador de finesse", TECLAS, the result lines in Spanish.

## Report

For each device: the Grimoire version, the pace that felt right, anything that flashed, lagged, ghosted, or did
not fit.
