//! The "Plumb" set: an upright arrow without a tail, and marks that stand on a flat line.

use std::f32::consts::{FRAC_PI_4, TAU};

use ledge_win::pointers::PointerShape;

/// The side of the square in which the shapes are drawn.
pub const SIDE: f32 = 32.0;

type Corner = (f32, f32);

const CENTRE: Corner = (SIDE / 2.0, SIDE / 2.0);
const ARROW_TIP: Corner = (4.0, 3.0);
/// Upright on the left, leaning on the right, cut flat below.
const ARROW: [Corner; 4] = [ARROW_TIP, (16.0, 17.3), (16.0, 22.0), (4.0, 22.0)];
/// Points left; the other heads are turned from it. Two opposite ones leave a gap of 3.
const LARGE_HEAD: [Corner; 3] = [(3.0, 16.0), (14.5, 8.5), (14.5, 23.5)];
const SMALL_HEAD: [Corner; 3] = [(2.0, 16.0), (9.0, 11.0), (9.0, 21.0)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paint {
    Ink,
    Accent,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub corners: Vec<Corner>,
    pub paint: Paint,
}

pub struct Drawing {
    pub pieces: Vec<Piece>,
    /// The point that clicks.
    pub tip: Corner,
}

/// How far an animated pointer is in its cycle, from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Phase(pub f32);

impl Phase {
    /// The drawing of a pointer that does not move.
    pub const STILL: Self = Self(0.0);
}

/// Only the pointers that ask to wait move: elsewhere it would draw the eye for nothing.
pub const fn is_animated(shape: PointerShape) -> bool {
    matches!(
        shape,
        PointerShape::Busy | PointerShape::WorkingInBackground
    )
}

pub fn drawing_of(shape: PointerShape, phase: Phase) -> Drawing {
    match shape {
        PointerShape::Arrow => arrow_with(Vec::new()),
        PointerShape::Link => arrow_with(vec![accent(bar(4.0, 25.0, 12.0, 3.0))]),
        PointerShape::Unavailable => arrow_with(vec![ink(bar(18.0, 19.0, 11.0, 3.0))]),
        PointerShape::Help => arrow_with(question_mark()),
        PointerShape::Location => arrow_with(diamond()),
        PointerShape::Person => arrow_with(head_and_shoulders()),
        PointerShape::WorkingInBackground => arrow_with(level((17.0, 24.0), 13.0, phase)),
        PointerShape::Busy => centred(level((7.0, 13.0), 18.0, phase)),
        PointerShape::Precision => centred(crosshair()),
        PointerShape::Text => centred(text_beam()),
        PointerShape::Handwriting => pen(),
        PointerShape::AlternateSelect => upward_arrow(),
        PointerShape::ResizeHorizontal => two_heads(0.0),
        PointerShape::ResizeFallingDiagonal => two_heads(FRAC_PI_4),
        PointerShape::ResizeVertical => two_heads(2.0 * FRAC_PI_4),
        PointerShape::ResizeRisingDiagonal => two_heads(3.0 * FRAC_PI_4),
        PointerShape::Move => centred(four_heads()),
    }
}

/// An upright arrow, with marks at its side.
fn arrow_with(marks: Vec<Piece>) -> Drawing {
    let mut pieces = vec![ink(ARROW.to_vec())];
    pieces.extend(marks);
    Drawing {
        pieces,
        tip: ARROW_TIP,
    }
}

const fn centred(pieces: Vec<Piece>) -> Drawing {
    Drawing {
        pieces,
        tip: CENTRE,
    }
}

fn diamond() -> Vec<Piece> {
    vec![accent(vec![
        (23.0, 10.0),
        (28.0, 15.0),
        (23.0, 22.0),
        (18.0, 15.0),
    ])]
}

fn head_and_shoulders() -> Vec<Piece> {
    vec![
        accent(bar(21.0, 9.0, 5.0, 5.0)),
        accent(bar(19.0, 16.0, 9.0, 6.0)),
    ]
}

fn crosshair() -> Vec<Piece> {
    vec![
        ink(bar(15.0, 4.0, 2.0, 10.0)),
        ink(bar(15.0, 18.0, 2.0, 10.0)),
        ink(bar(4.0, 15.0, 10.0, 2.0)),
        ink(bar(18.0, 15.0, 10.0, 2.0)),
    ]
}

fn text_beam() -> Vec<Piece> {
    vec![
        ink(bar(12.5, 5.0, 7.0, 2.0)),
        ink(bar(15.0, 7.0, 2.0, 18.0)),
        ink(bar(12.5, 25.0, 7.0, 2.0)),
    ]
}

fn pen() -> Drawing {
    Drawing {
        pieces: vec![
            ink(vec![
                (4.0, 28.0),
                (6.5, 20.5),
                (22.0, 5.0),
                (27.0, 10.0),
                (11.5, 25.5),
            ]),
            accent(vec![(4.0, 28.0), (6.5, 20.5), (11.5, 25.5)]),
        ],
        tip: (4.0, 28.0),
    }
}

fn upward_arrow() -> Drawing {
    Drawing {
        pieces: vec![ink(vec![
            (16.0, 3.0),
            (24.0, 13.0),
            (18.0, 13.0),
            (18.0, 27.0),
            (14.0, 27.0),
            (14.0, 13.0),
            (8.0, 13.0),
        ])],
        tip: (16.0, 3.0),
    }
}

fn four_heads() -> Vec<Piece> {
    [0.0, 2.0, 4.0, 6.0]
        .map(|eighths| ink(turned(&SMALL_HEAD, eighths * FRAC_PI_4)))
        .to_vec()
}

fn two_heads(angle: f32) -> Drawing {
    centred(vec![
        ink(turned(&LARGE_HEAD, angle)),
        ink(turned(&LARGE_HEAD, angle + 4.0 * FRAC_PI_4)),
    ])
}

/// A spirit level whose bubble slides from one end to the other, and rests in the middle.
fn level((left, top): Corner, width: f32, Phase(phase): Phase) -> Vec<Piece> {
    let bubble = width / 3.0;
    let furthest = bubble - 1.5;
    let slid = (phase * TAU).sin() * furthest;
    vec![
        ink(bar(left, top, width, 6.0)),
        accent(bar(left + bubble + slid, top + 1.5, bubble, 3.0)),
    ]
}

/// Built from straight strokes, like the rest of the set.
fn question_mark() -> Vec<Piece> {
    vec![
        accent(vec![
            (19.0, 6.0),
            (28.0, 6.0),
            (28.0, 14.0),
            (25.0, 14.0),
            (25.0, 17.0),
            (22.0, 17.0),
            (22.0, 11.0),
            (25.0, 11.0),
            (25.0, 9.0),
            (19.0, 9.0),
        ]),
        accent(bar(22.0, 19.0, 3.0, 3.0)),
    ]
}

fn bar(left: f32, top: f32, width: f32, height: f32) -> Vec<Corner> {
    let (right, bottom) = (left + width, top + height);
    vec![(left, top), (right, top), (right, bottom), (left, bottom)]
}

const fn ink(corners: Vec<Corner>) -> Piece {
    Piece {
        corners,
        paint: Paint::Ink,
    }
}

const fn accent(corners: Vec<Corner>) -> Piece {
    Piece {
        corners,
        paint: Paint::Accent,
    }
}

/// Turns a shape around the centre, clockwise on the screen.
fn turned(corners: &[Corner], angle: f32) -> Vec<Corner> {
    let (sin, cos) = angle.sin_cos();
    corners
        .iter()
        .map(|&(x, y)| {
            let (dx, dy) = (x - CENTRE.0, y - CENTRE.1);
            (
                CENTRE.0 + dx * cos - dy * sin,
                CENTRE.1 + dx * sin + dy * cos,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pointer_stays_inside_its_square_with_its_outline() {
        for shape in PointerShape::ALL {
            let corners = [0.0, 0.25, 0.75]
                .map(|phase| drawing_of(shape, Phase(phase)).pieces)
                .into_iter()
                .flatten()
                .flat_map(|piece| piece.corners);
            for (x, y) in corners {
                let is_inside = |value: f32| (1.5..=SIDE - 1.5).contains(&value);
                assert!(is_inside(x) && is_inside(y), "{shape:?}: {x}, {y}");
            }
        }
    }

    #[test]
    fn exactly_the_animated_pointers_change_with_the_phase() {
        for shape in PointerShape::ALL {
            let still = drawing_of(shape, Phase::STILL).pieces;
            let later = drawing_of(shape, Phase(0.25)).pieces;
            assert_eq!(still != later, is_animated(shape), "{shape:?}");
        }
    }

    #[test]
    fn the_resize_heads_face_each_other() {
        let head = turned(&LARGE_HEAD, 4.0 * FRAC_PI_4);
        assert!((head[0].0 - 29.0).abs() < 0.001);
        assert!((head[0].1 - 16.0).abs() < 0.001);
    }
}
