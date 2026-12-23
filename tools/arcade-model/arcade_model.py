#!/usr/bin/env python3
"""The Arcade style's turns (docs/DESIGN.md 6.3) as a small model: its rules and nothing else.

Written apart from the game's code, so that two programs have to agree: the files it writes are what the game's own
tests play again (crates/play/tests/arcade.rs and finesse_audit.rs).

    python3 arcade_model.py check             boards worked out by hand from DESIGN.md 6.3
    python3 arcade_model.py turns  > turns.txt     random boards, one turn each
    python3 arcade_model.py fewest > fewest.txt    the fewest moves to every place on the empty field
"""
import random
import sys

COLS, ROWS = 10, 40
PIECES = "IOTSZJL"

# The four states of each piece: rows from the top of the box, '#' a block.
DRAWN = {
    "I": ["....|####|....|....", "..#.|..#.|..#.|..#.", "....|####|....|....", "..#.|..#.|..#.|..#."],
    "O": ["##|##"] * 4,
    "T": ["...|###|.#.", ".#.|##.|.#.", "...|.#.|###", ".#.|.##|.#."],
    "J": ["...|###|..#", ".#.|.#.|##.", "...|#..|###", ".##|.#.|.#."],
    "L": ["...|###|#..", "##.|.#.|.#.", "...|..#|###", ".#.|.#.|.##"],
    "S": ["...|.##|##.", "#..|##.|.#.", "...|.##|##.", "#..|##.|.#."],
    "Z": ["...|##.|.##", "..#|.##|.#.", "...|##.|.##", "..#|.##|.#."],
}


def cells_of(piece, state):
    """The state's cells as (x, y) in the box, y up, in reading order: top row first, left to right."""
    rows = DRAWN[piece][state].split("|")
    n = len(rows)
    return [(x, n - 1 - r) for r, row in enumerate(rows) for x, c in enumerate(row) if c == "#"]


CELLS = {(p, s): cells_of(p, s) for p in PIECES for s in range(4)}


def entry_box(piece, v):
    """The board place of the box's bottom-left cell as the piece enters a field of v rows. (The game's may be a row
    higher, which changes no count of moves.)"""
    return {"O": (4, v - 2), "I": (3, v - 3)}.get(piece, (3, v - 2))


class Board:
    def __init__(self, rows=()):
        self.rows = list(rows) + [0] * (ROWS - len(rows))

    def full(self, x, y):
        if x < 0 or x >= COLS or y < 0:
            return True
        return y < ROWS and bool(self.rows[y] >> x & 1)

    def fits(self, piece, state, bx, by):
        return not any(self.full(bx + x, by + y) for x, y in CELLS[piece, state])


def turn(board, piece, state, bx, by, way):
    """way +1 right, -1 left. The new (state, bx, by), or None when the turn is refused."""
    new = (state + way) % 4
    if board.fits(piece, new, bx, by):
        return new, bx, by
    if piece in "IO":
        return None
    if piece in "TJL":
        for x, y in CELLS[piece, new]:  # reading order
            if board.full(bx + x, by + y):
                if x == 1:
                    return None
                break
    for dx in (1, -1):
        if board.fits(piece, new, bx + dx, by):
            return new, bx + dx, by
    return None


# ---- boards worked out by hand

def rows_from(spec):
    b = Board()
    for x, y in spec:
        b.rows[y] |= 1 << x
    return b


def check():
    bad = []

    def want(name, got, expected):
        if got != expected:
            bad.append(f"{name}: {got}, not {expected}")

    # The middle column's boards: (piece, state, filled box cells as (row, column) from the top) and both turns' dx,
    # None refused.
    by_hand = [
        ("LJT", 0, [(0, 1)], None, None),
        ("LJ", 0, [(2, 1)], None, None),
        ("L", 0, [(0, 0), (2, 1)], 1, None),
        ("J", 0, [(0, 2), (2, 1)], None, -1),
        ("L", 2, [(0, 0), (1, 1)], None, 1),
        ("J", 2, [(0, 2), (1, 1)], -1, None),
        ("L", 0, [(0, 1), (2, 2)], None, None),
        ("J", 0, [(0, 1), (2, 0)], None, None),
    ]
    for pieces, state, filled, cw, ccw in by_hand:
        for p in pieces:
            b = rows_from([(4 + c, 10 + 2 - r) for r, c in filled])
            want(f"{p} {state} {filled} stands", b.fits(p, state, 4, 10), True)
            for way, expected in ((1, cw), (-1, ccw)):
                got = turn(b, p, state, 4, 10, way)
                want(f"{p} {state} {filled} {way:+}", None if got is None else got[1] - 4, expected)
    # From an upright state the middle column is never the clash, and it never is for S and Z, whatever stands around.
    for p in "TJLSZ":
        for state in range(4):
            mine = set(CELLS[p, state])
            for way in (1, -1):
                middle = [c for c in CELLS[p, (state + way) % 4] if c[0] == 1 and c not in mine]
                if p in "SZ" or state % 2:
                    want(f"{p} {state} {way:+} middle", middle, [])
    # Every state but the I's rests on the same row, and has four cells.
    for p in PIECES:
        for s in range(4):
            want(f"{p}{s} cells", len(CELLS[p, s]), 4)
            if p != "I":
                want(f"{p}{s} rests", min(y for _, y in CELLS[p, s]), 0)
    print("\n".join(bad) if bad else "check: every board is as DESIGN.md 6.3 says")
    return not bad


