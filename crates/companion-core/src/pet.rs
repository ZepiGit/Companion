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

/// The walkable cells. `walk[i] == 1` is free.
pub struct Grid {
    pub gw: usize,
    pub gh: usize,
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

/// The obstacles a measure pass hands to the grid. Empty while a match runs,
/// so the caller has nothing to read.
pub fn obstacles_from_measure(in_game: bool, rects: &[Rect]) -> Vec<Rect> {
    if !may_measure(in_game) {
        Vec::new()
    } else {
        rects.to_vec()
    }
}

/// Eight-neighbour A*. A diagonal step needs both orthogonal cells free.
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
    let mut score = vec![f64::INFINITY; n];
    let mut prev = vec![usize::MAX; n];
    let mut closed = vec![false; n];
    let tx = to % gw;
    let ty = to / gw;
    let heuristic = |cell: usize| {
        let dx = (cell % gw).abs_diff(tx) as f64;
        let dy = (cell / gw).abs_diff(ty) as f64;
        dx.max(dy) + 0.4142 * dx.min(dy)
    };
    let mut open = vec![from];
    score[from] = 0.0;
    let mut steps = 0;
    while let Some(cur) = open.pop() {
        steps += 1;
        if steps > 120_000 {
            return None;
        }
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
                let next_score = score[cur] + grid.cost[next] as f64 * step;
                if next_score < score[next] {
                    score[next] = next_score;
                    prev[next] = cur;
                    open.push(next);
                    open.sort_by(|a, b| {
                        (score[*b] + heuristic(*b)).total_cmp(&(score[*a] + heuristic(*a)))
                    });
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

/// One cell as page pixels, the anchor `pet.js` walks to.
pub fn anchor(grid: &Grid, cell: usize) -> (f64, f64) {
    let x = (cell % grid.gw) as f64 * CELL + 2.0;
    let y = ((cell / grid.gw) as f64 * CELL + CELL).min(grid.gh as f64 * CELL);
    (x, y)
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

/// A bond write the queue has not answered. An eager flush is not a kept write.
#[derive(Clone, Debug)]
pub struct BondWrite {
    pub bond: Bond,
    pub pending: bool,
}

impl BondWrite {
    pub fn pending(bond: Bond) -> Self {
        Self {
            bond,
            pending: true,
        }
    }

    pub fn after_flush_returned(&self) -> Bond {
        self.bond.clone()
    }

    pub fn after_queue_kept(self) -> Bond {
        if self.bond.meals >= 6 && !self.bond.first_touch {
            self.bond.accept_touch(true)
        } else {
            self.bond.accept_meal(true)
        }
    }

    pub fn after_queue_refused(self) -> Bond {
        self.bond
    }
}

/// The match flag and a pointer that was already down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PetMode {
    pub mode: &'static str,
    pub matched: bool,
    pub pointer_dropped: bool,
    pub measure_reads: u32,
}

impl PetMode {
    pub fn shown() -> Self {
        Self {
            mode: "normal",
            matched: false,
            pointer_dropped: false,
            measure_reads: 0,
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
            self.measure_reads = 0;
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

    #[test]
    fn meals_and_the_first_touch_decide_the_stage() {
        assert_eq!(bond_stage(0, false), "stranger");
        assert_eq!(bond_stage(1, false), "skeptical");
        assert_eq!(bond_stage(3, false), "familiar");
        assert_eq!(bond_stage(6, false), "tame");
        assert_eq!(bond_stage(12, false), "tame");
        assert_eq!(bond_stage(12, true), "connected");
    }
}
