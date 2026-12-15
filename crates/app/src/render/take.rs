//! The take format of block-character art (DESIGN.md 8.3, 8.8): the cells the logo and the screen borders are
//! drawn from, and the parser of a screen border's take. Standard library alone: the crate's build script includes
//! this file too (`build.rs`), and bakes the border takes in `src/takes/` into the app as runs of cells, so the app
//! parses nothing as it runs (`render::border`).
//!
//! A cell is `c` px wide and twice as tall and falls into four quarters (the left ones `c / 2` wide):
//!
//! - `█` (or `X`) all ink; `▀` its top half, `▄` its bottom half, `▌` its left half, `▐` its right half;
//! - `▘` `▝` `▖` `▗` one quarter in ink: upper left, upper right, lower left, lower right;
//! - `▓` `▒` `░` the whole cell in gray 0x40, 0x80 and 0xC0, the shades;
//! - a space, a `.`, or any other character, paper.
//!
//! A border's take: its name on the first line, its idea on the second, then a line `---` and its sections, each a
//! header in brackets and its rows. A line that starts with `#` is a comment; an empty line at a section's start or
//! end is nothing, a row of spaces a white row of the art; a shorter row is padded with paper.
//!
//! - `[corner]` the top-left corner; the other three corners are its mirrors.
//! - `[top]` one unit of the top edge, as many rows as the corner, repeated between the corners; `[bottom]` (else
//!   the top mirrored top to bottom).
//! - `[left]` one unit of the left edge, as many columns as the corner; `[right]` (else the left mirrored).
//! - `[top-fill]` one column as tall as the corner (else the top's first column), which fills what the top's whole
//!   units leave, split between both ends; the bottom takes it mirrored. `[left-fill]` one row as wide as the
//!   corner (else the left's first row), the same down the sides.
//! - `[top-mid]`, `[bottom-mid]` (else the top's mirrored) and `[side-mid]` (the right takes its mirror):
//!   medallions centred on the edges.
//! - `[block-corner]` the top-left ornament of the centred block's frame, mirrored to its other corners.

/// A quarter of paper.
pub const PAPER: u8 = 255;

/// The grays of a cell's quarters: upper left, upper right, lower left, lower right (`PAPER` for paper).
pub const fn quarters(c: char) -> [u8; 4] {
    const K: u8 = 0;
    const P: u8 = PAPER;
    match c {
        '█' | 'X' => [K, K, K, K],
        '▀' => [K, K, P, P],
        '▄' => [P, P, K, K],
        '▌' => [K, P, K, P],
        '▐' => [P, K, P, K],
        '▘' => [K, P, P, P],
        '▝' => [P, K, P, P],
        '▖' => [P, P, K, P],
        '▗' => [P, P, P, K],
        '▓' => [0x40; 4],
        '▒' => [0x80; 4],
        '░' => [0xC0; 4],
        _ => [P; 4],
    }
}

/// The characters a border's take may use: ink, its halves and quarters, the three shades, and paper.
pub const KNOWN: &str = "█▀▄▌▐▓▒░▖▗▘▝ .X";

/// The character `c` mirrored left to right, as the take format mirrors it (a shape keeps its gray).
pub const fn mirror_char_x(c: char) -> char {
    match c {
        '▌' => '▐',
        '▐' => '▌',
        '▘' => '▝',
        '▝' => '▘',
        '▖' => '▗',
        '▗' => '▖',
        _ => c,
    }
}

/// The character `c` mirrored top to bottom.
pub const fn mirror_char_y(c: char) -> char {
    match c {
        '▀' => '▄',
        '▄' => '▀',
        '▘' => '▖',
        '▖' => '▘',
        '▝' => '▗',
        '▗' => '▝',
        _ => c,
    }
}

/// A cell's quarters mirrored left to right.
pub const fn flip_x(q: [u8; 4]) -> [u8; 4] {
    [q[1], q[0], q[3], q[2]]
}

/// A cell's quarters mirrored top to bottom.
pub const fn flip_y(q: [u8; 4]) -> [u8; 4] {
    [q[2], q[3], q[0], q[1]]
}

/// A run of one gray along a half-row, in quarters from the art's left: [from, to) and its gray.
pub type Run = (u8, u8, u8);

/// The widest art a take may have: its runs count quarters in a byte.
pub const COLS_MAX: usize = 127;

/// Cell art: `cols` x `rows` cells, each its quarters' grays, and the runs of each half-row (paper left out).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Art {
    pub cols: usize,
    pub rows: usize,
    cells: Vec<[u8; 4]>,
    pub runs: Vec<Vec<Run>>,
}

