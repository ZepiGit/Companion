//! Occupancy grid and eight-neighbour A* from `ui/pet.js`.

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
            let x0 = (rect.x / CELL).floor().max(0.0) as usize;
            let x1 = ((rect.x + rect.w) / CELL).ceil().min(gw as f64) as usize;
            let y0 = (rect.y / CELL).floor().max(0.0) as usize;
            let y1 = ((rect.y + rect.h) / CELL).ceil().min(gh as f64) as usize;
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
                if area(
                    &sat,
                    gw,
                    gh,
                    ax - 12.0 - HARD_M,
                    ay - 14.0 - HARD_M,
                    24.0 + 2.0 * HARD_M,
                    14.0 + HARD_M + 1.0,
                ) > 0
                {
                    continue;
                }
                let i = cy * gw + cx;
                walk[i] = 1;
                let soft = area(
                    &sat,
                    gw,
                    gh,
                    ax - 12.0 - SOFT_M,
                    ay - 14.0 - SOFT_M,
                    24.0 + 2.0 * SOFT_M,
                    14.0 + 2.0 * SOFT_M,
                ) > 0;
                cost[i] = if soft { 3 } else { 1 };
                if !soft
                    && area(
                        &sat,
                        gw,
                        gh,
                        ax - 12.0 - QUIET_M,
                        ay - 14.0 - QUIET_M,
                        24.0 + 2.0 * QUIET_M,
                        14.0 + 2.0 * QUIET_M,
                    ) == 0
                {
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

fn area(sat: &[i32], gw: usize, gh: usize, x: f64, y: f64, w: f64, h: f64) -> i32 {
    let sw = gw + 1;
    let x0 = (x / CELL).floor().max(0.0) as usize;
    let y0 = (y / CELL).floor().max(0.0) as usize;
    let x1 = ((x + w) / CELL).ceil().min(gw as f64) as usize;
    let y1 = ((y + h) / CELL).ceil().min(gh as f64) as usize;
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
        let cx = cur % gw;
        let cy = cur / gw;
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
                if grid.walk[next] != 1 || closed[next] {
                    continue;
                }
                if dx != 0 && dy != 0 {
                    let side = cy * gw + nx as usize;
                    let other = ny as usize * gw + cx;
                    if grid.walk[side] != 1 || grid.walk[other] != 1 {
                        continue;
                    }
                }
                // pet.js uses 1.4142, not the longer SQRT_2. The golden path
                // is recorded with that shorter step, so the lint stays off.
                #[allow(clippy::approx_constant)]
                let step = if dx != 0 && dy != 0 { 1.4142 } else { 1.0 };
                let next_score = score[cur] as f64 + grid.cost[next] as f64 * step;
                if next_score < score[next] as f64 {
                    score[next] = next_score as f32;
                    prev[next] = cur;
                    estimate[next] = (next_score + heuristic(next)) as f32;
                    push_open(&mut open, &estimate, next);
                }
            }
        }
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
            let cx = cell % grid.gw;
            let cy = cell / grid.gw;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = cx as isize + dx;
                    let ny = cy as isize + dy;
                    if nx < 0 || ny < 0 || nx >= grid.gw as isize || ny >= grid.gh as isize {
                        continue;
                    }
                    let next = ny as usize * grid.gw + nx as usize;
                    if grid.walk[next] != 1 || seen[next] {
                        continue;
                    }
                    if dx != 0 && dy != 0 {
                        let side = cy * grid.gw + nx as usize;
                        let other = ny as usize * grid.gw + cx;
                        if grid.walk[side] != 1 || grid.walk[other] != 1 {
                            continue;
                        }
                    }
                    seen[next] = true;
                    stack.push(next);
                }
            }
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
pub fn stands(grid: &Grid, pose: &Pose) -> bool {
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

/// The sprite and the two targets, as `translate` values. Unchanged numbers
/// stay the previous strings, so a quiet frame writes nothing.
pub fn transforms(
    pose: Pose,
    previous: Option<&(String, String, String)>,
) -> (String, String, String) {
    let sprite = format!("translate({:.1}px, {:.1}px)", pose.x - 12.0, pose.y - 14.0);
    let touch = format!("translate({:.1}px, {:.1}px)", pose.x - 16.0, pose.y - 23.0);
    let grass = format!("translate({:.1}px, {:.1}px)", pose.x + 20.0, pose.y - 8.0);
    match previous {
        Some((old_sprite, old_touch, old_grass)) => (
            keep(&sprite, old_sprite),
            keep(&touch, old_touch),
            keep(&grass, old_grass),
        ),
        None => (sprite, touch, grass),
    }
}

fn keep(next: &str, previous: &str) -> String {
    if next == previous {
        previous.to_owned()
    } else {
        next.to_owned()
    }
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
        pixels.push((*x + (near[i] as f64 / 2.0 + 0.5).floor() as i32, 12, ':'));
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
    pub fn name(self) -> &'static str {
        match self {
            Gesture::Greet => "greet",
            Gesture::InspectSpot => "inspectSpot",
            Gesture::Groom => "groom",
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
            ..self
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

/// Grass tufts. Hidden time grows nothing; visible time grows the second tuft
/// after 45 s. A second offer inside 30 s does not eat the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tufts {
    pub count: u32,
    pub meals: u32,
}

pub fn grass_after(hidden: bool, seconds: f64, start: u32) -> u32 {
    if hidden || seconds < 45.0 {
        start
    } else {
        start.saturating_add(1).min(2)
    }
}

pub fn second_offer(now: f64, last_meal: f64, meals: u32, food: u32) -> Tufts {
    if now - last_meal < 30.0 {
        Tufts { count: food, meals }
    } else {
        Tufts {
            count: food.saturating_sub(1),
            meals: meals.saturating_add(1),
        }
    }
}

/// `?pethour` is its own parameter. A longer name that merely contains the
/// letters does not count, matching `URLSearchParams.has`.
pub fn hour_override(search: &str) -> bool {
    search
        .trim_start_matches('?')
        .split('&')
        .any(|pair| pair.split('=').next() == Some("pethour"))
}

/// What the settings draw. `reduce: "on"` and a reduced-motion query are
/// static; animations off is quiet. The five switches only change the drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawing {
    pub mode: &'static str,
    pub bubbles: bool,
    pub e1: bool,
    pub e4: bool,
    pub e6: bool,
    pub horizon: bool,
}

pub fn drawing(settings: &Settings, anim_on: bool, reduced_motion: bool) -> Drawing {
    let mode = if !settings.on {
        "off"
    } else if !anim_on {
        "static-quiet"
    } else if settings.reduce == "on" || (settings.reduce == "auto" && reduced_motion) {
        "static"
    } else {
        "normal"
    };
    Drawing {
        mode,
        bubbles: settings.bubbles,
        e1: settings.e1,
        e4: settings.e4,
        e6: settings.e6,
        horizon: settings.horizon,
    }
}

/// Turning animations back on writes `uiAnim_v1` only. An explicit `reduce`
/// stays in `petSettings_v1`.
pub fn anim_restored_keeps_reduce(stored: &str) -> bool {
    stored.contains("\"reduce\":\"on\"") || !stored.contains("\"reduce\":\"off\"")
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bond {
    pub meals: u32,
    pub first_touch: bool,
    pub writable: bool,
}

impl Bond {
    pub fn fresh() -> Self {
        Self {
            meals: 0,
            first_touch: false,
            writable: true,
        }
    }

    /// Schema 1, a safe meal count, a boolean touch, and an object of booleans.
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
        match (schema, meals, touch, milestones_ok) {
            (Some(1), Some(meals), Some(first_touch), true) if meals <= u32::MAX as u64 => Self {
                meals: meals as u32,
                first_touch,
                writable: true,
            },
            _ => Self {
                writable: false,
                ..Self::fresh()
            },
        }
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
    search.trim_start_matches('?').split('&').any(|pair| {
        let mut parts = pair.splitn(2, '=');
        parts.next() == Some("pet") && parts.next() == Some("off")
    })
}

/// `bondStage`: meals and the first touch decide the stage.
pub fn bond_stage(meals: u32, first_touch: bool) -> &'static str {
    if meals >= 12 && first_touch {
        "connected"
    } else if meals >= 6 {
        "tame"
    } else if meals >= 3 {
        "familiar"
    } else if meals >= 1 {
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
