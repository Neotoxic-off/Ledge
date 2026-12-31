//! Where a dragged pill goes among the others. It knows no window.

use ledge_core::settings::Module;
use ledge_win::surface::Bounds;

/// The new position of a dragged pill, whose centre is held at `centre`. `lay_out` gives the places
/// of pills of these widths. A neighbour gives way once the centre is `slack` beyond its own.
pub fn settle(
    widths: &[f32],
    from: usize,
    (centre, slack): (i32, i32),
    lay_out: impl Fn(&[f32]) -> Vec<Bounds>,
) -> usize {
    let mut widths = widths.to_vec();
    let mut index = from;
    for _ in 0..widths.len() {
        let next = step(&lay_out(&widths), index, centre, slack);
        if next == index {
            break;
        }
        widths.swap(index, next);
        index = next;
    }
    index
}

fn step(places: &[Bounds], index: usize, centre: i32, slack: i32) -> usize {
    let centre_of = |place: &Bounds| place.x.saturating_add_unsigned(place.width / 2);
    let is_past = |next: &Bounds| centre > centre_of(next) + slack;
    let is_before = |previous: &Bounds| centre < centre_of(previous) - slack;
    if places.get(index + 1).is_some_and(is_past) {
        return index + 1;
    }
    match index.checked_sub(1) {
        Some(previous) if places.get(previous).is_some_and(is_before) => previous,
        _ => index,
    }
}

/// The position of a moved module among all those that are on, counted without it. `shown` is the
/// new order of those that are visible now; the others stay next to the same neighbours.
pub fn position_of(moved: Module, shown: &[Module], all: &[Module]) -> Option<usize> {
    let index = shown.iter().position(|module| *module == moved)?;
    let position = |wanted: &Module| {
        all.iter()
            .filter(|module| **module != moved)
            .position(|module| module == wanted)
    };
    match index.checked_sub(1).and_then(|before| shown.get(before)) {
        Some(before) => position(before).map(|before| before + 1),
        None => shown.get(index + 1).map_or(Some(0), position),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pills of 100, next to each other from 0.
    fn lay_out(widths: &[f32]) -> Vec<Bounds> {
        let lefts = std::iter::successors(Some(0), |left| Some(left + 100));
        widths
            .iter()
            .zip(lefts)
            .map(|(_, x)| Bounds {
                x,
                y: 0,
                width: 100,
                height: 40,
            })
            .collect()
    }

    #[test]
    fn a_neighbour_gives_way_once_the_centre_is_past_its_own() {
        let settled = |from, centre| settle(&[100.0; 3], from, (centre, 8), lay_out);
        assert_eq!(settled(0, 158), 0);
        assert_eq!(settled(0, 159), 1);
        assert_eq!(settled(0, 900), 2);
        assert_eq!(settled(2, 142), 2);
        assert_eq!(settled(2, 141), 1);
        assert_eq!(settled(2, -50), 0);
    }

    #[test]
    fn hidden_modules_keep_their_neighbours() {
        let all = [Module::Music, Module::Apps, Module::Call, Module::Clock];
        let position = |shown: &[Module]| position_of(Module::Clock, shown, &all);
        assert_eq!(position(&[Module::Clock, Module::Apps]), Some(1));
        assert_eq!(position(&[Module::Apps, Module::Clock]), Some(2));
        assert_eq!(position(&[Module::Clock]), Some(0));
        assert_eq!(position(&[Module::Apps]), None);
    }
}