impl Art {
    /// Art from rows of characters (a shorter row padded with paper).
    pub fn from_rows<S: AsRef<str>>(rows: &[S]) -> Art {
        let cols = rows.iter().map(|r| r.as_ref().chars().count()).max().unwrap_or(0);
        let mut cells = Vec::with_capacity(cols * rows.len());
        for r in rows {
            let mut n = 0;
            for c in r.as_ref().chars() {
                cells.push(quarters(c));
                n += 1;
            }
            cells.extend(core::iter::repeat_n([PAPER; 4], cols - n));
        }
        Art::of_cells(cols, rows.len(), cells)
    }

    fn of_cells(cols: usize, rows: usize, cells: Vec<[u8; 4]>) -> Art {
        let mut runs = Vec::with_capacity(2 * rows);
        for hr in 0..2 * rows {
            let (r, half) = (hr / 2, hr % 2);
            let mut out: Vec<Run> = Vec::new();
            for q in 0..2 * cols {
                let g = cells[r * cols + q / 2][half * 2 + q % 2];
                if g == PAPER {
                    continue;
                }
                match out.last_mut() {
                    Some(last) if last.2 == g && last.1 as usize == q => last.1 += 1,
                    _ => out.push((q as u8, q as u8 + 1, g)),
                }
            }
            runs.push(out);
        }
        Art { cols, rows, cells, runs }
    }

    /// The quarters of cell (col, row).
    pub fn at(&self, col: usize, row: usize) -> [u8; 4] {
        self.cells[row * self.cols + col]
    }

    /// Mirrored left to right.
    pub fn mirror_x(&self) -> Art {
        let mut cells = Vec::with_capacity(self.cells.len());
        for r in 0..self.rows {
            for c in (0..self.cols).rev() {
                cells.push(flip_x(self.at(c, r)));
            }
        }
        Art::of_cells(self.cols, self.rows, cells)
    }

    /// Mirrored top to bottom.
    pub fn mirror_y(&self) -> Art {
        let mut cells = Vec::with_capacity(self.cells.len());
        for r in (0..self.rows).rev() {
            for c in 0..self.cols {
                cells.push(flip_y(self.at(c, r)));
            }
        }
        Art::of_cells(self.cols, self.rows, cells)
    }

    /// Column `c` alone.
    fn column(&self, c: usize) -> Art {
        Art::of_cells(1, self.rows, (0..self.rows).map(|r| self.at(c, r)).collect())
    }

    /// Row `r` alone.
    fn row(&self, r: usize) -> Art {
        Art::of_cells(self.cols, 1, (0..self.cols).map(|c| self.at(c, r)).collect())
    }

    /// Whether a cell has a shade.
    pub fn has_shades(&self) -> bool {
        self.cells.iter().flatten().any(|&g| g != 0 && g != PAPER)
    }

    /// Whether any quarter is drawn (ink or a shade).
    pub fn has_ink(&self) -> bool {
        self.runs.iter().any(|r| !r.is_empty())
    }

    /// The paper the art closes in, as art: ink in each quarter of paper that no way through paper, quarter to
    /// quarter side by side, joins to the art's edge (a ring's hollow), paper elsewhere.
    pub fn enclosed(&self) -> Art {
        let (qw, qh) = (2 * self.cols, 2 * self.rows);
        let paper = |x: usize, y: usize| self.at(x / 2, y / 2)[(y % 2) * 2 + x % 2] == PAPER;
        // (the paper an edge's quarters reach, spread to its neighbours)
        let mut open = vec![false; qw * qh];
        let mut todo: Vec<(usize, usize)> = Vec::new();
        for y in 0..qh {
            for x in 0..qw {
                if (x == 0 || y == 0 || x + 1 == qw || y + 1 == qh) && paper(x, y) {
                    open[y * qw + x] = true;
                    todo.push((x, y));
                }
            }
        }
        while let Some((x, y)) = todo.pop() {
            for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if nx < qw && ny < qh && !open[ny * qw + nx] && paper(nx, ny) {
                    open[ny * qw + nx] = true;
                    todo.push((nx, ny));
                }
            }
        }
        let cells = (0..self.rows * self.cols)
            .map(|k| {
                let (r, c) = (k / self.cols, k % self.cols);
                core::array::from_fn(|i| {
                    let (x, y) = (2 * c + i % 2, 2 * r + i / 2);
                    if paper(x, y) && !open[y * qw + x] {
                        0
                    } else {
                        PAPER
                    }
                })
            })
            .collect();
        Art::of_cells(self.cols, self.rows, cells)
    }
}

