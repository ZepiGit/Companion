//! Occupancy grid and eight-neighbour A* from `ui/pet.js`.

use std::collections::BTreeMap;

use crate::js_value::js_round;

const CELL: f64 = 4.0;
const HARD_M: f64 = 2.0;
const SOFT_M: f64 = 6.0;
const QUIET_M: f64 = 12.0;

/// One obstacle rectangle in page pixels.
#[derive(Clone, Copy)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The walkable cells. `walk[i] == 1` is free. `w`/`h` are the measured page
/// pixels the cells were built from: the anchor clamps with them, not with the
/// rounded-up cell count.
pub struct Grid {
    pub gw: usize,
    pub gh: usize,
    pub w: f64,
    pub h: f64,
    pub walk: Vec<u8>,
    pub cost: Vec<u8>,
    pub quiet: Vec<usize>,
}

impl Grid {
    pub fn build(width: f64, height: f64, hard: &[Rect]) -> Self {
        let gw = (width / CELL).ceil() as usize;
        let gh = (height / CELL).ceil() as usize;
        let mut blocked = vec![0u8; gw * gh];
        for rect in hard {
            let (x0, x1) = cell_range(rect.x, rect.x + rect.w, gw as f64);
            let (y0, y1) = cell_range(rect.y, rect.y + rect.h, gh as f64);
            for y in y0..y1 {
                for x in x0..x1 {
                    blocked[y * gw + x] = 1;
                }
            }
        }
        let mut walk = vec![0u8; gw * gh];
        let mut cost = vec![0u8; gw * gh];
        let mut quiet = Vec::new();
        let sat = sums(&blocked, gw, gh);
        for cy in 0..gh {
            for cx in 0..gw {
                let ax = cx as f64 * CELL + 2.0;
                let ay = (cy as f64 * CELL + CELL).min(height);
                if ax - 12.0 < 0.0 || ax + 12.0 > width || ay - 14.0 < 0.0 {
                    continue;
                }
                if footprint_blocked(&sat, gw, gh, ax, ay, HARD_M, 14.0 + HARD_M + 1.0) {
                    continue;
                }
                let i = cy * gw + cx;
                walk[i] = 1;
                let soft = footprint_blocked(&sat, gw, gh, ax, ay, SOFT_M, 14.0 + 2.0 * SOFT_M);
                cost[i] = if soft { 3 } else { 1 };
                let quiet_blocked =
                    footprint_blocked(&sat, gw, gh, ax, ay, QUIET_M, 14.0 + 2.0 * QUIET_M);
                if !soft && !quiet_blocked {
                    quiet.push(i);
                }
            }
        }
        Self {
            gw,
            gh,
            w: width,
            h: height,
            walk,
            cost,
            quiet,
        }
    }
}

fn sums(blocked: &[u8], gw: usize, gh: usize) -> Vec<i32> {
    let sw = gw + 1;
    let mut sat = vec![0i32; sw * (gh + 1)];
    for row in 1..=gh {
        let mut running = 0;
        for col in 1..=gw {
            running += blocked[(row - 1) * gw + (col - 1)] as i32;
            sat[row * sw + col] = sat[(row - 1) * sw + col] + running;
        }
    }
    sat
}

/// The cell range a pixel span `[start, end)` covers, clamped to `limit`
/// cells: the floor of the start, the ceiling of the end.
fn cell_range(start: f64, end: f64, limit: f64) -> (usize, usize) {
    (
        (start / CELL).floor().max(0.0) as usize,
        (end / CELL).ceil().min(limit) as usize,
    )
}

/// Whether the footprint of one cell at `(ax, ay)` with the given `margin`
/// and `height` covers a blocked cell.
fn footprint_blocked(
    sat: &[i32],
    gw: usize,
    gh: usize,
    ax: f64,
    ay: f64,
    margin: f64,
    height: f64,
) -> bool {
    area(
        sat,
        gw,
        gh,
        ax - 12.0 - margin,
        ay - 14.0 - margin,
        24.0 + 2.0 * margin,
        height,
    ) > 0
}

fn area(sat: &[i32], gw: usize, gh: usize, x: f64, y: f64, w: f64, h: f64) -> i32 {
    let sw = gw + 1;
    let (x0, x1) = cell_range(x, x + w, gw as f64);
    let (y0, y1) = cell_range(y, y + h, gh as f64);
    if x1 <= x0 || y1 <= y0 {
        return 0;
    }
    sat[y1 * sw + x1] - sat[y0 * sw + x1] - sat[y1 * sw + x0] + sat[y0 * sw + x0]
}

/// Whether a match may measure. The page hitch comes from reading layout
/// while a game is running, so the caller must not ask for rectangles then.
pub fn may_measure(in_game: bool) -> bool {
    !in_game
}

/// The eight neighbours of `cell` that a step may enter, in row-major order:
/// in-bounds walkable cells; a diagonal also needs both orthogonal cells
/// walkable. `visit` receives the cell and whether the step is diagonal.
fn for_each_neighbor(grid: &Grid, cell: usize, visit: &mut impl FnMut(usize, bool)) {
    let gw = grid.gw;
    let gh = grid.gh;
    let cx = cell % gw;
    let cy = cell / gw;
    for dy in -1..=1 {
        for dx in -1..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let nx = cx as isize + dx;
            let ny = cy as isize + dy;
            if nx < 0 || ny < 0 || nx >= gw as isize || ny >= gh as isize {
                continue;
            }
            let next = ny as usize * gw + nx as usize;
            if grid.walk[next] != 1 {
                continue;
            }
            let diagonal = dx != 0 && dy != 0;
            if diagonal {
                let side = cy * gw + nx as usize;
                let other = ny as usize * gw + cx;
                if grid.walk[side] != 1 || grid.walk[other] != 1 {
                    continue;
                }
            }
            visit(next, diagonal);
        }
    }
}

/// Eight-neighbour A*. A diagonal step needs both orthogonal cells free.
///
/// The open list is the binary heap of `ui/pet.js:266`: push and pop sift on
/// `estimate = cost so far + heuristic`, and a tie keeps the heap order of
/// the JavaScript, so the path stays the one the golden recorded. A sorted
/// vector keeps the same order but sorts the whole list on every neighbour;
/// on a tall viewport, where most of the page is walkable, one pass spent
/// 103 s in that sort (392 x 600 grid, native debug) and the page could
/// neither paint nor answer a click meanwhile.
pub fn astar(grid: &Grid, from: usize, to: usize) -> Option<Vec<usize>> {
    if grid.walk.get(from) != Some(&1) || grid.walk.get(to) != Some(&1) {
        return None;
    }
    if from == to {
        return Some(vec![from]);
    }
    let gw = grid.gw;
    let gh = grid.gh;
    let n = gw * gh;
    // `g` and `fs` are Float32Arrays in pet.js, and the rounding decides
    // which neighbour wins a tie; the port keeps f32 as well.
    let mut score = vec![f32::INFINITY; n];
    let mut estimate = vec![f32::INFINITY; n];
    let mut prev = vec![usize::MAX; n];
    let mut closed = vec![false; n];
    let tx = to % gw;
    let ty = to / gw;
    let heuristic = |cell: usize| {
        let dx = (cell % gw).abs_diff(tx) as f64;
        let dy = (cell / gw).abs_diff(ty) as f64;
        dx.max(dy) + 0.4142 * dx.min(dy)
    };
    score[from] = 0.0;
    estimate[from] = heuristic(from) as f32;
    let mut open = Vec::with_capacity(n.min(4096));
    open.push(from);
    let mut steps = 0usize;
    while !open.is_empty() && steps < 120_000 {
        steps += 1;
        let cur = pop_open(&mut open, &estimate).expect("the open list is not empty");
        if cur == to {
            break;
        }
        if closed[cur] {
            continue;
        }
        closed[cur] = true;
        let mut visit = |next: usize, diagonal: bool| {
            if closed[next] {
                return;
            }
            // pet.js uses 1.4142, not the longer SQRT_2. The golden path
            // is recorded with that shorter step, so the lint stays off.
            #[allow(clippy::approx_constant)]
            let step = if diagonal { 1.4142 } else { 1.0 };
            let next_score = score[cur] as f64 + grid.cost[next] as f64 * step;
            if next_score < score[next] as f64 {
                score[next] = next_score as f32;
                prev[next] = cur;
                estimate[next] = (next_score + heuristic(next)) as f32;
                push_open(&mut open, &estimate, next);
            }
        };
        for_each_neighbor(grid, cur, &mut visit);
    }
    if prev[to] == usize::MAX {
        return None;
    }
    let mut path = vec![to];
    let mut cur = to;
    while cur != from {
        cur = prev[cur];
        path.push(cur);
    }
    path.reverse();
    Some(path)
}

/// Sift `cell` up while its estimate is smaller than its parent's, the push
/// of `ui/pet.js:266`. Equal estimates keep the order they arrived in.
fn push_open(open: &mut Vec<usize>, estimate: &[f32], cell: usize) {
    open.push(cell);
    let mut k = open.len() - 1;
    while k > 0 {
        let parent = (k - 1) / 2;
        if estimate[open[parent]] <= estimate[open[k]] {
            break;
        }
        open.swap(parent, k);
        k = parent;
    }
}

/// Take the smallest estimate and sift the last cell down, the pop of
/// `ui/pet.js:266`. The left child wins a tie, exactly like the JavaScript.
fn pop_open(open: &mut Vec<usize>, estimate: &[f32]) -> Option<usize> {
    let top = *open.first()?;
    let last = open.pop()?;
    if !open.is_empty() {
        open[0] = last;
        let mut k = 0;
        loop {
            let left = 2 * k + 1;
            let right = left + 1;
            let mut smallest = k;
            if left < open.len() && estimate[open[left]] < estimate[open[smallest]] {
                smallest = left;
            }
            if right < open.len() && estimate[open[right]] < estimate[open[smallest]] {
                smallest = right;
            }
            if smallest == k {
                break;
            }
            open.swap(smallest, k);
            k = smallest;
        }
    }
    Some(top)
}

/// The first and last cell of the largest connected pocket of walkable cells.
/// The page's text runs and controls split the field into pockets, and a walk
/// between two cells of different pockets has no path at all; the pose comes
/// from the one the pet can actually cross.
pub fn largest_region(grid: &Grid) -> Option<(usize, usize)> {
    let n = grid.gw * grid.gh;
    let mut seen = vec![false; n];
    let mut stack: Vec<usize> = Vec::new();
    let mut best: Option<(usize, usize)> = None;
    let mut best_count = 0usize;
    for start in 0..n {
        if grid.walk[start] != 1 || seen[start] {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let (mut first, mut last, mut count) = (start, start, 0usize);
        while let Some(cell) = stack.pop() {
            count += 1;
            first = first.min(cell);
            last = last.max(cell);
            let mut visit = |next: usize, _diagonal: bool| {
                if seen[next] {
                    return;
                }
                seen[next] = true;
                stack.push(next);
            };
            for_each_neighbor(grid, cell, &mut visit);
        }
        if count > best_count {
            best_count = count;
            best = Some((first, last));
        }
    }
    best
}

/// One cell as page pixels, the anchor `pet.js` walks to. The page clamps the
/// row's anchor with the measured height (`ui/pet.js:253`), not with the
/// rounded-up cell count: on a page 78 px tall the last row's cell count is 80
/// and the pet would stand two pixels below the page.
pub fn anchor(grid: &Grid, cell: usize) -> (f64, f64) {
    let x = (cell % grid.gw) as f64 * CELL + 2.0;
    let y = ((cell / grid.gw) as f64 * CELL + CELL).min(grid.h);
    (x.min(grid.w), y)
}

/// `cellOf` of `ui/pet.js:253`: the cell a point stands in, `None` off-grid.
/// The row is shifted by one pixel, so a pose at `y = 4` is the row above.
pub fn cell_of(grid: &Grid, x: f64, y: f64) -> Option<usize> {
    let cx = (x / CELL).floor();
    let cy = ((y - 1.0) / CELL).floor();
    if cx < 0.0 || cy < 0.0 || cx >= grid.gw as f64 || cy >= grid.gh as f64 {
        return None;
    }
    Some(cy as usize * grid.gw + cx as usize)
}

/// Whether a pose still stands on a walkable cell, `walkAt` of
/// `ui/pet.js:304`. `available()` of the page needs it besides `op > 0`.
fn stands(grid: &Grid, pose: &Pose) -> bool {
    cell_of(grid, pose.x, pose.y).is_some_and(|cell| grid.walk[cell] == 1)
}

/// What a newly covering control does to a standing pose
/// (`ui/pet.js:614,858`): the pet escapes to a free cell within reach or it is
/// sent off with `phase off` and `op 0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cover {
    /// The pose still stands free.
    Free,
    /// The closest free cell within reach; the pet walks there and keeps
    /// painting.
    Escape(usize),
    /// Nothing free within reach: `failClosed`.
    Trapped,
}