# ---- the vectors

def random_board(rng, high):
    rows = []
    if high and rng.random() < 0.4:  # (rows with a gap where pieces enter, so that some fill)
        wide = rng.randint(1, 4)
        gap = rng.randint(3, 7 - wide)
        return [1023 ^ ((1 << wide) - 1 << gap)] * rng.randint(1, high)
    for _ in range(rng.randint(0, high)):
        r = 0
        fill = rng.choice((0.35, 0.6, 0.85))
        for x in range(COLS):
            if rng.random() < fill:
                r |= 1 << x
        rows.append(r if r != 1023 else r ^ 1 << rng.randrange(COLS))
    return rows


def turns():
    rng = random.Random(20261221)
    print("# piece state x y way board(rows from the bottom, hex, column 0 the lowest bit) = state x y, or -")
    n = easy = 0
    while n < 4000:
        rows = random_board(rng, 14)
        p, s = rng.choice(PIECES), rng.randrange(4)
        bx, by = rng.randint(-2, 9), rng.randint(-1, 13)
        if n % 2:  # (every other one: a few blocks close around a piece whose middle column can refuse)
            p, s, by = rng.choice("TJL"), rng.choice((0, 2)), rng.randint(0, 4)
            bx = rng.randint(-1, 8)
            rows = [0] * 8
            own = {(bx + x, by + y) for x, y in CELLS[p, s]}
            for x in range(bx - 1, bx + 4):
                for y in range(by, by + 3):
                    if 0 <= x < COLS and (x, y) not in own and rng.random() < 0.3:
                        rows[y] |= 1 << x
            while rows and rows[-1] == 0:
                rows.pop()
        b = Board(rows)
        if not b.fits(p, s, bx, by):
            continue
        way = rng.choice((1, -1))
        if b.fits(p, (s + way) % 4, bx, by):  # (one in five turns freely, the others meet something)
            easy += 1
            if easy % 40:
                continue
        got = turn(b, p, s, bx, by, way)
        want = "-" if got is None else "{} {} {}".format(*got)
        print(p, s, bx, by, "r" if way > 0 else "l", ".".join(f"{r:x}" for r in rows) or "0", "=", want)
        n += 1


# ---- the fewest presses on the empty field

def fewest(v=22):
    """Every place of every piece: the fewest presses (tap a column, hold to the wall, turn right, turn left) that
    bring it over its place in the air; with the drop key pressed anywhere among them; and with a hold let go early."""
    b = Board()

    def steps(p, s, bx, by, partial):
        for way in (1, -1):
            got = turn(b, p, s, bx, by, way)
            if got:
                yield ("r" if way > 0 else "l"), got
        for way, tap, hold in ((-1, "<", "|<"), (1, ">", ">|")):
            x, first = bx, True
            while b.fits(p, s, x + way, by):
                x += way
                if first or partial:
                    yield tap, (s, x, by)
                first = False
            if x != bx:
                yield hold, (s, x, by)

    def rest(p, s, bx, by):
        while b.fits(p, s, bx, by - 1):
            by -= 1
        return by

    def search(p, with_drop=False, partial=False):
        bx, by = entry_box(p, v)
        first = (0, bx, by)
        level, seen, best = {first: ""}, {first}, {}
        if with_drop:
            low = (0, bx, rest(p, 0, bx, by))
            level[low] = "^"
            seen.add(low)
        moves = 0
        while level:
            for (s, x, y), path in level.items():
                place = frozenset((x + cx, rest(p, s, x, y) + cy) for cx, cy in CELLS[p, s])
                if place not in best:
                    best[place] = (moves, path)
            after = {}
            for (s, x, y), path in level.items():
                for key, to in steps(p, s, x, y, partial):
                    nexts = [(to, path + key)]
                    if with_drop:
                        nexts.append(((to[0], to[1], rest(p, *to)), path + key + "^"))
                    for st, pa in nexts:
                        if st not in seen:
                            seen.add(st)
                            after[st] = pa
            level, moves = after, moves + 1
        return best

    out = []
    for p in PIECES:
        plain, dropped, timed = search(p), search(p, with_drop=True), search(p, partial=True)
        assert set(plain) == set(dropped) == set(timed)
        for place in sorted(plain, key=lambda c: (sorted(c)[0][0], sorted(c))):
            out.append((p, place, plain[place], dropped[place], timed[place]))
    return out


def print_fewest():
    print("# piece cells(at rest on the empty field) = fewest moves with no drop key, with it, with holds let go early")
    for p, place, plain, dropped, timed in fewest():
        print(p, ",".join(f"{x}.{y}" for x, y in sorted(place)), "=", plain[0], dropped[0], timed[0])


if __name__ == "__main__":
    what = sys.argv[1] if len(sys.argv) > 1 else "check"
    if what == "check":
        sys.exit(0 if check() else 1)
    {"turns": turns, "fewest": print_fewest}[what]()