/// A border's take parsed: its parts, the mirrors made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Take {
    pub name: String,
    pub idea: String,
    /// The corners: top left, top right, bottom left, bottom right.
    pub corners: [Art; 4],
    pub top: Art,
    pub bottom: Art,
    pub left: Art,
    pub right: Art,
    pub top_fill: Art,
    pub bottom_fill: Art,
    pub left_fill: Art,
    pub right_fill: Art,
    /// The medallions: top, bottom, left, right.
    pub mids: [Option<Art>; 4],
    /// The block's corner ornament at its four corners, as `corners`.
    pub block_corners: Option<[Art; 4]>,
    /// The paper each of them closes in (`Art::enclosed`), when it closes any in: drawn as paper before the ornament,
    /// so the frame's rules under it do not show through its hollow.
    pub block_hollows: Option<[Art; 4]>,
}

/// The four mirrors of a top-left art: as it is, then mirrored for the top right, the bottom left, the bottom right.
fn four(a: &Art) -> [Art; 4] {
    [a.clone(), a.mirror_x(), a.mirror_y(), a.mirror_x().mirror_y()]
}

/// A take's sections as written: each header's name and its rows (empty lines at the ends dropped, the rows padded
/// to the widest), with the take's name and idea.
type Sections = (String, String, Vec<(String, Vec<String>)>);

fn sections(text: &str) -> Result<Sections, String> {
    let lines: Vec<&str> = text.split('\n').collect();
    let name = lines.first().map_or("", |l| l.trim()).to_string();
    let idea = lines.get(1).map_or("", |l| l.trim()).to_string();
    let start = lines.iter().position(|l| *l == "---").ok_or("no --- line")?;
    let mut secs: Vec<(String, Vec<String>)> = Vec::new();
    for l in &lines[start + 1..] {
        if l.starts_with('#') {
            continue;
        }
        let s = l.trim();
        let header = s.len() > 2
            && s.starts_with('[')
            && s.ends_with(']')
            && s[1..s.len() - 1].chars().all(|c| c.is_alphanumeric() || c == '-');
        if header {
            let key = s[1..s.len() - 1].to_string();
            secs.retain(|(k, _)| *k != key);
            secs.push((key, Vec::new()));
        } else if let Some((_, rows)) = secs.last_mut() {
            rows.push(l.to_string());
        }
    }
    for (_, rows) in &mut secs {
        while rows.last().is_some_and(|r| r.is_empty()) {
            rows.pop();
        }
        while rows.first().is_some_and(|r| r.is_empty()) {
            rows.remove(0);
        }
        let n = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0);
        for r in rows.iter_mut() {
            let pad = n - r.chars().count();
            r.extend(core::iter::repeat_n(' ', pad));
        }
    }
    Ok((name, idea, secs))
}

/// What is wrong with a take's sections, as the takes' renderer reports it; empty when nothing is.
fn problems(secs: &[(String, Vec<String>)]) -> Vec<String> {
    let get = |k: &str| secs.iter().find(|(n, _)| n == k).map(|(_, r)| r);
    let width = |rows: &Vec<String>| rows.first().map_or(0, |r| r.chars().count());
    let mut out = Vec::new();
    for (k, rows) in secs {
        let mut bad: Vec<char> = rows.iter().flat_map(|r| r.chars()).filter(|c| !KNOWN.contains(*c)).collect();
        bad.sort_unstable();
        bad.dedup();
        if !bad.is_empty() {
            out.push(format!("[{k}] unknown characters {bad:?}"));
        }
        if width(rows) > COLS_MAX {
            out.push(format!("[{k}] is wider than {COLS_MAX} columns"));
        }
    }
    for need in ["corner", "top", "left"] {
        if get(need).is_none_or(|r| r.is_empty() || r[0].is_empty()) {
            out.push(format!("[{need}] is missing"));
        }
    }
    if !out.is_empty() {
        return out;
    }
    let corner = get("corner").expect("checked");
    let (cw, ch) = (width(corner), corner.len());
    let (top, left) = (get("top").expect("checked"), get("left").expect("checked"));
    if top.len() != ch {
        out.push(format!("[top] has {} rows, [corner] {ch}", top.len()));
    }
    if width(left) != cw {
        out.push(format!("[left] is {} columns wide, [corner] {cw}", width(left)));
    }
    if let Some(b) = get("bottom") {
        if b.len() != ch {
            out.push(format!("[bottom] rows {}, want {ch}", b.len()));
        }
    }
    if let Some(r) = get("right") {
        if width(r) != cw {
            out.push(format!("[right] cols {}, want {cw}", width(r)));
        }
    }
    if let Some(f) = get("top-fill") {
        if f.len() != ch || width(f) != 1 {
            out.push("[top-fill] must be 1 column and as many rows as [corner]".to_string());
        }
    }
    if let Some(f) = get("left-fill") {
        if f.len() != 1 || width(f) != cw {
            out.push("[left-fill] must be 1 row and as wide as [corner]".to_string());
        }
    }
    for k in ["top-mid", "bottom-mid", "side-mid", "block-corner"] {
        if get(k).is_some_and(|r| r.is_empty() || width(r) == 0) {
            out.push(format!("[{k}] is empty"));
        }
    }
    out
}