/// The coverage decision of one measure pass. `radius` is the page's reach in
/// `nearestWalkable(s.x, s.y, 40)`; the standing cell is checked first, so a
/// free pose never looks for an escape.
pub fn cover(grid: &Grid, pose: &Pose, radius: f64) -> Cover {
    if stands(grid, pose) {
        return Cover::Free;
    }
    match nearest_walkable(grid, pose.x, pose.y, radius) {
        Some(cell) => Cover::Escape(cell),
        None => Cover::Trapped,
    }
}

/// `nearestWalkable` of `ui/pet.js:281`: the closest free cell on the 4 px
/// lattice, scanned row by row like the page, so a tie keeps the page's cell.
fn nearest_walkable(grid: &Grid, x: f64, y: f64, radius: f64) -> Option<usize> {
    let steps = (radius / CELL).round() as i32;
    let mut best = None;
    let mut best_distance = f64::INFINITY;
    for dy in -steps..=steps {
        for dx in -steps..=steps {
            let (ox, oy) = (dx as f64 * CELL, dy as f64 * CELL);
            let Some(cell) = cell_of(grid, x + ox, y + oy) else {
                continue;
            };
            if grid.walk[cell] != 1 {
                continue;
            }
            let distance = ox * ox + oy * oy;
            if distance < best_distance {
                best_distance = distance;
                best = Some(cell);
            }
        }
    }
    best
}

/// The pose after `steps` cells of an A* path. `off` is the presence budget
/// the same clock uses, so a path and a budget are one decision.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub x: f64,
    pub y: f64,
    pub off: f64,
}

pub fn pose_along(grid: &Grid, path: &[usize], steps: usize, off: f64) -> Pose {
    let cell = path[steps.min(path.len().saturating_sub(1))];
    let (x, y) = anchor(grid, cell);
    Pose { x, y, off }
}

/// The sprite and the two targets, as `translate` values.
pub fn transforms(pose: Pose) -> (String, String, String) {
    let sprite = format!("translate({:.1}px, {:.1}px)", pose.x - 12.0, pose.y - 14.0);
    let touch = format!("translate({:.1}px, {:.1}px)", pose.x - 16.0, pose.y - 23.0);
    let grass = format!("translate({:.1}px, {:.1}px)", pose.x + 20.0, pose.y - 8.0);
    (sprite, touch, grass)
}

/// The sprite compositor of `ui/pet.js:66-120`: 24 × 14 px, anchored at the
/// feet centre, facing left. A frame is one `box-shadow` stop list, so every
/// painted pixel becomes a 1 px square at `x px y px`. The art below is the
/// JavaScript art character for character; `frame` returns exactly the string
/// the page assigns to `style.boxShadow`.
const SPRITE_W: usize = 24;
const SPRITE_H: usize = 14;

/// One art row: origin, then the row's pixels. `' '` leaves the pixel alone.
type ArtRow = (i32, i32, &'static str);

const SHELL: &[ArtRow] = &[
    (6, 4, "############"),
    (5, 5, "#oooooooooooo#"),
    (4, 6, "#oooooooooooooo#"),
    (3, 7, "#ooooooo+++++++++#"),
    (3, 8, "#oo+++++++++++++++#"),
    (3, 9, "#-----------------#"),
    (4, 10, "##################"),
];

const EYES_OPEN: &[ArtRow] = &[
    (5, 0, "##"),
    (10, 0, "##"),
    (4, 1, "#ew#"),
    (9, 1, "#ew#"),
    (5, 2, "##"),
    (10, 2, "##"),
    (6, 3, "#"),
    (11, 3, "#"),
];

const EYES_WIDE: &[ArtRow] = &[
    (4, 0, "#ww#"),
    (9, 0, "#ww#"),
    (4, 1, "#ew#"),
    (9, 1, "#ew#"),
    (5, 2, "##"),
    (10, 2, "##"),
    (6, 3, "#"),
    (11, 3, "#"),
];

const EYES_HALF: &[ArtRow] = &[
    (5, 1, "##"),
    (10, 1, "##"),
    (4, 2, "#e-#"),
    (9, 2, "#e-#"),
    (6, 3, "#"),
    (11, 3, "#"),
];

const EYES_CLOSED: &[ArtRow] = &[(4, 2, "####"), (9, 2, "####"), (6, 3, "#"), (11, 3, "#")];

const EYES_CURIOUS: &[ArtRow] = &[
    (5, 0, "##"),
    (4, 1, "#ew#"),
    (5, 2, "##"),
    (6, 3, "#"),
    (10, 2, "##"),
    (9, 3, "#ew#"),
];

const EYES_WINK: &[ArtRow] = &[
    (10, 0, "##"),
    (4, 1, "####"),
    (9, 1, "#ew#"),
    (10, 2, "##"),
    (6, 2, "#"),
    (6, 3, "#"),
    (11, 3, "#"),
];

const CLAW_DOWN: &[ArtRow] = &[(1, 6, "##"), (0, 7, "#oo"), (0, 8, "#oo"), (1, 9, "##")];

const CLAW_FORWARD: &[ArtRow] = &[
    (0, 5, "##"),
    (0, 6, "#o"),
    (0, 7, "#oo"),
    (0, 8, "#oo"),
    (0, 9, "##"),
];

const CLAW_UP: &[ArtRow] = &[
    (1, 2, "##"),
    (0, 3, "#oo#"),
    (1, 4, "#o#"),
    (2, 5, "#oo"),
    (3, 6, "##"),
];

const CLAW_SHY: &[ArtRow] = &[
    (4, 0, "##"),
    (3, 1, "#oo#"),
    (3, 2, "#oo#"),
    (4, 3, "##"),
    (4, 4, "#"),
    (4, 5, "#"),
];

/// How the six legs are drawn: the near and far strides of one walk frame.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stride {
    Stand,
    Walk0,
    Walk1,
    Walk2,
    Walk3,
    Tucked,
    Rest,
}

/// One pose: which eyes, which claw, which legs and how far the body sits
/// below its feet. `dy` moves shell, eyes and claw only, like the JavaScript.
struct PoseArt {
    eyes: &'static [ArtRow],
    claw: &'static [ArtRow],
    legs: Stride,
    dy: i32,
}

/// `POSES` of `ui/pet.js:112`. An unknown key is the idle frame, the same
/// fallback the page takes when it names a pose it does not know.
fn pose_art(key: &str) -> PoseArt {
    let (eyes, claw, legs, dy) = match key {
        "idle1" => (EYES_OPEN, CLAW_DOWN, Stride::Stand, 1),
        "blink" => (EYES_CLOSED, CLAW_DOWN, Stride::Stand, 0),
        "walk0" => (EYES_OPEN, CLAW_DOWN, Stride::Walk0, 0),
        "walk1" => (EYES_OPEN, CLAW_DOWN, Stride::Walk1, 1),
        "walk2" => (EYES_OPEN, CLAW_DOWN, Stride::Walk2, 0),
        "walk3" => (EYES_OPEN, CLAW_DOWN, Stride::Walk3, 1),
        "inspect" => (EYES_OPEN, CLAW_FORWARD, Stride::Stand, 0),
        "curious" => (EYES_CURIOUS, CLAW_DOWN, Stride::Stand, 0),
        "happy0" => (EYES_OPEN, CLAW_UP, Stride::Stand, 0),
        "happy1" => (EYES_OPEN, CLAW_DOWN, Stride::Stand, 1),
        "wave0" => (EYES_OPEN, CLAW_UP, Stride::Stand, 0),
        "wave1" => (EYES_OPEN, CLAW_FORWARD, Stride::Stand, 0),
        "shy" => (EYES_HALF, CLAW_SHY, Stride::Stand, 0),
        "clean0" => (EYES_WINK, CLAW_UP, Stride::Stand, 0),
        "clean1" => (EYES_WINK, CLAW_SHY, Stride::Stand, 0),
        "rest0" => (EYES_HALF, CLAW_DOWN, Stride::Rest, 2),
        "rest1" => (EYES_HALF, CLAW_DOWN, Stride::Rest, 3),
        "sleep0" => (EYES_CLOSED, CLAW_DOWN, Stride::Rest, 2),
        "sleep1" => (EYES_CLOSED, CLAW_DOWN, Stride::Rest, 3),
        "startled" => (EYES_WIDE, CLAW_UP, Stride::Tucked, 0),
        "nibble0" => (EYES_HALF, CLAW_FORWARD, Stride::Stand, 1),
        "nibble1" => (EYES_HALF, CLAW_DOWN, Stride::Stand, 1),
        _ => (EYES_OPEN, CLAW_DOWN, Stride::Stand, 0),
    };
    PoseArt {
        eyes,
        claw,
        legs,
        dy,
    }
}

/// `legs()` of `ui/pet.js:83`: the near feet at 6/11/16, the far feet at
/// 8/13/18, each stride lifting them by its own pixels.
fn legs(stride: Stride) -> Vec<(i32, i32, char)> {
    const NEAR: [i32; 3] = [6, 11, 16];
    const FAR: [i32; 3] = [8, 13, 18];
    let mut pixels = Vec::new();
    match stride {
        Stride::Tucked => {
            for x in FAR {
                pixels.push((x, 11, ';'));
            }
            for (i, x) in NEAR.iter().enumerate() {
                pixels.push((*x, 11, ':'));
                pixels.push((*x + (i as i32 - 1), 12, ':'));
            }
            return pixels;
        }
        Stride::Rest => {
            for (i, x) in NEAR.iter().enumerate() {
                pixels.push((*x - 2 + (i as i32 - 1), 13, ':'));
                pixels.push((*x + 1 + (i as i32 - 1), 13, ':'));
            }
            return pixels;
        }
        _ => {}
    }
    let (near, far): ([i32; 3], [i32; 3]) = match stride {
        Stride::Walk0 => ([-2, 1, 0], [1, -1, 1]),
        Stride::Walk2 => ([0, -1, 2], [-1, 1, -1]),
        _ => ([-1, 0, 1], [0, 0, 0]),
    };
    for (i, x) in FAR.iter().enumerate() {
        pixels.push((*x, 11, ';'));
        pixels.push((*x + far[i], 12, ';'));
    }
    for (i, x) in NEAR.iter().enumerate() {
        pixels.push((*x, 11, ':'));
        // `Math.round(dx / 2)` rounds halves up, unlike `f64::round`.
        pixels.push((*x + js_round(near[i] as f64 / 2.0) as i32, 12, ':'));
        pixels.push((*x + near[i], 13, ':'));
    }
    pixels
}

/// The eight colours of `COL` in `ui/pet.js:67`, keyed by the art's pixels.
fn colour(pixel: char) -> &'static str {
    match pixel {
        '#' | 'e' => "#0b0b0b",
        'o' => "#ececec",
        '+' => "#c3c3c3",
        '-' => "#8c8c8c",
        'w' => "#ffffff",
        ':' => "#3c3c3c",
        ';' => "#6f6f6f",
        _ => unreachable!("the sprite art only paints colours of COL"),
    }
}

fn paint(cells: &mut [Option<char>], order: &mut Vec<usize>, x: i32, y: i32, pixel: char) {
    if x < 0 || y < 0 || x as usize >= SPRITE_W || y as usize >= SPRITE_H {
        return;
    }
    let cell = y as usize * SPRITE_W + x as usize;
    // A later layer over the same pixel keeps the first position in the list,
    // exactly the insertion order of the Map in `frame`.
    if cells[cell].is_none() {
        order.push(cell);
    }
    cells[cell] = Some(pixel);
}

