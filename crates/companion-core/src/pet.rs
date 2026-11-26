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

/// The match flag and a pointer that was already down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PetMode {
    pub mode: &'static str,
    pub matched: bool,
    pub pointer_dropped: bool,
}

impl PetMode {
    pub fn shown() -> Self {
        Self {
            mode: "normal",
            matched: false,
            pointer_dropped: false,
        }
    }

    pub fn set_match_active(mut self, active: bool) -> Self {
        self.matched = active;
        if active {
            self.mode = "off";
            self.pointer_dropped = true;
        }
        self
    }

    /// Applies the stored mode without lifting a match. The measure reads the
    /// flag at call time, not the value captured when the task was spawned.
    pub fn apply(mut self) -> Self {
        if self.matched {
            self.mode = "off";
        } else if self.mode == "off" {
            self.mode = "normal";
        }
        self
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

    /// A meal counts only after the store keeps it. A failed write returns the food.
    pub fn accept_meal(self, stored: bool) -> Self {
        if !self.writable || !stored {
            return self;
        }
        Self {
            meals: self.meals.saturating_add(1),
            ..self
        }
    }

    /// The first touch waits for six meals and for its own write.
    pub fn accept_touch(self, stored: bool) -> Self {
        if !self.writable || !stored || self.meals < 6 || self.first_touch {
            return self;
        }
        Self {
            first_touch: true,
            ..self
        }
    }

    /// `petBond_v1` as `pet.js` stores it.
    pub fn store(&self) -> String {
        format!(
            r#"{{"schemaVersion":1,"mealsAccepted":{},"firstTouch":{},"milestones":{{}}}}"#,
            self.meals, self.first_touch
        )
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

/// The bite lands sooner once the pet knows the hand.
pub fn bite_delay(meals: u32) -> f64 {
    if meals >= 6 {
        0.45
    } else if meals >= 3 {
        0.65
    } else if meals >= 1 {
        0.8
    } else {
        0.95
    }
}

const FEED_COOLDOWN: f64 = 30.0;
const TOUCH_COOLDOWN: f64 = 2.0;

/// What the hand is doing. A match drops an open offer and keeps the bond.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hand {
    Empty,
    Holding,
    Feeding { elapsed: f64, committed: bool },
}

/// One step of the feed and touch machine. `stored` says whether the previous
/// write stayed; this function never reads a clock or a store itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub hand: Hand,
    pub meals: u32,
    pub first_touch: bool,
    pub activity: &'static str,
    pub wrote: bool,
    pub notice: Option<&'static str>,
}

/// A meal counts only after `stored`. The first touch waits for six meals and
/// for its own write. A match cancels an open feeding without touching the bond.
pub fn relate(
    bond: &Bond,
    hand: Hand,
    now: f64,
    last_meal: f64,
    last_touch: f64,
    stored: bool,
    action: &str,
) -> Step {
    let mut meals = bond.meals;
    let mut first_touch = bond.first_touch;
    let mut hand = hand;
    let mut wrote = false;
    let mut notice = None;
    let mut activity = "idle";
    if !stored {
        if let Hand::Feeding {
            committed: true, ..
        } = hand
        {
            meals = meals.saturating_sub(1);
            hand = Hand::Holding;
            notice = Some("pet.storageError");
        }
    }
    match action {
        "match" => hand = Hand::Empty,
        "select" => hand = Hand::Holding,
        "offer" if !bond.writable => {
            hand = Hand::Empty;
            notice = Some("pet.invalidBond");
        }
        "offer" if !matches!(hand, Hand::Holding) || now - last_meal < FEED_COOLDOWN => {
            if matches!(hand, Hand::Holding) {
                hand = Hand::Empty;
                notice = Some("pet.full");
            }
        }
        "offer" => {
            hand = Hand::Feeding {
                elapsed: 0.0,
                committed: false,
            };
            activity = "feeding";
        }
        "tick" => {
            if let Hand::Feeding {
                elapsed,
                committed: false,
            } = hand
            {
                let elapsed = elapsed + now;
                activity = "feeding";
                if elapsed >= bite_delay(meals) && bond.writable {
                    meals = meals.saturating_add(1);
                    wrote = true;
                    hand = Hand::Feeding {
                        elapsed,
                        committed: true,
                    };
                    notice = Some(if meals == 6 {
                        "pet.invite"
                    } else {
                        "pet.accepted"
                    });
                } else {
                    hand = Hand::Feeding {
                        elapsed,
                        committed: false,
                    };
                }
            }
        }
        "touch" if meals < 6 => {
            activity = "shy";
            notice = Some("pet.shy");
        }
        "touch" if !bond.writable => notice = Some("pet.invalidBond"),
        "touch" if now - last_touch < TOUCH_COOLDOWN => {}
        "touch" if !first_touch => {
            first_touch = true;
            wrote = true;
            activity = "petting";
            notice = Some("pet.petted");
        }
        "touch" => activity = "petting",
        _ => {}
    }
    Step {
        hand,
        meals,
        first_touch,
        activity,
        wrote,
        notice,
    }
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

    #[test]
    fn an_unknown_bond_is_not_writable() {
        for raw in [
            r#"{"schemaVersion":99,"mealsAccepted":77}"#,
            "{broken",
            r#"{"schemaVersion":1,"mealsAccepted":-1}"#,
        ] {
            let bond = Bond::read(Some(raw));
            assert!(!bond.writable, "{raw}");
            assert_eq!(bond.accept_meal(true).meals, 0);
        }
        assert!(Bond::read(None).writable);
    }

    #[test]
    fn a_failed_store_returns_the_food() {
        let bond = Bond::read(Some(
            r#"{"schemaVersion":1,"mealsAccepted":3,"firstTouch":false,"milestones":{}}"#,
        ));
        assert_eq!(bond.clone().accept_meal(false).meals, 3);
        assert_eq!(bond.accept_meal(true).meals, 4);
    }

    /// A record of a newer app is read-only: the offer refuses with the notice
    /// `pet.js` shows, a held feeding never lands a bite, and neither claims a
    /// write. The stored text is never rebuilt from this state.
    #[test]
    fn a_foreign_bond_refuses_the_offer() {
        let bond = Bond::read(Some(r#"{"schemaVersion":99,"mealsAccepted":77}"#));
        assert!(!bond.writable);
        let offered = relate(&bond, Hand::Holding, 100.0, -100.0, -100.0, true, "offer");
        assert_eq!(offered.hand, Hand::Empty);
        assert_eq!(offered.meals, 0);
        assert!(!offered.wrote);
        assert_eq!(offered.notice, Some("pet.invalidBond"));
        let fed = relate(
            &bond,
            Hand::Feeding {
                elapsed: 0.0,
                committed: false,
            },
            10.0,
            -100.0,
            -100.0,
            true,
            "tick",
        );
        assert_eq!(fed.meals, 0, "a foreign record never counts a meal");
        assert!(!fed.wrote);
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
