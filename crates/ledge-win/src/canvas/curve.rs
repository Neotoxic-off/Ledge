//! Lines that bend: the arc of a ring and the trace of a graph.

use windows::Win32::Graphics::Direct2D::{
    Common::{
        D2D_SIZE_F, D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW,
        D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN,
    },
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_ROUND, D2D1_ELLIPSE,
    D2D1_LINE_JOIN_ROUND, D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    ID2D1Factory, ID2D1GeometrySink, ID2D1PathGeometry, ID2D1StrokeStyle,
};
use windows_numerics::Vector2;

use super::{Canvas, Color, Rect};
use crate::Result;

/// From here a ring is drawn whole: an arc cannot end where it starts.
const WHOLE: f32 = 0.999;
/// How far a trace bends between two points: the sixth of a step makes it pass through both without a corner.
const BEND: f32 = 1.0 / 6.0;

impl Canvas<'_> {
    /// Draws a part, from 0 to 1, of the largest ring inside `area`, clockwise from its top.
    ///
    /// # Errors
    /// Fails when Direct2D cannot build the shape.
    pub fn arc(&self, area: Rect, part: f32, width: f32, color: Color) -> Result<()> {
        let radius = (area.width.min(area.height) - width) / 2.0;
        let centre = (area.x + area.width / 2.0, area.y + area.height / 2.0);
        let brush = self.ink(color);
        if part >= WHOLE {
            let ring = D2D1_ELLIPSE {
                point: Vector2::new(centre.0, centre.1),
                radiusX: radius,
                radiusY: radius,
            };
            // SAFETY: `ring` outlives the call and the context is drawing.
            unsafe {
                self.context
                    .DrawEllipse(&raw const ring, brush, width, None);
            };
            return Ok(());
        }
        let shape = self.shape(|sink| trace_arc(sink, (centre, radius), part))?;
        self.draw_line(&shape, width, color)
    }

    /// Draws a soft line through points that go from left to right.
    ///
    /// # Errors
    /// Fails when Direct2D cannot build the shape.
    pub fn trace(&self, points: &[(f32, f32)], width: f32, color: Color) -> Result<()> {
        let shape = self.shape(|sink| trace_points(sink, points, None))?;
        self.draw_line(&shape, width, color)
    }

    /// Fills what lies between a trace and `floor`, with a colour that fades towards the floor.
    ///
    /// # Errors
    /// Fails when Direct2D cannot build the shape.
    pub fn fill_under(&self, points: &[(f32, f32)], area: Rect, color: Color) -> Result<()> {
        let shape = self.shape(|sink| trace_points(sink, points, Some(area.bottom())))?;
        let fading = [(0.0, color), (1.0, color.with_alpha(0.0))];
        let brush = self.falling(area, &fading)?;
        // SAFETY: the shape and the brush are live and the context is drawing.
        unsafe { self.context.FillGeometry(&shape, &brush, None) };
        Ok(())
    }

    fn draw_line(&self, shape: &ID2D1PathGeometry, width: f32, color: Color) -> Result<()> {
        // SAFETY: the context is live.
        let factory = unsafe { self.context.GetFactory() }?;
        let round = round_style(&factory)?;
        let brush = self.ink(color);
        // SAFETY: the shape is closed and the context is drawing.
        unsafe { self.context.DrawGeometry(shape, brush, width, &round) };
        Ok(())
    }
}

fn round_style(factory: &ID2D1Factory) -> Result<ID2D1StrokeStyle> {
    let properties = D2D1_STROKE_STYLE_PROPERTIES {
        startCap: D2D1_CAP_STYLE_ROUND,
        endCap: D2D1_CAP_STYLE_ROUND,
        lineJoin: D2D1_LINE_JOIN_ROUND,
        ..Default::default()
    };
    // SAFETY: `properties` outlives the call, which copies it.
    Ok(unsafe { factory.CreateStrokeStyle(&raw const properties, None) }?)
}

fn trace_arc(sink: &ID2D1GeometrySink, ((x, y), radius): ((f32, f32), f32), part: f32) {
    let (across, along) = (part.max(0.0) * std::f32::consts::TAU).sin_cos();
    let bow = D2D1_ARC_SEGMENT {
        point: Vector2::new(radius.mul_add(across, x), radius.mul_add(-along, y)),
        size: D2D_SIZE_F {
            width: radius,
            height: radius,
        },
        rotationAngle: 0.0,
        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
        arcSize: if part > 0.5 {
            D2D1_ARC_SIZE_LARGE
        } else {
            D2D1_ARC_SIZE_SMALL
        },
    };
    // SAFETY: the sink is open and has no figure yet.
    unsafe { sink.BeginFigure(Vector2::new(x, y - radius), D2D1_FIGURE_BEGIN_HOLLOW) };
    // SAFETY: `bow` outlives the call and the figure is open.
    unsafe { sink.AddArc(&raw const bow) };
    // SAFETY: the figure is open.
    unsafe { sink.EndFigure(D2D1_FIGURE_END_OPEN) };
}