/// The `box-shadow` of one pose. Every stop is `"{x}px {y}px 0 0 {colour}"`,
/// joined with `,` like `ui/pet.js:120`; the golden records it byte for byte.
pub fn frame(key: &str) -> String {
    let art = pose_art(key);
    let mut cells: Vec<Option<char>> = vec![None; SPRITE_W * SPRITE_H];
    let mut order: Vec<usize> = Vec::new();
    for (x, y, pixel) in legs(art.legs) {
        paint(&mut cells, &mut order, x, y, pixel);
    }
    for layer in [SHELL, art.eyes, art.claw] {
        for &(x0, y0, row) in layer {
            for (i, pixel) in row.chars().enumerate() {
                if pixel != ' ' {
                    paint(&mut cells, &mut order, x0 + i as i32, y0 + art.dy, pixel);
                }
            }
        }
    }
    order
        .iter()
        .map(|&cell| {
            format!(
                "{}px {}px 0 0 {}",
                cell % SPRITE_W,
                cell / SPRITE_W,
                colour(cells[cell].expect("a listed cell keeps its pixel"))
            )
        })
        .collect::<Vec<String>>()
        .join(",")
}

/// The facing of the pixel sprite. `paint` of `ui/pet.js:750` mirrors the same
/// art for a right-facing pose; the two click targets never turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Face {
    /// The art as drawn.
    Left,
    /// The same list mirrored.
    Right,
}

/// One step of a short idle gesture. `face` turns without spending time;
/// `pose` holds a key for its seconds (`ui/pet.js:630-631`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GestureStep {
    Face(Face),
    Pose { pose: &'static str, seconds: f64 },
}

/// `greet` of `ui/pet.js:630`: look left, look right, wave, settle.
pub const GREET: &[GestureStep] = &[
    GestureStep::Face(Face::Left),
    GestureStep::Pose {
        pose: "curious",
        seconds: 0.5,
    },
    GestureStep::Face(Face::Right),
    GestureStep::Pose {
        pose: "curious",
        seconds: 0.5,
    },
    GestureStep::Pose {
        pose: "wave",
        seconds: 0.8,
    },
    GestureStep::Pose {
        pose: "idle",
        seconds: 0.8,
    },
];

/// `groom` of `ui/pet.js:637`: clean the shell, then look happy. It plans no
/// walk, so it is one of the activities the measured pocket does not own.
pub const GROOM: &[GestureStep] = &[
    GestureStep::Pose {
        pose: "clean",
        seconds: 1.4,
    },
    GestureStep::Pose {
        pose: "happy",
        seconds: 0.7,
    },
];

/// `inspectSpot` of `ui/pet.js:631`: peek, inspect, peek, settle.
pub const INSPECT_SPOT: &[GestureStep] = &[
    GestureStep::Pose {
        pose: "curious",
        seconds: 0.4,
    },
    GestureStep::Pose {
        pose: "inspect",
        seconds: 0.8,
    },
    GestureStep::Pose {
        pose: "curious",
        seconds: 0.4,
    },
    GestureStep::Pose {
        pose: "idle",
        seconds: 0.7,
    },
];

/// The hold between two gestures: `planActivity`'s fallback pushes
/// `{ t: "pose", pose: "idle", d: 1.0 }` (`ui/pet.js:645`).
pub const IDLE_HOLD: f64 = 1.0;

/// The short gestures `planNext` can pick without leaving the checked
/// footprint (`ui/pet.js:622`). Every other activity of the page plans a walk,
/// which the measured pocket owns here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Greet,
    InspectSpot,
    Groom,
}

impl Gesture {
    pub fn steps(self) -> &'static [GestureStep] {
        match self {
            Gesture::Greet => GREET,
            Gesture::InspectSpot => INSPECT_SPOT,
            Gesture::Groom => GROOM,
        }
    }

    /// The page's `lastAct` name, for the record and for tests.
    #[cfg(test)]
    pub fn name(self) -> &'static str {
        match self {
            Gesture::Greet => "greet",
            Gesture::InspectSpot => "inspectSpot",
            Gesture::Groom => "groom",
        }
    }

    /// The gesture a page name (`lastAct`) stands for, `None` for a name the
    /// pool does not know. The shell reads the settings preview requests
    /// through it, so a name the page invents plays nothing.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "greet" => Some(Self::Greet),
            "inspectSpot" => Some(Self::InspectSpot),
            "groom" => Some(Self::Groom),
            _ => None,
        }
    }
}

/// The pool `planNext` draws from (`ui/pet.js:617-623`), with the weights the
/// page gives these activities: `greet` 1, `inspectSpot` 1 and `groom` 1 (2 at
/// dusk, which the port does not read). The page's other activities — roam,
/// lookout, hide, rest, think, plant, niche, firefly, poop — plan a walk the
/// measured pocket owns, so this shorter pool is the port's deviation from
/// `planNext`.
pub const SHORT_GESTURES: [(Gesture, u32); 3] = [
    (Gesture::Greet, 1),
    (Gesture::InspectSpot, 1),
    (Gesture::Groom, 1),
];

/// The weighted draw of `planNext` over that pool. The page filters the
/// previous activity out at every draw (`k !== s.lastAct`); the draw here also
/// skips the gestures this cycle already played, so a run repeats nothing
/// until the pool is used. `random` is the page's `Math.random()`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GestureDraw {
    /// One bit per [`SHORT_GESTURES`] index the current cycle played.
    played: u8,
}

impl GestureDraw {
    pub fn new() -> Self {
        Self::default()
    }

    /// One draw of `random`, `last` being the gesture of the previous stand.
    pub fn next(&mut self, random: f64, last: Option<Gesture>) -> Gesture {
        if self.played.count_ones() as usize >= SHORT_GESTURES.len() {
            self.played = 0;
        }
        let mut weights = [0u32; SHORT_GESTURES.len()];
        let mut total = 0u32;
        for (index, (gesture, weight)) in SHORT_GESTURES.iter().enumerate() {
            let played = self.played & (1 << index) != 0;
            if played || Some(*gesture) == last {
                continue;
            }
            weights[index] = *weight;
            total += *weight;
        }
        // A pool of three always leaves a candidate; a caller that hands in a
        // full mask starts a fresh cycle instead of drawing nothing.
        if total == 0 {
            self.played = 0;
            return SHORT_GESTURES[0].0;
        }
        let mut picked = None;
        let mut rest = random.clamp(0.0, 1.0) * f64::from(total);
        for (index, weight) in weights.iter().enumerate() {
            if *weight == 0 {
                continue;
            }
            picked = Some(index);
            rest -= f64::from(*weight);
            if rest <= 0.0 {
                break;
            }
        }
        let index = picked.expect("a non-empty pool has a candidate");
        self.played |= 1 << index;
        SHORT_GESTURES[index].0
    }
}

/// One draw over a fresh cycle: the pool split at its weights, and never the
/// gesture of the previous stand. Kept as the shorthand for callers that do not
/// keep a cycle.
#[cfg(test)]
pub fn next_gesture(random: f64, last: Option<Gesture>) -> Gesture {
    GestureDraw::new().next(random, last)
}

/// A roam of `planActivity` (`ui/pet.js:632`): the page picks a target 60-420
/// px away and poses `idle` on arrival. One cell is 4 px, so a stretch of the
/// measured route is 15-105 cells. `random` is the caller's `Math.random()`.
pub fn roam_cells(random: f64) -> usize {
    (15.0 + random.clamp(0.0, 1.0) * 90.0) as usize
}

/// The longest stretch the walk takes before it stands: the page ends every
/// roam with an idle pose (`ui/pet.js:632`), but the port walks one 4 px cell
/// per 120 ms, so its full 420 px roam would run 12.6 s and a page looked at
/// for a few seconds would never show the idle drawing or a gesture. A stretch
/// therefore yields to the idle hold after at most 25 cells (~3 s).
pub const STRETCH_CELLS: usize = 25;

/// The cells one stretch of the route walks: the drawn roam, capped so the
/// stand after it stays part of the rhythm (`ui/pet.js:632`).
pub fn stretch_cells(random: f64) -> usize {
    roam_cells(random).min(STRETCH_CELLS)
}

/// The key a pose paints at `elapsed` seconds of its own action, `spriteFor`
/// of `ui/pet.js:745`. `idle` swaps `idle0`/`idle1` every 0.8 s and blinks in
/// the last 0.2 s of each 3.4 s window; `inspect` blinks in the last 0.15 s of
/// each 2.6 s; `wave` swaps every 0.25 s. A pose the idle gestures never hold
/// falls back to `idle0`, like the page's own default arm.
pub fn sprite_key(pose: &str, elapsed: f64) -> &'static str {
    // `f(per)` of the page: the second half of each period.
    let odd = |period: f64| ((elapsed / period).floor() as i64) % 2 == 1;
    match pose {
        "idle" if elapsed % 3.4 > 3.2 => "blink",
        "idle" if odd(0.8) => "idle1",
        "idle" => "idle0",
        "inspect" if elapsed % 2.6 > 2.45 => "blink",
        "inspect" => "inspect",
        "curious" => "curious",
        "wave" if odd(0.25) => "wave0",
        "wave" => "wave1",
        "clean" if odd(0.3) => "clean0",
        "clean" => "clean1",
        "happy" if odd(0.16) => "happy0",
        "happy" => "happy1",
        _ => "idle0",
    }
}

/// What the idle loop paints right now: the pose's key and the facing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdleFrame {
    pub key: &'static str,
    pub face: Face,
}

/// The idle pose loop: `IDLE_HOLD` seconds of the idle drawing, then one short
/// gesture from the pool of `planNext`, then the hold again. The walk owns the
/// frames while it has cells left; this loop starts where it ends, and a
/// covered or an absent pet paints nothing at all.
///
/// `clock` is the loop's own timer and never restarts: `spriteFor` of
/// `ui/pet.js:745` keys the blink off the time since the action started, and
/// its short poses (0.4-2.2 s) never reach the 3.4 s window, so a port that
/// restarted the timer at every step could never blink. Counting across the
/// stands of one run keeps `idle0`/`idle1`, the wave and the blink on the
/// page's cadence and reaches them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IdlePose {
    step: usize,
    left: f64,
    clock: f64,
    gesture: Gesture,
    playing: bool,
    face: Face,
    last: Option<Gesture>,
    draw: GestureDraw,
    /// A single pose a milestone preview asked for (`curious`, `happy`):
    /// held for `left` seconds instead of a gesture's steps, then the hold
    /// follows as after a gesture.
    solo: Option<&'static str>,
}

impl IdlePose {
    /// The loop waiting in its hold after `last`. The first gesture is drawn
    /// when the hold runs out, never before.
    pub fn new(last: Option<Gesture>) -> Self {
        Self {
            step: 0,
            left: IDLE_HOLD,
            clock: 0.0,
            gesture: Gesture::Greet,
            playing: false,
            face: Face::Left,
            last,
            draw: GestureDraw::new(),
            solo: None,
        }
    }

    /// The gesture on screen, `None` during the hold.
    pub fn gesture(&self) -> Option<Gesture> {
        self.playing.then_some(self.gesture)
    }

    /// Whether the loop still stands in its hold, before any gesture started.
    pub fn holding(&self) -> bool {
        !self.playing && self.left > 0.0
    }

    /// One tick of the hold alone: the idle drawing keeps its `idle0`/`idle1`
    /// cycle and stops at the boundary instead of drawing the gesture that
    /// follows it. A route opens with it (`ui/pet.js:672` poses `idle` after
    /// the entry), so the first stretch starts after a stand, never before it.
    pub fn hold(&mut self, dt: f64) -> IdleFrame {
        self.left = (self.left - dt).max(0.0);
        self.clock += dt;
        IdleFrame {
            key: sprite_key("idle", self.clock),
            face: self.face,
        }
    }

    /// The loop waiting in its hold again. The gesture history and the clock
    /// stay: the hold is the next stand of the same run, so the idle drawing
    /// keeps its 3.4 s window instead of starting a new one.
    pub fn restart(self) -> Self {
        Self {
            left: IDLE_HOLD,
            step: 0,
            playing: false,
            solo: None,
            ..self
        }
    }

    /// Plays one gesture now instead of drawing the next: a milestone the
    /// settings preview unlocked. The played gesture becomes the history the
    /// next draw must not repeat, and its leading turns burn without a tick,
    /// like `next` burns them.
    pub fn play(&mut self, gesture: Gesture) {
        self.solo = None;
        self.gesture = gesture;
        self.last = Some(gesture);
        self.playing = true;
        self.step = 0;
        loop {
            match gesture.steps().get(self.step) {
                Some(GestureStep::Face(face)) => {
                    self.face = *face;
                    self.step += 1;
                }
                Some(GestureStep::Pose { seconds, .. }) => {
                    self.left = *seconds;
                    return;
                }
                None => {
                    self.playing = false;
                    self.step = 0;
                    self.left = IDLE_HOLD;
                    return;
                }
            }
        }
    }

