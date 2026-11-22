//! Occupancy grid and eight-neighbour A* from `ui/pet.js`.

const CELL: f64 = 4.0;
const HARD_M: f64 = 2.0;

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
        let cost = vec![1u8; gw * gh];
        for cy in 0..gh {
            for cx in 0..gw {
                let ax = cx as f64 * CELL + 2.0;
                let ay = (cy as f64 * CELL + CELL).min(height);
                if ax - 12.0 < 0.0 || ax + 12.0 > width || ay - 14.0 < 0.0 {
                    continue;
                }
                if hits(
                    &blocked,
                    gw,
                    gh,
                    ax - 12.0 - HARD_M,
                    ay - 14.0 - HARD_M,
                    24.0 + 2.0 * HARD_M,
                    14.0 + HARD_M + 1.0,
                ) {
                    continue;
                }
                walk[cy * gw + cx] = 1;
            }
        }
        Self { gw, gh, walk, cost }
    }
}

fn hits(blocked: &[u8], gw: usize, gh: usize, x: f64, y: f64, w: f64, h: f64) -> bool {
    let x0 = (x / CELL).floor().max(0.0) as usize;
    let y0 = (y / CELL).floor().max(0.0) as usize;
    let x1 = ((x + w) / CELL).ceil().min(gw as f64) as usize;
    let y1 = ((y + h) / CELL).ceil().min(gh as f64) as usize;
    for row in y0..y1 {
        for col in x0..x1 {
            if blocked[row * gw + col] == 1 {
                return true;
            }
        }
    }
    false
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
                // pet.js uses 1.4142, not the longer SQRT_2.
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

/// `petBond_v1`. An unknown or broken record stays as stored and is not writable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bond {
    pub meals: u32,
    pub first_touch: bool,
    pub writable: bool,
}

impl Bond {
    pub fn fresh() -> Self {
        Self { meals: 0, first_touch: false, writable: true }
    }

    /// Schema 1, a safe meal count, a boolean touch, and an object of booleans.
    pub fn read(raw: Option<&str>) -> Self {
        let Some(raw) = raw else {
            return Self::fresh();
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
            return Self { writable: false, ..Self::fresh() };
        };
        let meals = value.get("mealsAccepted").and_then(serde_json::Value::as_u64);
        let touch = value.get("firstTouch").and_then(serde_json::Value::as_bool);
        let milestones = value.get("milestones").and_then(serde_json::Value::as_object);
        let schema = value.get("schemaVersion").and_then(serde_json::Value::as_u64);
        let milestones_ok = milestones.is_some_and(|map| map.values().all(serde_json::Value::is_boolean));
        match (schema, meals, touch, milestones_ok) {
            (Some(1), Some(meals), Some(first_touch), true) if meals <= u32::MAX as u64 => Self {
                meals: meals as u32,
                first_touch,
                writable: true,
            },
            _ => Self { writable: false, ..Self::fresh() },
        }
    }

    /// A meal counts only after the store keeps it. A failed write returns the food.
    pub fn accept_meal(self, stored: bool) -> Self {
        if !self.writable || !stored {
            return self;
        }
        Self { meals: self.meals.saturating_add(1), ..self }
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

    fn meals_and_the_first_touch_decide_the_stage() {
        assert_eq!(bond_stage(0, false), "stranger");
        assert_eq!(bond_stage(1, false), "skeptical");
        assert_eq!(bond_stage(3, false), "familiar");
        assert_eq!(bond_stage(6, false), "tame");
        assert_eq!(bond_stage(12, false), "tame");
        assert_eq!(bond_stage(12, true), "connected");
    }
}
