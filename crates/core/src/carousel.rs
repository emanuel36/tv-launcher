//! Where each cover of the Showcase goes.
//!
//! Lengths are in % of the screen width. The formulas are those of the design and the prototype.

/// Size of the selected cover.
pub const COVER_WIDTH: f32 = 23.0;
pub const COVER_HEIGHT: f32 = 34.5;

/// Covers on each side of the selected one.
const NEIGHBORS: f32 = 4.0;
/// With fewer games than this, the row has two ends instead of a loop.
pub const LOOP_FROM: usize = 3;
const ABOVE_CENTER: f32 = -3.0;
const TURN: f32 = 48.0;

/// Place and look of one cover.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Index in the list of games.
    pub game: usize,
    /// Center of the cover, from the center of the screen. `y` grows downwards.
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    /// Turn around the vertical axis, in degrees, with the sign that CSS uses.
    pub rotation: f32,
    pub brightness: f32,
    /// Below 1 only while a cover enters or leaves at the ends of the row.
    pub alpha: f32,
    /// 1 for the selected cover, down to 0 for its neighbors.
    pub selected: f32,
}

/// Places the covers around `position`, the index of the selected game. It has a fraction while
/// the row moves. The result goes from back to front.
pub fn layout(count: usize, position: f32) -> Vec<Placement> {
    let mut placements: Vec<(f32, Placement)> = (0..count)
        .filter_map(|game| {
            let (offset, edge) = offset(count, game as f32 - position);
            let distance = offset.abs();
            let alpha = edge.min(NEIGHBORS + 1.0 - distance).min(1.0);
            (alpha > 0.0).then(|| (distance, place(game, offset, alpha)))
        })
        .collect();
    placements.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    placements
        .into_iter()
        .map(|(_, placement)| placement)
        .collect()
}

/// Distance from the selected game after looping, and the opacity left by the place where the
/// row is cut.
fn offset(count: usize, offset: f32) -> (f32, f32) {
    if count < LOOP_FROM {
        return (offset, 1.0);
    }
    let count_f = count as f32;
    let start = -(((count - 1) / 2) as f32) - 0.5;
    let from_start = (offset - start).rem_euclid(count_f);
    (
        from_start + start,
        2.0 * from_start.min(count_f - from_start),
    )
}

fn place(game: usize, offset: f32, alpha: f32) -> Placement {
    let distance = offset.abs();
    // Up to the first neighbor, everything changes in a straight line from the selected cover.
    let step = distance.min(1.0);
    let far = distance.max(1.0);
    let mix = |selected: f32, neighbor: f32| selected + (neighbor - selected) * step;
    let side = offset.signum();
    Placement {
        game,
        x: side * mix(0.0, 13.0 + 9.5 * far),
        y: ABOVE_CENTER,
        scale: mix(1.0, 0.86 - 0.05 * far),
        rotation: -side * mix(0.0, TURN),
        brightness: mix(1.0, 0.62 - 0.08 * far),
        alpha,
        selected: 1.0 - step,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(placements: &[Placement], game: usize) -> Placement {
        *placements
            .iter()
            .find(|p| p.game == game)
            .expect("the game has a place")
    }

    #[track_caller]
    fn near(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.001,
            "{actual} is not {expected}"
        );
    }

    #[test]
    fn selected_is_centered() {
        let p = at(&layout(5, 0.0), 0);
        near(p.x, 0.0);
        near(p.y, -3.0);
        near(p.scale, 1.0);
        near(p.rotation, 0.0);
        near(p.brightness, 1.0);
        near(p.selected, 1.0);
    }

    #[test]
    fn first_neighbor() {
        let p = at(&layout(5, 0.0), 1);
        near(p.x, 22.5);
        near(p.scale, 0.81);
        near(p.rotation, -48.0);
        near(p.brightness, 0.54);
    }

    #[test]
    fn second_neighbor() {
        let p = at(&layout(5, 0.0), 2);
        near(p.x, 32.0);
        near(p.scale, 0.76);
        near(p.rotation, -48.0);
        near(p.brightness, 0.46);
    }

    #[test]
    fn left_side_mirrors() {
        let p = at(&layout(5, 0.0), 4);
        near(p.x, -22.5);
        near(p.rotation, 48.0);
    }

    #[test]
    fn halfway_is_between() {
        let p = at(&layout(5, 0.5), 0);
        near(p.x, -11.25);
        near(p.scale, 0.905);
        near(p.selected, 0.5);
        near(p.rotation, 24.0);
    }

    #[test]
    fn two_games_do_not_loop() {
        let placements = layout(2, 1.0);
        assert_eq!(placements.len(), 2);
        near(at(&placements, 0).x, -22.5);
    }

    #[test]
    fn four_games_put_the_extra_on_the_right() {
        let placements = layout(4, 0.0);
        for (game, x) in [(3, -22.5), (0, 0.0), (1, 22.5), (2, 32.0)] {
            near(at(&placements, game).x, x);
        }
    }

    #[test]
    fn at_most_four_on_each_side() {
        let placements = layout(30, 0.0);
        assert_eq!(placements.len(), 9);
        placements.iter().for_each(|p| near(p.alpha, 1.0));
    }

    #[test]
    fn selected_is_drawn_last() {
        assert_eq!(layout(5, 0.0).last().unwrap().game, 0);
    }

    #[test]
    fn empty_and_single() {
        assert_eq!(layout(0, 0.0).len(), 0);
        assert_eq!(layout(1, 0.0).len(), 1);
    }
}