impl Take {
    /// Parses a take; its problems when it has any.
    pub fn parse(text: &str) -> Result<Take, Vec<String>> {
        let (name, idea, secs) = sections(text).map_err(|e| vec![e])?;
        let found = problems(&secs);
        if !found.is_empty() {
            return Err(found);
        }
        let get = |k: &str| secs.iter().find(|(n, _)| n == k).map(|(_, r)| Art::from_rows(r));
        let corner = get("corner").expect("checked");
        let top = get("top").expect("checked");
        let left = get("left").expect("checked");
        let bottom = get("bottom").unwrap_or_else(|| top.mirror_y());
        let right = get("right").unwrap_or_else(|| left.mirror_x());
        let top_fill = get("top-fill").unwrap_or_else(|| top.column(0));
        let left_fill = get("left-fill").unwrap_or_else(|| left.row(0));
        let top_mid = get("top-mid");
        let bottom_mid = get("bottom-mid").or_else(|| top_mid.as_ref().map(Art::mirror_y));
        let side_mid = get("side-mid");
        let side_mid_r = side_mid.as_ref().map(Art::mirror_x);
        let block_corners = get("block-corner").map(|a| four(&a));
        let block_hollows = block_corners.as_ref().map(|c| c.each_ref().map(Art::enclosed)).filter(|h| h[0].has_ink());
        Ok(Take {
            name,
            idea,
            corners: four(&corner),
            bottom_fill: top_fill.mirror_y(),
            right_fill: left_fill.mirror_x(),
            top,
            bottom,
            left,
            right,
            top_fill,
            left_fill,
            mids: [top_mid, bottom_mid, side_mid, side_mid_r],
            block_corners,
            block_hollows,
        })
    }

    /// Whether any part of the band has a shade.
    pub fn band_has_shades(&self) -> bool {
        let edges = [&self.top, &self.bottom, &self.left, &self.right];
        let fills = [&self.top_fill, &self.bottom_fill, &self.left_fill, &self.right_fill];
        self.corners.iter().chain(edges).chain(fills).chain(self.mids.iter().flatten()).any(Art::has_shades)
    }

    /// Whether the block's corner ornament has a shade.
    pub fn corners_have_shades(&self) -> bool {
        self.block_corners.as_ref().is_some_and(|c| c[0].has_shades())
    }

    /// The take as Rust: a `border::Take` named by `border`, a variant of `Border` (the build script's bake).
    pub fn baked(&self, border: &str) -> String {
        let art = |a: &Art| {
            let rows: Vec<String> = a
                .runs
                .iter()
                .map(|half| {
                    let runs: Vec<String> = half.iter().map(|r| format!("({}, {}, {})", r.0, r.1, r.2)).collect();
                    format!("&[{}]", runs.join(", "))
                })
                .collect();
            format!("Art {{ cols: {}, rows: {}, runs: &[{}] }}", a.cols, a.rows, rows.join(", "))
        };
        let four = |a: &[Art; 4]| format!("[{}]", a.iter().map(art).collect::<Vec<_>>().join(", "));
        let mids: Vec<String> =
            self.mids.iter().map(|m| m.as_ref().map_or("None".into(), |a| format!("Some({})", art(a)))).collect();
        let block = self.block_corners.as_ref().map_or("None".into(), |c| format!("Some({})", four(c)));
        let hollows = self.block_hollows.as_ref().map_or("None".into(), |c| format!("Some({})", four(c)));
        format!(
            "Take {{ border: Border::{border}, name: {:?}, corners: {}, top: {}, bottom: {}, left: {}, right: {}, \
             top_fill: {}, bottom_fill: {}, left_fill: {}, right_fill: {}, mids: [{}], block_corners: {}, \
             block_hollows: {}, band_shades: {}, corner_shades: {} }}",
            self.name,
            four(&self.corners),
            art(&self.top),
            art(&self.bottom),
            art(&self.left),
            art(&self.right),
            art(&self.top_fill),
            art(&self.bottom_fill),
            art(&self.left_fill),
            art(&self.right_fill),
            mids.join(", "),
            block,
            hollows,
            self.band_has_shades(),
            self.corners_have_shades(),
        )
    }
}