/// Goes through every point, and back along the floor when there is one.
fn trace_points(sink: &ID2D1GeometrySink, points: &[(f32, f32)], floor: Option<f32>) {
    let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
        return;
    };
    let (begin, end) = match floor {
        Some(_) => (D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED),
        None => (D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN),
    };
    // SAFETY: the sink is open and has no figure yet.
    unsafe { sink.BeginFigure(vector(first), begin) };
    for step in 1..points.len() {
        let bend = bend_to(points, step);
        // SAFETY: `bend` outlives the call and the figure is open.
        unsafe { sink.AddBezier(&raw const bend) };
    }
    for corner in floor
        .into_iter()
        .flat_map(|floor| [(last.0, floor), (first.0, floor)])
    {
        // SAFETY: the figure is open.
        unsafe { sink.AddLine(vector(corner)) };
    }
    // SAFETY: the figure is open.
    unsafe { sink.EndFigure(end) };
}

/// The curve that arrives at a point, in the direction that its neighbours give.
fn bend_to(points: &[(f32, f32)], step: usize) -> D2D1_BEZIER_SEGMENT {
    let at = |index: usize| points[index.min(points.len() - 1)];
    let (before, from, to, after) = (
        at(step.saturating_sub(2)),
        at(step - 1),
        at(step),
        at(step + 1),
    );
    let towards = |base: (f32, f32), one: (f32, f32), other: (f32, f32)| {
        (
            (other.0 - one.0).mul_add(BEND, base.0),
            (other.1 - one.1).mul_add(BEND, base.1),
        )
    };
    D2D1_BEZIER_SEGMENT {
        point1: vector(towards(from, before, to)),
        point2: vector(towards(to, after, from)),
        point3: vector(to),
    }
}

const fn vector((x, y): (f32, f32)) -> Vector2 {
    Vector2 { x, y }
}

#[cfg(test)]
mod tests {
    use super::{super::Painter, *};

    /// How opaque each pixel of a square of 40 pixels is.
    fn drawn(draw: impl FnOnce(&Canvas<'_>) -> Result<()>) -> Result<Vec<u8>> {
        let pixels = Painter::new()?.render(40, 40, 1.0, |canvas| draw(canvas))?;
        let (pixels, _) = pixels.as_chunks::<4>();
        Ok(pixels.iter().map(|pixel| pixel[3]).collect())
    }

    const ALL: Rect = Rect::new(0.0, 0.0, 40.0, 40.0);

    #[test]
    fn an_arc_starts_at_the_top_and_turns_clockwise() -> Result<()> {
        let quarter = drawn(|canvas| canvas.arc(ALL, 0.25, 4.0, Color::WHITE))?;
        let (right, left) = (quarter[8 * 40 + 32], quarter[8 * 40 + 7]);
        assert!(right > 200 && left == 0, "{right} {left}");
        let whole = drawn(|canvas| canvas.arc(ALL, 1.0, 4.0, Color::WHITE))?;
        assert!(whole[8 * 40 + 7] > 200);
        assert_eq!(whole[20 * 40 + 20], 0);
        Ok(())
    }

    #[test]
    fn a_trace_goes_through_its_points() -> Result<()> {
        let points = [(5.0, 30.0), (20.0, 10.0), (35.0, 30.0)];
        let line = drawn(|canvas| canvas.trace(&points, 3.0, Color::WHITE))?;
        assert!(line[10 * 40 + 20] > 200);
        assert_eq!(line[35 * 40 + 20], 0);
        let ground = drawn(|canvas| canvas.fill_under(&points, ALL, Color::WHITE))?;
        assert!(ground[20 * 40 + 20] > 60);
        Ok(())
    }

    #[test]
    fn a_trace_without_points_draws_nothing() -> Result<()> {
        let empty = drawn(|canvas| canvas.trace(&[], 3.0, Color::WHITE))?;
        assert!(empty.iter().all(|&alpha| alpha == 0));
        Ok(())
    }
}