    /// Holds one pose for `seconds` now, then the hold follows. The pose a
    /// milestone preview names (`curious` after the familiar meals, `happy`
    /// at fifty) is a frame the gestures already paint, held on its own here.
    pub fn play_pose(&mut self, pose: &'static str, seconds: f64) {
        self.solo = Some(pose);
        self.playing = false;
        self.step = 0;
        self.left = seconds;
    }

    /// Plays what a milestone preview names: its gesture, or its pose held
    /// for [`PREVIEW_POSE_SECONDS`].
    pub fn play_preview(&mut self, preview: MilestonePreview) {
        match preview {
            MilestonePreview::Gesture(gesture) => self.play(gesture),
            MilestonePreview::Pose(pose) => self.play_pose(pose, PREVIEW_POSE_SECONDS),
        }
    }

    /// One tick of `dt` seconds. `random` is the draw that starts the next
    /// gesture when the hold runs out, so a test pins the sequence.
    pub fn advance(&mut self, dt: f64, random: f64) -> IdleFrame {
        self.left -= dt;
        self.clock += dt;
        if self.left <= 0.0 {
            self.next(random);
        }
        IdleFrame {
            key: sprite_key(self.pose(), self.clock),
            face: self.face,
        }
    }

    fn pose(&self) -> &'static str {
        if let Some(pose) = self.solo {
            return pose;
        }
        if !self.playing {
            return "idle";
        }
        match self.gesture.steps().get(self.step) {
            Some(GestureStep::Pose { pose, .. }) => pose,
            _ => "idle",
        }
    }

    /// Steps to the next pose. A turn spends no time, so the steps of a gesture
    /// that only look around are burned here instead of painting a frame.
    fn next(&mut self, random: f64) {
        loop {
            if self.solo.is_some() {
                // The held pose has spent its seconds: the hold follows, and
                // no gesture is drawn for a pose nobody asked the pool for.
                self.solo = None;
                self.playing = false;
                self.step = 0;
                self.left = IDLE_HOLD;
                return;
            }
            if !self.playing {
                self.gesture = self.draw.next(random, self.last);
                self.last = Some(self.gesture);
                self.playing = true;
                self.step = 0;
            } else {
                self.step += 1;
            }
            match self.gesture.steps().get(self.step) {
                Some(GestureStep::Face(face)) => {
                    self.face = *face;
                }
                Some(GestureStep::Pose { seconds, .. }) => {
                    self.left = *seconds;
                    return;
                }
                None => {
                    // The gesture is over: the hold follows, and the next draw
                    // happens after it.
                    self.playing = false;
                    self.step = 0;
                    self.left = IDLE_HOLD;
                    return;
                }
            }
        }
    }
}

/// The plant `#pet-grass` offers, `ui/pet.js:127`: the page writes it as one
/// hand-made 1 px `box-shadow`, and the port keeps that list byte for byte
/// (`plant_sprite_is_the_page_literal` reads it out of the page source).
pub const PLANT_SPRITE: &str = "4px 0 0 0 #8c8c8c,4px 1px 0 0 #8c8c8c,3px 2px 0 0 #8c8c8c,5px 2px 0 0 #6f6f6f,3px 3px 0 0 #8c8c8c,5px 3px 0 0 #6f6f6f,1px 4px 0 0 #6f6f6f,3px 4px 0 0 #8c8c8c,6px 4px 0 0 #6f6f6f,1px 5px 0 0 #6f6f6f,3px 5px 0 0 #8c8c8c,6px 5px 0 0 #6f6f6f,2px 6px 0 0 #6f6f6f,4px 6px 0 0 #8c8c8c,6px 6px 0 0 #6f6f6f,2px 7px 0 0 #3c3c3c,4px 7px 0 0 #3c3c3c,6px 7px 0 0 #3c3c3c";

/// The `(name, value)` pairs of a query string; a pair without `=` has no
/// value. Leading `?` characters are stripped like the page's search string.
fn query_pairs(search: &str) -> impl Iterator<Item = (&str, Option<&str>)> {
    search.trim_start_matches('?').split('&').map(|pair| {
        pair.split_once('=')
            .map_or((pair, None), |(name, value)| (name, Some(value)))
    })
}

/// What the settings draw: `off`, `static-quiet`, `static` or `normal`.
/// `reduce: "on"` and a reduced-motion query are static; animations off is
/// quiet. The five decorative switches only change the drawing, never the
/// mode.
pub fn drawing(settings: &Settings, anim_on: bool, reduced_motion: bool) -> &'static str {
    if !settings.on {
        "off"
    } else if !anim_on {
        "static-quiet"
    } else if settings.reduce == "on" || (settings.reduce == "auto" && reduced_motion) {
        "static"
    } else {
        "normal"
    }
}

/// `petSettings_v1`. Missing keys keep the defaults from `pet.js`.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub on: bool,
    pub freq: String,
    pub bubbles: bool,
    pub e1: bool,
    pub e4: bool,
    pub e5: bool,
    pub e6: bool,
    pub horizon: bool,
    pub reduce: String,
}

impl Settings {
    pub fn read(raw: Option<&str>) -> Self {
        let mut settings = Self {
            on: true,
            freq: "normal".to_owned(),
            bubbles: true,
            e1: true,
            e4: true,
            e5: true,
            e6: true,
            horizon: true,
            reduce: "auto".to_owned(),
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(raw.unwrap_or("{}")) else {
            return settings;
        };
        if let Some(flag) = value.get("on").and_then(serde_json::Value::as_bool) {
            settings.on = flag;
        }
        if let Some(freq) = value.get("freq").and_then(serde_json::Value::as_str) {
            settings.freq = freq.to_owned();
        }
        for (key, slot) in [
            ("bubbles", &mut settings.bubbles),
            ("e1", &mut settings.e1),
            ("e4", &mut settings.e4),
            ("e5", &mut settings.e5),
            ("e6", &mut settings.e6),
            ("horizon", &mut settings.horizon),
        ] {
            if let Some(flag) = value.get(key).and_then(serde_json::Value::as_bool) {
                *slot = flag;
            }
        }
        if let Some(reduce) = value.get("reduce").and_then(serde_json::Value::as_str) {
            settings.reduce = reduce.to_owned();
        }
        settings
    }
}

/// `petBond_v1`. An unknown or broken record stays as stored and is not writable.
/// The `milestones` object is read through as stored: the flags this build
/// knows and the ones it does not (`invitation`, a newer app's own) all stay,
/// so a write that carries the object back keeps every flag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bond {
    pub meals: u32,
    pub first_touch: bool,
    pub writable: bool,
    pub last_meal_at: Option<u64>,
    pub milestones: BTreeMap<String, bool>,
}

impl Bond {
    pub fn fresh() -> Self {
        Self {
            meals: 0,
            first_touch: false,
            writable: true,
            last_meal_at: None,
            milestones: BTreeMap::new(),
        }
    }

    /// Schema 1, a safe meal count, a boolean touch, and an object of booleans.
    /// The meal counter saturates at the same bound on write.
    pub fn read(raw: Option<&str>) -> Self {
        let Some(raw) = raw else {
            return Self::fresh();
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
            return Self {
                writable: false,
                ..Self::fresh()
            };
        };
        let meals = value
            .get("mealsAccepted")
            .and_then(serde_json::Value::as_u64);
        let touch = value.get("firstTouch").and_then(serde_json::Value::as_bool);
        let milestones = value
            .get("milestones")
            .and_then(serde_json::Value::as_object);
        let schema = value
            .get("schemaVersion")
            .and_then(serde_json::Value::as_u64);
        let milestones_ok =
            milestones.is_some_and(|map| map.values().all(serde_json::Value::is_boolean));
        let stored: BTreeMap<String, bool> = milestones
            .map(|map| {
                map.iter()
                    .filter_map(|(key, flag)| flag.as_bool().map(|flag| (key.clone(), flag)))
                    .collect()
            })
            .unwrap_or_default();
        match (schema, meals, touch, milestones_ok) {
            (Some(1), Some(meals), Some(first_touch), true) if meals <= u32::MAX as u64 => Self {
                meals: meals as u32,
                first_touch,
                writable: true,
                last_meal_at: value.get("lastMealAt").and_then(serde_json::Value::as_u64),
                milestones: stored,
            },
            _ => Self {
                writable: false,
                ..Self::fresh()
            },
        }
    }

    pub fn record(&self) -> serde_json::Value {
        let mut record = serde_json::json!({
            "schemaVersion": 1,
            "mealsAccepted": self.meals,
            "firstTouch": self.first_touch,
            "milestones": self.milestones,
        });
        if let Some(at) = self.last_meal_at {
            record["lastMealAt"] = at.into();
        }
        record
    }

    /// The progress this bond proves: what the counts derive on their own,
    /// kept next to the flags the record already carries.
    pub fn progress(&self) -> BondProgress {
        bond_progress(self.meals, self.first_touch, &self.milestones)
    }

    /// The `milestones` object the next legitimate write carries: every flag
    /// the record holds, unknown ones included, plus the milestones the
    /// counts already prove. An old record therefore gains its earned flags
    /// at its next meal or touch, in that same write, and never through a
    /// write of its own. Merging twice changes nothing.
    pub fn merged_milestones(&self) -> BTreeMap<String, bool> {
        let mut merged = self.milestones.clone();
        for milestone in MILESTONES {
            if milestone.earned_by(self.meals, self.first_touch) {
                merged.insert(milestone.id.to_owned(), true);
            }
        }
        merged
    }
}

/// What a milestone unlocks beyond its line: a gesture the settings preview
/// can play, or one pose the existing frames already paint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MilestonePreview {
    Gesture(Gesture),
    Pose(&'static str),
}

/// How long a previewed pose stands. The wave of `GREET` holds 0.8 s; a
/// previewed pose keeps that beat.
pub const PREVIEW_POSE_SECONDS: f64 = 0.8;

/// One durable pet milestone: a stable `milestones` flag, the meal count and
/// touch it is proven by, the line that announces it and what it unlocks.
/// The order of [`MILESTONES`] is the progression order: `firstTouch` sits
/// after `tameMeals` because the touch itself is only possible from the
/// sixth meal, so it is the next step there and never an early one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Milestone {
    /// The flag name in `petBond_v1`'s `milestones` object. Stable: a stored
    /// record keeps working when a later build renames its lines.
    pub id: &'static str,
    /// Meals accepted the milestone is proven by.
    pub meals: u32,
    /// Whether the first touch must also stand (`connectedBond` in either
    /// order: the twelfth meal may come before or after the touch).
    pub requires_first_touch: bool,
    /// The i18n key of its line (`pet.accepted` and `pet.petted` are the
    /// confirmations the machine already announces).
    pub i18n_key: &'static str,
    /// The targeted trigger the milestone unlocks. The spontaneous pool
    /// keeps every gesture regardless; only the preview is earned.
    pub preview: Option<MilestonePreview>,
}

impl Milestone {
    /// Whether `meals` and the touch prove this milestone on their own,
    /// without reading a stored flag.
    pub fn earned_by(self, meals: u32, first_touch: bool) -> bool {
        meals >= self.meals && (!self.requires_first_touch || first_touch)
    }
}

/// The milestone table of `petBond_v1`, in progression order.
pub const MILESTONES: &[Milestone] = &[
    Milestone {
        id: "firstMeal",
        meals: 1,
        requires_first_touch: false,
        i18n_key: "pet.accepted",
        preview: None,
    },
    Milestone {
        id: "familiarMeals",
        meals: 3,
        requires_first_touch: false,
        i18n_key: "pet.progress.familiar",
        preview: Some(MilestonePreview::Pose("curious")),
    },
    Milestone {
        id: "tameMeals",
        meals: 6,
        requires_first_touch: false,
        i18n_key: "pet.progress.tame",
        preview: Some(MilestonePreview::Gesture(Gesture::InspectSpot)),
    },
    Milestone {
        id: "firstTouch",
        meals: 0,
        requires_first_touch: true,
        i18n_key: "pet.petted",
        preview: None,
    },
    Milestone {
        id: "connectedBond",
        meals: 12,
        requires_first_touch: true,
        i18n_key: "pet.progress.connected",
        preview: Some(MilestonePreview::Gesture(Gesture::Greet)),
    },
    Milestone {
        id: "sharedMeals25",
        meals: 25,
        requires_first_touch: true,
        i18n_key: "pet.progress.shared25",
        preview: Some(MilestonePreview::Gesture(Gesture::Groom)),
    },
    Milestone {
        id: "sharedMeals50",
        meals: 50,
        requires_first_touch: true,
        i18n_key: "pet.progress.shared50",
        preview: Some(MilestonePreview::Pose("happy")),
    },
];

/// The milestone a `milestones` flag name stands for.
pub fn milestone_by_id(id: &str) -> Option<Milestone> {
    MILESTONES
        .iter()
        .find(|milestone| milestone.id == id)
        .copied()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BondAction {
    /// The visible-time clock belongs to one stored meal stamp. A different
    /// stamp means an import reached Rust before the page saw its snapshot.
    Meal {
        now_ms: u64,
        visible_age_ms: Option<(u64, u64)>,
    },
    Touch,
    Invite,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BondReaction {
    pub changed: bool,
    pub notice: Option<&'static str>,
    pub preview: Option<&'static str>,
}

impl Bond {
    /// Work on a candidate only. A changed reaction belongs to the caller
    /// after confirmation, never to the optimistic storage mirror.
    pub fn apply(&mut self, action: BondAction) -> BondReaction {
        let mut reaction = BondReaction::default();
        if !self.writable {
            reaction.notice = Some("pet.invalidBond");
            return reaction;
        }
        let tame = milestone_by_id("tameMeals")
            .expect("the milestone table")
            .meals;
        match action {
            BondAction::Meal {
                now_ms,
                visible_age_ms,
            } => {
                if let Some(stamp) = self.last_meal_at {
                    let age = match visible_age_ms {
                        Some((at, age)) if at == stamp => age,
                        _ => now_ms.saturating_sub(stamp),
                    };
                    if age < 30_000 {
                        reaction.notice = Some("pet.full");
                        return reaction;
                    }
                }
                let before = self.progress();
                self.meals = self.meals.saturating_add(1);
                self.last_meal_at = Some(now_ms);
                let after = self.progress();
                reaction.notice = Some(if self.meals == tame {
                    "pet.invite"
                } else {
                    after
                        .highest_new_since(&before)
                        .map_or("pet.accepted", |m| m.i18n_key)
                });
                reaction.preview = ["sharedMeals25", "familiarMeals"]
                    .into_iter()
                    .find(|id| after.is_earned(id));
            }
            BondAction::Touch => {
                if self.meals < tame {
                    reaction.notice = Some("pet.shy");
                    return reaction;
                }
                if self.first_touch {
                    return reaction;
                }
                self.first_touch = true;
                reaction.notice = Some("pet.petted");
            }
            BondAction::Invite => {
                reaction.notice = Some("pet.invite");
                if self.milestones.get("invitation") == Some(&true) {
                    return reaction;
                }
                self.milestones.insert("invitation".to_owned(), true);
            }
        }
        self.milestones = self.merged_milestones();
        reaction.changed = true;
        reaction
    }
}

/// One milestone against a bond: proven by the counts, carried by the
/// record, or still ahead with what it still needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MilestoneState {
    pub milestone: Milestone,
    /// Derived from the counts or carried by a stored flag: a flag the
    /// record already earned stays earned even in a record whose counts a
    /// foreign writer lowered.
    pub earned: bool,
    /// The record's own `milestones` flag stands at `true`.
    pub stored: bool,
    /// The counts alone prove it (`Milestone::earned_by`).
    pub derived: bool,
    /// Meals still ahead of the threshold, saturated at the bound: at
    /// `u32::MAX` nothing is ahead and nothing wraps.
    pub meals_remaining: u32,
    /// The threshold is met and only the first touch is missing.
    pub touch_missing: bool,
}

/// The whole progression a bond proves, for the settings card and for the
/// preview gates. Derived from the stored record alone: no clock, no
/// session activity and no click counter feeds it, so a pause of weeks
/// changes nothing and a preview earns nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BondProgress {
    pub stage: &'static str,
    pub meals: u32,
    pub first_touch: bool,
    pub states: Vec<MilestoneState>,
}

impl BondProgress {
    /// The state of one milestone by its flag name.
    pub fn state(&self, id: &str) -> Option<&MilestoneState> {
        self.states.iter().find(|state| state.milestone.id == id)
    }

    /// Whether a milestone stands earned, by derivation or by its flag.
    pub fn is_earned(&self, id: &str) -> bool {
        self.state(id).is_some_and(|state| state.earned)
    }

    /// The earned milestones in progression order.
    pub fn earned(&self) -> impl Iterator<Item = Milestone> + '_ {
        self.states
            .iter()
            .filter(|state| state.earned)
            .map(|state| state.milestone)
    }

    /// The first milestone not yet earned: the one explicit next condition
    /// the settings card names. `None` is the end state.
    pub fn next(&self) -> Option<&MilestoneState> {
        self.states.iter().find(|state| !state.earned)
    }

    /// Whether every milestone stands earned.
    pub fn is_complete(&self) -> bool {
        self.states.iter().all(|state| state.earned)
    }

    /// The milestones this progress earned that `previous` had not, in
    /// progression order. Re-deriving the same bond earns nothing twice, so
    /// a repeated event announces nothing twice.
    pub fn newly_earned_since(&self, previous: &BondProgress) -> Vec<Milestone> {
        self.states
            .iter()
            .filter(|state| state.earned && !previous.is_earned(state.milestone.id))
            .map(|state| state.milestone)
            .collect()
    }

    /// The highest milestone `previous` had not earned, by progression
    /// order: at most one announcement per mutation names this one.
    pub fn highest_new_since(&self, previous: &BondProgress) -> Option<Milestone> {
        self.states
            .iter()
            .rev()
            .find(|state| state.earned && !previous.is_earned(state.milestone.id))
            .map(|state| state.milestone)
    }
}

/// The progression of one bond state: the stage the counts decide, and per
/// milestone whether the counts prove it, the record carries it, and what
/// it still needs. Pure arithmetic on `u32` counts, saturating at the bound.
pub fn bond_progress(
    meals: u32,
    first_touch: bool,
    stored_flags: &BTreeMap<String, bool>,
) -> BondProgress {
    let states = MILESTONES
        .iter()
        .map(|milestone| {
            let derived = milestone.earned_by(meals, first_touch);
            let stored = stored_flags.get(milestone.id) == Some(&true);
            MilestoneState {
                milestone: *milestone,
                earned: derived || stored,
                stored,
                derived,
                meals_remaining: milestone.meals.saturating_sub(meals),
                touch_missing: milestone.requires_first_touch
                    && !first_touch
                    && meals >= milestone.meals,
            }
        })
        .collect();
    BondProgress {
        stage: bond_stage(meals, first_touch),
        meals,
        first_touch,
        states,
    }
}

/// How long the pet stays off so the presence share meets the frequency.
/// Below 30 s of budget the base stands; after that it corrects toward the target.
pub fn off_duration(freq: &str, in_target: f64, vis: f64, behind: f64, off: f64) -> f64 {
    let target = match freq {
        "rare" => 0.45,
        "often" => 0.8,
        _ => 0.65,
    };
    let total = vis + behind + off;
    let base = in_target * (1.0 - target) / target;
    if total < 30.0 {
        return base;
    }
    let present = (vis + behind) / total;
    (base * (1.0 + (present - target) * 3.0)).max(3.0)
}

/// Which side of the presence cycle the pet is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresencePhase {
    /// On the page: visible seconds count against the stay.
    In,
    /// Behind an edge: the absence was charged to the budget once.
    Off,
}

/// The presence clock of `ui/pet.js`: a stay of `in_target` visible seconds
/// (`s.inTarget`/`s.inElapsed`, :671), then the absence `off_duration`
/// prescribes (:683), charged to the budget the next absence is read from
/// (:703, :708). A hidden document and a match spend no time, so the clock
/// pauses instead of running down behind the user's back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Presence {
    pub phase: PresencePhase,
    pub in_target: f64,
    /// Visible seconds of the current stay.
    pub elapsed: f64,
    /// Seconds of the current absence that are still ahead.
    pub away: f64,
    /// Visible seconds in total, the share the budget corrects toward.
    pub vis: f64,
    /// Away seconds in total.
    pub off: f64,
}

impl Presence {
    /// The pet at the edge of the page, about to walk in (`planEnter`, :671).
    pub fn entering(in_target: f64) -> Self {
        Self {
            phase: PresencePhase::In,
            in_target,
            elapsed: 0.0,
            away: 0.0,
            vis: 0.0,
            off: 0.0,
        }
    }

    /// The pet an offered tuft invites back (`ui/pet.js:719`). The offer ends
    /// the absence; it does not start a new cycle, so the visible and away
    /// seconds the frequency reads keep the share they already have, exactly
    /// as the timed return of [`Presence::advance`]. Only the stay starts
    /// over: a resumed `elapsed` of a spent stay would send the invited pet
    /// off on its next tick.
    pub fn resuming(self, in_target: f64) -> Self {
        Self {
            phase: PresencePhase::In,
            in_target,
            elapsed: 0.0,
            away: 0.0,
            ..self
        }
    }

    /// Whether the page paints the pet right now.
    pub fn shows(&self) -> bool {
        self.phase == PresencePhase::In
    }

    /// One tick of the page clock. `visible == false` is a hidden document or
    /// a match: that time is neither presence nor absence, so neither side of
    /// the cycle moves. `idle == false` is an open input or a running action:
    /// the second still counts toward the visible budget, but it spends no
    /// stay, like `s.inElapsed` in `ui/pet.js:703`. Returns true when the
    /// cycle changed sides.
    pub fn advance(&mut self, freq: &str, dt: f64, visible: bool, idle: bool) -> bool {
        if !visible || dt <= 0.0 {
            return false;
        }
        match self.phase {
            PresencePhase::In => {
                if idle {
                    self.elapsed += dt;
                }
                self.vis += dt;
                if self.elapsed < self.in_target {
                    return false;
                }
                // The budget the exit is read from still excludes the absence
                // it is about to spend (`offDuration()` runs before the off
                // action adds `d`, pet.js:683 vs :708).
                let away = off_duration(freq, self.in_target, self.vis, 0.0, self.off);
                self.away = away;
                self.off += away;
                self.phase = PresencePhase::Off;
                true
            }
            PresencePhase::Off => {
                self.away -= dt;
                if self.away > 0.0 {
                    return false;
                }
                self.away = 0.0;
                self.elapsed = 0.0;
                self.phase = PresencePhase::In;
                true
            }
        }
    }
}

/// `?pet=off` is the URL opt-out of `ui/pet.js:5`. It is its own parameter:
/// `pethour` and `pet=debug` are not the off switch.
pub fn pet_off(search: &str) -> bool {
    query_pairs(search).any(|(name, value)| name == "pet" && value == Some("off"))
}

/// `bondStage`: meals and the first touch decide the stage. The thresholds
/// are the milestone table's (`connectedBond`, `tameMeals`, `familiarMeals`,
/// `firstMeal`), so the stage and the progression cannot drift apart.
pub fn bond_stage(meals: u32, first_touch: bool) -> &'static str {
    let meals_of = |id: &str| milestone_by_id(id).expect("the milestone table").meals;
    if meals >= meals_of("connectedBond") && first_touch {
        "connected"
    } else if meals >= meals_of("tameMeals") {
        "tame"
    } else if meals >= meals_of("familiarMeals") {
        "familiar"
    } else if meals >= meals_of("firstMeal") {
        "skeptical"
    } else {
        "stranger"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diagonal_step_is_shorter_than_the_two_orthogonal_steps() {
        let grid = Grid::build(200.0, 200.0, &[]);
        let from = 8 * grid.gw + 8;
        let to = 9 * grid.gw + 9;
        let path = astar(&grid, from, to).expect("a free diagonal");
        assert!(path.len() <= 2, "the diagonal is one step, not two");
    }

    /// A page split by a wall has two pockets; the walk crosses only the
    /// bigger one, so the pose never comes from two cells without a path.
    ///
    /// The wall is a hard obstacle, so its soft margin blocks the cells beside
    /// it: an unwalkable left cell would make `astar` answer `None` on its
    /// first line and the assertion would prove nothing about connectivity.
    /// The left cell therefore sits outside the margin, and its walkability is
    /// asserted before the walk.
    #[test]
    fn the_pocket_is_the_one_a_walk_can_cross() {
        let wall = Rect {
            x: 36.0,
            y: 0.0,
            w: 4.0,
            h: 80.0,
        };
        let grid = Grid::build(200.0, 80.0, &[wall]);
        let (from, to) = largest_region(&grid).expect("the free side is a pocket");
        assert!(from % grid.gw > 10 && to % grid.gw > 10, "{from} {to}");
        assert!(astar(&grid, from, to).is_some(), "the pocket connects");
        // The left pocket's first free row and column, away from the page edge
        // and from the wall's soft margin.
        let left = 4 * grid.gw + 3;
        assert_eq!(grid.walk[left], 1, "the left pocket cell is walkable");
        assert!(
            astar(&grid, left, to).is_none(),
            "the small pocket is a different region"
        );
    }

    #[test]
    fn a_blocked_corner_refuses_the_diagonal() {
        let mut grid = Grid::build(200.0, 200.0, &[]);
        let from = 8 * grid.gw + 8;
        let to = 9 * grid.gw + 9;
        grid.walk[8 * grid.gw + 9] = 0;
        grid.walk[9 * grid.gw + 8] = 0;
        let path = astar(&grid, from, to).expect("the long way remains");
        assert!(path.len() > 2, "the blocked corner is not a diagonal step");
    }

    /// The anchor's row is clamped with the measured height, not with the
    /// rounded-up cell count: `m.anchor` in `ui/pet.js:253` uses `g.H`, which
    /// on a 78 px page is 78 while `gh * CELL` is 80.
    #[test]
    fn the_anchor_clamps_with_the_measured_height() {
        let grid = Grid::build(200.0, 78.0, &[]);
        let last_row = (grid.gh - 1) * grid.gw + 5;
        let (x, y) = anchor(&grid, last_row);
        assert_eq!(y, 78.0, "the measured height is the row's ceiling");
        assert_eq!(x, 5.0 * CELL + 2.0, "the column keeps its own anchor");
        // A page shorter than one cell row keeps its cells but never poses
        // the pet below its own bottom edge.
        let tiny = Grid::build(60.0, 30.0, &[]);
        let (_, y) = anchor(&tiny, (tiny.gh - 1) * tiny.gw);
        assert_eq!(y, 30.0);
    }

    /// A record of a newer app is read-only and keeps its own counts: the
    /// machine of `ui/pet.js` reads the same three fields before it offers a
    /// meal (`Bond::read` is the shell's verdict that reaches `writable`).
    #[test]
    fn an_unknown_bond_is_not_writable() {
        for raw in [
            r#"{"schemaVersion":99,"mealsAccepted":77}"#,
            "{broken",
            r#"{"schemaVersion":1,"mealsAccepted":-1}"#,
        ] {
            let bond = Bond::read(Some(raw));
            assert!(!bond.writable, "{raw}");
            assert_eq!(bond.meals, 0, "{raw}");
        }
        assert!(Bond::read(None).writable);
        let kept = Bond::read(Some(
            r#"{"schemaVersion":1,"mealsAccepted":3,"firstTouch":true,"milestones":{}}"#,
        ));
        assert!(kept.writable && kept.meals == 3 && kept.first_touch);
    }

    /// The milestone table is the one threshold list: ids, meal counts,
    /// touch conditions and announcement keys in progression order, with
    /// the previews the existing gestures and frames already paint.
    #[test]
    fn the_milestone_table_carries_the_progression() {
        let table: Vec<(&str, u32, bool, Option<MilestonePreview>)> = MILESTONES
            .iter()
            .map(|m| (m.id, m.meals, m.requires_first_touch, m.preview))
            .collect();
        assert_eq!(
            table,
            [
                ("firstMeal", 1, false, None),
                (
                    "familiarMeals",
                    3,
                    false,
                    Some(MilestonePreview::Pose("curious"))
                ),
                (
                    "tameMeals",
                    6,
                    false,
                    Some(MilestonePreview::Gesture(Gesture::InspectSpot))
                ),
                ("firstTouch", 0, true, None),
                (
                    "connectedBond",
                    12,
                    true,
                    Some(MilestonePreview::Gesture(Gesture::Greet))
                ),
                (
                    "sharedMeals25",
                    25,
                    true,
                    Some(MilestonePreview::Gesture(Gesture::Groom))
                ),
                (
                    "sharedMeals50",
                    50,
                    true,
                    Some(MilestonePreview::Pose("happy"))
                ),
            ]
        );
        for milestone in MILESTONES {
            assert!(milestone_by_id(milestone.id) == Some(*milestone));
        }
        assert_eq!(milestone_by_id("invitation"), None);
        assert_eq!(milestone_by_id(""), None);
    }

    /// Each threshold earns directly under and at its count, with and
    /// without the touch the touch-bound milestones need.
    #[test]
    fn milestones_earn_at_their_threshold_and_not_below() {
        let earned = |id: &str, meals: u32, touch: bool| {
            milestone_by_id(id)
                .expect("a table id")
                .earned_by(meals, touch)
        };
        for (id, meals) in [
            ("firstMeal", 1),
            ("familiarMeals", 3),
            ("tameMeals", 6),
            ("connectedBond", 12),
            ("sharedMeals25", 25),
            ("sharedMeals50", 50),
        ] {
            assert!(!earned(id, meals - 1, true), "{id} below {meals}");
            assert!(earned(id, meals, true), "{id} at {meals}");
        }
        // The touch-bound milestones stay unearned without the touch, at
        // and far above their count.
        for (id, meals) in [
            ("connectedBond", 12),
            ("sharedMeals25", 25),
            ("sharedMeals50", 50),
        ] {
            assert!(!earned(id, meals, false), "{id} at {meals} touchless");
            assert!(!earned(id, u32::MAX, false), "{id} at the bound touchless");
        }
        // The meal-only milestones earn touchless.
        assert!(earned("familiarMeals", 3, false));
        assert!(earned("tameMeals", 6, false));
        // The first touch proves itself, at any count the touch allows.
        assert!(!earned("firstTouch", 6, false));
        assert!(earned("firstTouch", 6, true));
    }

    /// A late first touch earns every touch-bound milestone its meal count
    /// already passed, in one step; the touch arriving first earns them as
    /// the meals cross, in either order (`connectedBond`).
    #[test]
    fn a_late_first_touch_unlocks_what_the_meals_already_proved() {
        for meals in [12, 25, 50] {
            let before = bond_progress(meals, false, &BTreeMap::new());
            assert!(!before.is_earned("connectedBond") || meals < 12);
            let after = bond_progress(meals, true, &BTreeMap::new());
            assert!(after.is_earned("firstTouch"), "{meals} touch");
            assert!(after.is_earned("connectedBond"), "{meals} connected");
            assert_eq!(
                after.state("sharedMeals25").expect("a state").earned,
                meals >= 25,
                "{meals} shared25"
            );
            assert_eq!(
                after.state("sharedMeals50").expect("a state").earned,
                meals >= 50,
                "{meals} shared50"
            );
        }
        // Touch first, meals after: the same milestones, crossed one by one.
        let touched = bond_progress(6, true, &BTreeMap::new());
        assert!(touched.is_earned("firstTouch"));
        assert!(!touched.is_earned("connectedBond"));
        assert_eq!(
            touched.next().expect("connected is next").milestone.id,
            "connectedBond"
        );
        let connected = bond_progress(12, true, &BTreeMap::new());
        assert_eq!(
            connected.highest_new_since(&touched),
            milestone_by_id("connectedBond")
        );
    }

    /// The next unanswered milestone is the explicit next condition: meals
    /// ahead of it, or only the touch missing. `invitation` is no milestone
    /// and never becomes the next step.
    #[test]
    fn the_next_milestone_names_what_is_still_missing() {
        let fresh = bond_progress(0, false, &BTreeMap::new());
        let next = fresh.next().expect("firstMeal is next");
        assert_eq!(next.milestone.id, "firstMeal");
        assert_eq!(next.meals_remaining, 1);
        assert!(!next.touch_missing);

        let familiar = bond_progress(3, false, &BTreeMap::new());
        assert_eq!(
            familiar.next().expect("tame is next").milestone.id,
            "tameMeals"
        );
        assert_eq!(familiar.next().expect("tame is next").meals_remaining, 3);

        // At six meals without the touch, the touch is the next step.
        let six = bond_progress(6, false, &BTreeMap::new());
        let next = six.next().expect("the touch is next");
        assert_eq!(next.milestone.id, "firstTouch");
        assert!(next.touch_missing);
        assert_eq!(next.meals_remaining, 0);

        // Twelve meals touchless: still the touch, and `connectedBond`
        // reports the same missing touch behind it.
        let twelve = bond_progress(12, false, &BTreeMap::new());
        assert_eq!(
            twelve.next().expect("the touch is next").milestone.id,
            "firstTouch"
        );
        let connected = twelve.state("connectedBond").expect("a state");
        assert!(connected.touch_missing);
        assert_eq!(connected.meals_remaining, 0);

        // The invitation flag of the sixth-meal offer earns nothing here:
        // it stays coupled to the offer, not invented from six meals.
        let invited = bond_progress(6, false, &BTreeMap::from([("invitation".to_owned(), true)]));
        assert!(!invited.is_earned("firstTouch"));
        assert_eq!(
            invited.next().expect("the touch is next").milestone.id,
            "firstTouch"
        );

        let done = bond_progress(50, true, &BTreeMap::new());
        assert!(done.is_complete());
        assert!(done.next().is_none());
        assert_eq!(done.earned().count(), MILESTONES.len());
    }

    /// An old record derives its earned milestones from its counts at once,
    /// without a single flag stored; the flags it does carry stay earned
    /// even where the counts no longer prove them, and a `false` flag
    /// earns nothing.
    #[test]
    fn old_records_derive_and_stored_flags_stay_earned() {
        let old = Bond::read(Some(
            r#"{"schemaVersion":1,"mealsAccepted":25,"firstTouch":true,"milestones":{"invitation":true}}"#,
        ));
        assert!(old.writable);
        let progress = old.progress();
        for id in [
            "firstMeal",
            "familiarMeals",
            "tameMeals",
            "firstTouch",
            "connectedBond",
            "sharedMeals25",
        ] {
            let state = progress.state(id).expect(id);
            assert!(state.derived && state.earned && !state.stored, "{id}");
        }
        assert!(!progress.is_earned("sharedMeals50"));
        assert_eq!(progress.stage, "connected");

        let carried = bond_progress(
            1,
            false,
            &BTreeMap::from([
                ("sharedMeals50".to_owned(), true),
                ("tameMeals".to_owned(), false),
            ]),
        );
        let shared = carried.state("sharedMeals50").expect("a state");
        assert!(shared.earned && shared.stored && !shared.derived);
        let tame = carried.state("tameMeals").expect("a state");
        assert!(!tame.earned && !tame.stored && !tame.derived);
    }

    /// The write after an old record carries every derived flag in the same
    /// record, keeps the foreign ones, and a second derivation changes
    /// nothing: no write storm, no second announcement.
    #[test]
    fn merging_derived_flags_is_idempotent_and_keeps_foreign_flags() {
        let old = Bond::read(Some(
            r#"{"schemaVersion":1,"mealsAccepted":12,"firstTouch":true,"milestones":{"invitation":true,"someFutureFlag":true}}"#,
        ));
        let merged = old.merged_milestones();
        for id in [
            "firstMeal",
            "familiarMeals",
            "tameMeals",
            "firstTouch",
            "connectedBond",
        ] {
            assert_eq!(merged.get(id), Some(&true), "{id}");
        }
        assert_eq!(merged.get("invitation"), Some(&true));
        assert_eq!(merged.get("someFutureFlag"), Some(&true));
        assert_eq!(merged.get("sharedMeals25"), None);

        let carried = Bond {
            milestones: merged.clone(),
            ..old.clone()
        };
        assert_eq!(
            carried.merged_milestones(),
            merged,
            "merging twice changes nothing"
        );
        let before = old.progress();
        let after = carried.progress();
        assert!(
            after.newly_earned_since(&before).is_empty(),
            "the carried flags were already derived: no re-announcement"
        );
        assert_eq!(after.highest_new_since(&before), None);
        assert_eq!(after, bond_progress(12, true, &merged));
    }

    /// One mutation announces at most the highest milestone it newly
    /// earned, and the same bond derived again announces nothing.
    #[test]
    fn a_mutation_announces_only_its_highest_new_milestone_once() {
        let before = bond_progress(11, true, &BTreeMap::new());
        let after = bond_progress(12, true, &BTreeMap::new());
        assert_eq!(
            after.newly_earned_since(&before),
            [milestone_by_id("connectedBond").expect("a milestone")]
        );
        assert_eq!(
            after.highest_new_since(&before),
            milestone_by_id("connectedBond")
        );
        assert!(after.newly_earned_since(&after).is_empty());
        assert_eq!(after.highest_new_since(&after), None);

        // A late touch can cross several at once; the highest is the one
        // line, the rest stand earned silently behind it.
        let touchless = bond_progress(50, false, &BTreeMap::new());
        let touched = bond_progress(50, true, &BTreeMap::new());
        let fresh = touched.newly_earned_since(&touchless);
        assert_eq!(
            fresh.iter().map(|m| m.id).collect::<Vec<_>>(),
            [
                "firstTouch",
                "connectedBond",
                "sharedMeals25",
                "sharedMeals50"
            ]
        );
        assert_eq!(
            touched.highest_new_since(&touchless),
            milestone_by_id("sharedMeals50")
        );
    }

    /// Both sides of the bound: `u32::MAX` is a writable record whose
    /// remaining counts saturate instead of wrapping; one past it, a
    /// negative, a fractional count or a non-boolean flag is foreign and
    /// stays unwritten with its milestones unread.
    #[test]
    fn the_bond_bound_is_u32_max_on_both_sides() {
        let at_max = Bond::read(Some(
            r#"{"schemaVersion":1,"mealsAccepted":4294967295,"firstTouch":true,"milestones":{}}"#,
        ));
        assert!(at_max.writable);
        assert_eq!(at_max.meals, u32::MAX);
        let progress = at_max.progress();
        assert!(progress.is_complete());
        for state in &progress.states {
            assert_eq!(state.meals_remaining, 0, "{}", state.milestone.id);
        }
        assert!(at_max.merged_milestones()["sharedMeals50"]);

        for raw in [
            r#"{"schemaVersion":1,"mealsAccepted":4294967296,"firstTouch":true,"milestones":{}}"#,
            r#"{"schemaVersion":1,"mealsAccepted":1.5,"firstTouch":true,"milestones":{}}"#,
            r#"{"schemaVersion":1,"mealsAccepted":-1,"firstTouch":true,"milestones":{}}"#,
            r#"{"schemaVersion":1,"mealsAccepted":3,"firstTouch":true,"milestones":{"firstMeal":"yes"}}"#,
            r#"{"schemaVersion":1,"mealsAccepted":3,"firstTouch":true}"#,
            r#"{"schemaVersion":2,"mealsAccepted":3,"firstTouch":true,"milestones":{}}"#,
            r#"{"schemaVersion":1,"mealsAccepted":3,"firstTouch":"yes","milestones":{}}"#,
        ] {
            let bond = Bond::read(Some(raw));
            assert!(!bond.writable, "{raw}");
            assert_eq!(bond.meals, 0, "{raw}");
            assert!(bond.milestones.is_empty(), "{raw}");
        }
    }

    /// A milestone preview plays on the idle loop without touching the
    /// draw: a played gesture fills its steps and the loop holds again, a
    /// solo pose stands for its seconds and is no gesture for the history.
    #[test]
    fn a_preview_plays_on_the_idle_loop_and_holds_again() {
        assert_eq!(Gesture::from_name("greet"), Some(Gesture::Greet));
        assert_eq!(
            Gesture::from_name("inspectSpot"),
            Some(Gesture::InspectSpot)
        );
        assert_eq!(Gesture::from_name("groom"), Some(Gesture::Groom));
        assert_eq!(Gesture::from_name("roam"), None);
        assert_eq!(Gesture::from_name(""), None);

        let mut idle = IdlePose::new(None);
        idle.play(Gesture::Groom);
        assert_eq!(idle.gesture(), Some(Gesture::Groom));
        let mut keys = Vec::new();
        // Clean (1.4 s) and happy (0.7 s) at 0.12 s a tick: eighteen ticks
        // spend the gesture before the hold draws the next one.
        for _ in 0..18 {
            keys.push(idle.advance(0.12, 0.5).key);
        }
        assert!(keys.iter().any(|key| key.starts_with("clean")), "{keys:?}");
        assert!(keys.iter().any(|key| key.starts_with("happy")), "{keys:?}");
        assert_eq!(idle.gesture(), None, "the played gesture ends in the hold");

        let mut solo = IdlePose::new(None);
        solo.play_preview(MilestonePreview::Pose("curious"));
        assert_eq!(solo.gesture(), None, "a solo pose is no drawn gesture");
        assert_eq!(solo.advance(0.12, 0.5).key, "curious");
        solo.advance(1.0, 0.5);
        let settled = solo.advance(0.12, 0.5);
        assert!(
            settled.key == "idle0" || settled.key == "idle1",
            "the hold follows the pose: {}",
            settled.key
        );
    }

    /// The idle cadence of `spriteFor("idle")`: two idles in 0.8 s windows
    /// and a blink in the last 0.2 s of each 3.4 s window.
    #[test]
    fn the_idle_drawing_swaps_and_blinks_on_the_pages_cadence() {
        assert_eq!(sprite_key("idle", 0.0), "idle0");
        assert_eq!(sprite_key("idle", 0.7), "idle0");
        assert_eq!(sprite_key("idle", 0.8), "idle1", "the 0.8 s window turns");
        assert_eq!(sprite_key("idle", 1.6), "idle0");
        assert_eq!(sprite_key("idle", 3.1), "idle1");
        assert_eq!(sprite_key("idle", 3.25), "blink", "the last 0.2 s blink");
        assert_eq!(sprite_key("idle", 3.4), "idle0", "a new window starts");
        assert_eq!(sprite_key("inspect", 2.5), "blink");
        assert_eq!(sprite_key("inspect", 1.0), "inspect");
        assert_eq!(sprite_key("curious", 9.0), "curious");
        assert_eq!(sprite_key("wave", 0.0), "wave1");
        assert_eq!(sprite_key("wave", 0.25), "wave0");
        assert_eq!(sprite_key("no-such-pose", 0.0), "idle0");
    }

    /// The pool of `planNext`: three equal weights split the draw at a third,
    /// the previous stand's gesture never comes back, and one cycle plays all
    /// three before a gesture repeats. The port's pool is shorter than the
    /// page's ten activities, because every other one plans a walk the
    /// measured pocket owns — the documented deviation.
    #[test]
    fn the_gestures_are_drawn_by_weight_and_never_repeat() {
        assert_eq!(next_gesture(0.0, None), Gesture::Greet);
        assert_eq!(next_gesture(0.33, None), Gesture::Greet);
        assert_eq!(next_gesture(0.34, None), Gesture::InspectSpot);
        assert_eq!(next_gesture(0.66, None), Gesture::InspectSpot);
        assert_eq!(next_gesture(0.67, None), Gesture::Groom);
        assert_eq!(next_gesture(0.99, None), Gesture::Groom);
        assert_eq!(
            next_gesture(0.1, Some(Gesture::Greet)),
            Gesture::InspectSpot
        );
        assert_eq!(
            next_gesture(0.9, Some(Gesture::InspectSpot)),
            Gesture::Groom
        );
        assert_eq!(
            next_gesture(0.9, Some(Gesture::Groom)),
            Gesture::InspectSpot
        );
        assert_eq!(Gesture::Greet.name(), "greet");
        assert_eq!(Gesture::InspectSpot.name(), "inspectSpot");
        assert_eq!(Gesture::Groom.name(), "groom");
        // Nothing repeats until the pool is used, and the gesture of the
        // previous cycle stays out of the first draw of the next one.
        let mut draw = GestureDraw::new();
        let mut drawn = Vec::new();
        let mut previous = None;
        for _ in 0..6 {
            let gesture = draw.next(0.5, previous);
            drawn.push(gesture);
            previous = Some(gesture);
        }
        for cycle in drawn.chunks(3) {
            assert!(
                cycle[0] != cycle[1] && cycle[1] != cycle[2] && cycle[0] != cycle[2],
                "a cycle plays every gesture once: {drawn:?}"
            );
            let mut names: Vec<&str> = cycle.iter().map(|gesture| gesture.name()).collect();
            names.sort_unstable();
            assert_eq!(names, ["greet", "groom", "inspectSpot"], "{drawn:?}");
        }
        // A roam is the page's 60-420 px target, 4 px per cell.
        assert_eq!(roam_cells(0.0), 15);
        assert_eq!(roam_cells(1.0), 105);
        assert_eq!(roam_cells(2.0), 105, "an impossible draw stays in reach");
        assert_eq!(roam_cells(0.5), 60);
        // One stretch yields to the idle hold within a few seconds: the short
        // draw stays, the long one is walked in capped stretches.
        assert_eq!(stretch_cells(0.0), 15);
        assert_eq!(stretch_cells(0.5), STRETCH_CELLS);
        assert_eq!(stretch_cells(1.0), STRETCH_CELLS);
        assert_eq!(STRETCH_CELLS, 25);
    }

    /// A run of the idle loop reaches the blink frames the page advertises
    /// (`spriteFor` of `ui/pet.js:745`): the 3.4 s idle window, the 2.6 s
    /// inspect window. The clock counts across the steps, so a stand that runs
    /// into a window blinks instead of restarting its timer at every pose.
    /// The ordered keys are the plan of `planActivity` (`:630-631`) with one
    /// facing per look, and the settle keeps the footprint of the stand.
    #[test]
    fn a_run_of_the_idle_loop_reaches_the_blink_frames() {
        let mut idle = IdlePose::new(None);
        let mut hold = Vec::new();
        while idle.gesture().is_none() {
            assert!(idle.holding(), "the stand starts with the hold");
            hold.push(idle.advance(0.05, 0.0));
        }
        assert!(
            hold.iter().any(|frame| frame.key == "idle1"),
            "the hold turns"
        );
        // The tick that ran the hold out paints the stand's first frame: it
        // belongs to the stand, not to the hold.
        let mut stand = vec![hold.pop().expect("the boundary tick painted a frame")];
        let mut faces = Vec::new();
        while let Some(gesture) = idle.gesture() {
            assert_eq!(gesture, Gesture::Greet, "the pool starts with greet");
            let frame = idle.advance(0.05, 0.0);
            if faces.last() != Some(&frame.face) {
                faces.push(frame.face);
            }
            stand.push(frame);
        }
        assert_eq!(stand[0].key, "curious", "the first look opens the stand");
        assert_eq!(faces, [Face::Left, Face::Right], "the wave looks both ways");
        // The runs of one pose: the two looks share their key, so they are one
        // run of `curious`; the turn between them is the facing above. Then
        // the wave and the settle, whose idle drawing blinks.
        let mut poses = Vec::new();
        for frame in &stand {
            let pose = if frame.key.starts_with("wave") {
                "wave"
            } else if frame.key.starts_with("idle") || frame.key == "blink" {
                "idle"
            } else {
                frame.key
            };
            if poses.last() != Some(&pose) {
                poses.push(pose);
            }
        }
        assert_eq!(poses, ["curious", "wave", "idle"]);
        assert!(
            stand.iter().any(|frame| frame.key == "blink"),
            "the stand reaches the 3.4 s blink window: {:?}",
            stand.iter().map(|frame| frame.key).collect::<Vec<_>>()
        );
        assert!(
            stand.len() >= 50,
            "the stand runs its own seconds: {}",
            stand.len()
        );

        // `inspectSpot` follows in the pool and reaches its own window, and a
        // longer run blinks more than once.
        let mut idle = IdlePose::new(Some(Gesture::Greet));
        let mut keys = Vec::new();
        for _ in 0..400 {
            keys.push(idle.advance(0.05, 0.0).key);
        }
        assert!(keys.contains(&"inspect"), "{keys:?}");
        assert!(
            keys.iter().filter(|key| **key == "blink").count() >= 2,
            "the run blinks on its cadence: {keys:?}"
        );
    }

    /// The groom of `ui/pet.js:637` and its two keys, and the page's own
    /// fallbacks for a pose the sprite table does not know.
    #[test]
    fn the_groom_paints_its_two_keys() {
        assert_eq!(
            Gesture::Groom.steps(),
            &[
                GestureStep::Pose {
                    pose: "clean",
                    seconds: 1.4
                },
                GestureStep::Pose {
                    pose: "happy",
                    seconds: 0.7
                },
            ]
        );
        assert_eq!(sprite_key("clean", 0.0), "clean1");
        assert_eq!(sprite_key("clean", 0.3), "clean0");
        assert_eq!(sprite_key("happy", 0.0), "happy1");
        assert_eq!(sprite_key("happy", 0.16), "happy0");
        assert_ne!(frame("clean0"), frame("idle0"));
        assert_ne!(frame("happy0"), frame("idle0"));
    }

    /// The loop the walk hands over to: a one-second hold of the idle drawing,
    /// then the drawn gesture step by step, then the hold again. A turn spends
    /// no time, so a look can turn inside one tick.
    #[test]
    fn the_idle_loop_plays_the_hold_and_the_gesture_in_order() {
        let mut idle = IdlePose::new(None);
        let mut hold = Vec::new();
        // The hold is one second; the tick that runs it out starts the gesture.
        while idle.gesture().is_none() && hold.len() < 20 {
            hold.push(idle.advance(0.1, 0.2));
        }
        assert!(
            (10..=11).contains(&hold.len()),
            "the hold lasts a second: {}",
            hold.len()
        );
        let started = hold.pop().expect("a gesture started");
        assert_eq!((started.key, started.face), ("curious", Face::Left));
        assert!(hold
            .iter()
            .all(|frame| matches!(frame.key, "idle0" | "idle1")));
        assert_eq!(hold[hold.len() - 1].face, Face::Left, "the hold faces left");

        // The draw (0.2, below one half) picks `greet`: look left, look right,
        // wave, settle.
        assert_eq!(idle.gesture(), Some(Gesture::Greet));
        let mut seen = Vec::new();
        let mut right = None;
        for _ in 0..30 {
            let frame = idle.advance(0.1, 0.2);
            if frame.face == Face::Right && right.is_none() {
                right = Some(frame.key);
            }
            seen.push(frame.key);
        }
        assert_eq!(right, Some("curious"), "the second look turns right");
        assert!(
            seen.iter().any(|key| key.starts_with("wave")),
            "the wave follows the two looks: {seen:?}"
        );
        assert!(
            seen.contains(&"idle0") || seen.contains(&"idle1"),
            "the gesture settles in the idle drawing: {seen:?}"
        );

        // The next stand cannot repeat `greet`: the same draw plays
        // `inspectSpot`.
        let mut next = IdlePose::new(Some(Gesture::Greet));
        let mut keys = Vec::new();
        for _ in 0..40 {
            keys.push(next.advance(0.1, 0.2).key);
        }
        assert!(keys.contains(&"inspect"), "{keys:?}");
    }

    /// A route opens with the hold alone: the idle drawing for one second and
    /// no gesture, so the walk's first stretch starts after a stand. The
    /// gesture belongs to the stands after a stretch.
    #[test]
    fn the_route_opens_with_the_hold_and_no_gesture() {
        let mut idle = IdlePose::new(None);
        let mut keys = Vec::new();
        let mut ticks = 0;
        while idle.holding() {
            keys.push(idle.hold(0.1).key);
            ticks += 1;
            assert!(
                idle.gesture().is_none(),
                "the opening hold plays no gesture"
            );
        }
        assert!(
            (10..=11).contains(&ticks),
            "the opening hold lasts a second: {ticks}"
        );
        assert!(keys.iter().all(|key| matches!(*key, "idle0" | "idle1")));
        assert!(
            keys.contains(&"idle1"),
            "the hold blinks its eyes: {keys:?}"
        );
        // The hold stops at its boundary, so the tick after it draws the
        // gesture the first stand of the route plays.
        assert_eq!(idle.hold(0.1).key, "idle1");
        assert_eq!(idle.advance(0.1, 0.2).key, "curious");
        assert!(idle.gesture().is_some());
    }

    /// A control that newly covers the pose sends the pet to the closest free
    /// cell within reach, and off when nothing is free.
    #[test]
    fn a_newly_covering_control_escapes_or_traps_the_pose() {
        let wall = Rect {
            x: 0.0,
            y: 0.0,
            w: 200.0,
            h: 40.0,
        };
        let grid = Grid::build(200.0, 80.0, &[wall]);
        let free = Pose {
            x: 100.0,
            y: 60.0,
            off: 0.0,
        };
        assert_eq!(cover(&grid, &free, 40.0), Cover::Free);
        // A pose inside the wall is covered; the nearest free cell is below it.
        let under = Pose {
            x: 100.0,
            y: 20.0,
            off: 0.0,
        };
        match cover(&grid, &under, 40.0) {
            Cover::Escape(cell) => {
                let (x, y) = anchor(&grid, cell);
                assert_eq!(grid.walk[cell], 1, "the escape lands on a free cell");
                assert!(y > 40.0, "the escape is below the wall: {y}");
                assert!((x - under.x).abs() <= 40.0, "the escape is within reach");
            }
            other => panic!("expected an escape, got {other:?}"),
        }
        // A page that is all content leaves no cell to escape to.
        let full = Grid::build(200.0, 80.0, &[wall_200x80()]);
        assert_eq!(cover(&full, &free, 40.0), Cover::Trapped);
        // The escape is bounded by the radius: a free cell beyond it is no
        // escape, and the page sends the pet off instead of walking it there.
        let wide = Grid::build(
            400.0,
            80.0,
            &[Rect {
                x: 0.0,
                y: 0.0,
                w: 200.0,
                h: 40.0,
            }],
        );
        let in_wall = Pose {
            x: 190.0,
            y: 20.0,
            off: 0.0,
        };
        assert!(
            matches!(cover(&wide, &in_wall, 40.0), Cover::Escape(_)),
            "a cell below the wall is within reach"
        );
        let long_wall = Grid::build(
            400.0,
            80.0,
            &[Rect {
                x: 0.0,
                y: 0.0,
                w: 400.0,
                h: 76.0,
            }],
        );
        assert_eq!(
            cover(&long_wall, &in_wall, 40.0),
            Cover::Trapped,
            "nothing within 40 px is free"
        );
    }

    fn wall_200x80() -> Rect {
        Rect {
            x: 0.0,
            y: 0.0,
            w: 200.0,
            h: 80.0,
        }
    }

    #[test]
    fn meals_and_the_first_touch_decide_the_stage() {
        assert_eq!(bond_stage(0, false), "stranger");
        assert_eq!(bond_stage(1, false), "skeptical");
        assert_eq!(bond_stage(3, false), "familiar");
        assert_eq!(bond_stage(6, false), "tame");
        assert_eq!(bond_stage(12, false), "tame");
        assert_eq!(bond_stage(12, true), "connected");
    }

    /// The visible budget takes the pet away and the absence it computed
    /// brings it back. The frequency decides how long the absence is, so an
    /// often pet is back while a rare one still stays away.
    #[test]
    fn the_presence_budget_takes_the_pet_away_and_brings_it_back() {
        let often_away = off_duration("often", 45.0, 45.0, 0.0, 0.0);
        let rare_away = off_duration("rare", 45.0, 45.0, 0.0, 0.0);
        assert!(
            rare_away > often_away,
            "rare stays away longer: {rare_away} vs {often_away}"
        );
        let mut often = Presence::entering(45.0);
        let mut rare = Presence::entering(45.0);
        for _ in 0..44 {
            assert!(!often.advance("often", 1.0, true, true));
        }
        assert!(often.shows(), "the stay is not spent before its budget");
        assert!(
            often.advance("often", 1.0, true, true),
            "the 45th second ends it"
        );
        assert_eq!(often.phase, PresencePhase::Off);
        assert!(!often.shows());
        assert_eq!(
            often.off, often_away,
            "the absence is charged to the budget"
        );
        assert_eq!(often.away, often_away);
        for _ in 0..45 {
            rare.advance("rare", 1.0, true, true);
        }
        assert_eq!(rare.phase, PresencePhase::Off);
        // Half of the absence is still away; the second half walks it in.
        let away = often.away;
        assert!(
            !often.advance("often", away * 0.5, true, true),
            "half the absence is still away"
        );
        assert!(
            often.advance("often", away * 0.5, true, true),
            "the absence ends"
        );
        assert_eq!(often.phase, PresencePhase::In, "an often pet is back");
        assert_eq!(often.elapsed, 0.0, "the next stay starts from zero");
        assert_eq!(rare.phase, PresencePhase::Off, "a rare pet stays away");
        assert!(!rare.shows());
    }

    /// An offered tuft invites an away pet back (`ui/pet.js:719`). The offer
    /// ends the absence the way the clock's own return does: the visible and
    /// away seconds keep their share, so the next absence is read from the
    /// budget the pet already built, not from a cycle that starts at zero.
    #[test]
    fn an_invited_pet_keeps_the_budget_of_its_stay() {
        let mut away = Presence::entering(45.0);
        for _ in 0..45 {
            away.advance("often", 1.0, true, true);
        }
        assert_eq!(away.phase, PresencePhase::Off);
        let spent = away.off;
        assert!(away.away > 0.0, "the absence is still running");
        let invited = away.resuming(45.0);
        assert!(invited.shows(), "the offer walks the pet back in");
        assert_eq!(invited.vis, away.vis, "the visible share stays");
        assert_eq!(invited.off, spent, "the absence keeps its charge");
        assert_eq!(invited.away, 0.0, "no absence is left to run");
        assert_eq!(invited.elapsed, 0.0, "the resumed stay starts over");
        // The stay runs again and its exit is read from the kept budget: a
        // fresh cycle would take a longer absence for the same visible time.
        let mut resumed = invited;
        for _ in 0..44 {
            assert!(!resumed.advance("often", 1.0, true, true));
        }
        assert!(resumed.advance("often", 1.0, true, true), "the stay ends");
        assert_eq!(resumed.phase, PresencePhase::Off);
        let kept = off_duration("often", 45.0, resumed.vis, 0.0, invited.off);
        assert_eq!(resumed.away, kept, "the budget decides the absence");
        assert_ne!(
            resumed.away,
            off_duration("often", 45.0, 45.0, 0.0, 0.0),
            "a restarted cycle would have spent no absence yet"
        );
    }

    /// A hidden document is no presence and no absence: the clock pauses
    /// instead of spending the stay behind the user's back.
    #[test]
    fn a_hidden_document_spends_no_presence() {
        let mut paused = Presence::entering(45.0);
        for _ in 0..120 {
            assert!(!paused.advance("often", 1.0, false, true));
        }
        assert_eq!(paused.elapsed, 0.0);
        assert_eq!(paused.vis, 0.0);
        assert!(paused.shows());
        paused.advance("often", 1.0, true, true);
        paused.advance("often", 45.0, true, true);
        assert_eq!(paused.phase, PresencePhase::Off);
        let away = paused.away;
        assert!(
            !paused.advance("often", away, false, true),
            "hidden is no absence"
        );
        assert_eq!(paused.away, away);
    }

    /// An open input or a running action spends no stay, like the
    /// `!R.input && !R.action` guard on `s.inElapsed` in `ui/pet.js:703`. The
    /// visible second still lands in the budget the absence is read from.
    #[test]
    fn an_open_input_spends_no_stay() {
        let mut presence = Presence::entering(2.0);
        for _ in 0..30 {
            assert!(
                !presence.advance("often", 1.0, true, false),
                "a held input keeps the stay"
            );
        }
        assert_eq!(presence.elapsed, 0.0);
        assert_eq!(presence.vis, 30.0, "the visible seconds still count");
        assert!(presence.shows(), "a busy pet is still on the page");
        assert!(!presence.advance("often", 1.0, true, true));
        assert!(presence.advance("often", 1.0, true, true), "the stay ends");
        assert_eq!(presence.phase, PresencePhase::Off);
    }

    /// `?pet=off` is its own parameter, like `?pethour` next to it.
    #[test]
    fn the_url_opt_out_is_its_own_parameter() {
        assert!(pet_off("?preview=dashboard&pet=off"));
        assert!(pet_off("pet=off"));
        assert!(!pet_off("?preview=dashboard&pethour=12"));
        assert!(!pet_off("?preview=dashboard&pet=debug"));
        assert!(!pet_off("?preview=dashboard&nopet=off"));
        assert!(!pet_off("?preview=dashboard"));
    }
}
