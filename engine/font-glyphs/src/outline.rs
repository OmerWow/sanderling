//! The outline of a glyph.

use skrifa::PathSink;

use crate::fixed::{mul, mul_div, normalize};

/// 64 for each pixel, going up.
pub type Point = (i32, i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    On,
    /// Between two of these is a point that is on the outline.
    Quadratic,
    /// These come in pairs.
    Cubic,
}

/// A box around an outline, with its curves' control points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounds {
    pub x_min: i32,
    pub y_min: i32,
    pub x_max: i32,
    pub y_max: i32,
}

/// Turns, stretches and moves an outline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transform {
    /// Factors with 16 bits after the point.
    pub xx: i32,
    pub xy: i32,
    pub yx: i32,
    pub yy: i32,
    /// 64 for each pixel.
    pub dx: i32,
    pub dy: i32,
}

impl Transform {
    pub const IDENTITY: Self = Self {
        xx: 0x10000,
        xy: 0,
        yx: 0,
        yy: 0x10000,
        dx: 0,
        dy: 0,
    };
}

#[derive(Clone, Debug, Default)]
pub struct Outline {
    pub(crate) points: Vec<Point>,
    pub(crate) kinds: Vec<Kind>,
    /// Where the points of each contour end.
    pub(crate) ends: Vec<usize>,
    /// Whether contours may lie on each other. The edges between them would be seen if such an
    /// outline were drawn like others.
    pub(crate) has_overlaps: bool,
}

impl Outline {
    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    pub fn bounds(&self) -> Bounds {
        let Some(first) = self.points.first() else {
            return Bounds::default();
        };
        let mut bounds = Bounds {
            x_min: first.0,
            y_min: first.1,
            x_max: first.0,
            y_max: first.1,
        };
        for (x, y) in &self.points {
            bounds.x_min = bounds.x_min.min(*x);
            bounds.y_min = bounds.y_min.min(*y);
            bounds.x_max = bounds.x_max.max(*x);
            bounds.y_max = bounds.y_max.max(*y);
        }
        bounds
    }

    pub fn translate(&mut self, dx: i32, dy: i32) {
        for (x, y) in &mut self.points {
            *x += dx;
            *y += dy;
        }
    }

    pub fn transform(&mut self, transform: &Transform) {
        let Transform {
            xx,
            xy,
            yx,
            yy,
            dx,
            dy,
        } = *transform;
        if (xx, xy, yx, yy) != (0x10000, 0, 0, 0x10000) {
            for point in &mut self.points {
                let (x, y) = *point;
                *point = (mul(x, xx) + mul(y, xy), mul(x, yx) + mul(y, yy));
            }
        }
        self.translate(dx, dy);
    }

    /// Makes only the width different.
    pub(crate) fn stretch(&mut self, factor: i32) {
        for (x, _) in &mut self.points {
            *x = mul(*x, factor);
        }
    }

    /// Whether what is inside is on the left when following the outline.
    fn is_counterclockwise(&self) -> Option<bool> {
        let mut area = 0;
        for contour in self.contours() {
            let mut previous = self.points[contour.end - 1];
            for point in &self.points[contour] {
                area += i64::from(point.1 - previous.1) * (i64::from(point.0) + i64::from(previous.0));
                previous = *point;
            }
        }
        (area != 0).then_some(area > 0)
    }

    pub(crate) fn contours(&self) -> impl Iterator<Item = std::ops::Range<usize>> {
        let mut start = 0;
        self.ends
            .iter()
            .map(move |end| std::mem::replace(&mut start, *end)..*end)
    }

    /// Makes the lines wider by `strength`, and the outline as much larger to the right and top.
    pub fn embolden(&mut self, strength: i32) {
        let strength = strength / 2;
        let Some(is_counterclockwise) = self.is_counterclockwise().filter(|_| strength != 0) else {
            return;
        };
        let contours: Vec<_> = self.contours().collect();
        for contour in contours {
            embolden_contour(&mut self.points[contour], strength, is_counterclockwise);
        }
    }
}

fn embolden_contour(points: &mut [Point], strength: i32, is_counterclockwise: bool) {
    let last = points.len() - 1;
    let next = |index: usize| if index < last { index + 1 } else { 0 };
    // Points that are at the same place move together, from `moved` up to `current`.
    let mut moved = last;
    let mut current = 0;
    let mut first_moved = None;
    let (mut incoming, mut incoming_length) = ((0, 0), 0);
    let (mut anchor, mut anchor_length) = ((0, 0), 0);
    while current != moved && Some(moved) != first_moved {
        let (outgoing, outgoing_length) = if Some(current) == first_moved {
            (anchor, anchor_length)
        } else {
            let (from, to) = (points[moved], points[current]);
            let (unit, length) = normalize((to.0 - from.0, to.1 - from.1));
            if length == 0 {
                current = next(current);
                continue;
            }
            (unit, length)
        };
        if incoming_length != 0 {
            if first_moved.is_none() {
                first_moved = Some(moved);
                (anchor, anchor_length) = (incoming, incoming_length);
            }
            let cosine = mul(incoming.0, outgoing.0) + mul(incoming.1, outgoing.1);
            // Spikes stay as they are.
            let shift = if cosine > -0xf000 {
                let turn = cosine + 0x10000;
                let mut shift = (incoming.1 + outgoing.1, incoming.0 + outgoing.0);
                let mut sine = mul(outgoing.0, incoming.1) - mul(outgoing.1, incoming.0);
                if is_counterclockwise {
                    shift.1 = -shift.1;
                } else {
                    shift.0 = -shift.0;
                    sine = -sine;
                }
                let shorter = incoming_length.min(outgoing_length);
                let (factor, divisor) = if mul(strength, sine) <= mul(shorter, turn) {
                    (strength, turn)
                } else {
                    (shorter, sine)
                };
                (
                    mul_div(shift.0, factor, divisor),
                    mul_div(shift.1, factor, divisor),
                )
            } else {
                (0, 0)
            };
            while moved != current {
                points[moved].0 += strength + shift.0;
                points[moved].1 += strength + shift.1;
                moved = next(moved);
            }
        } else {
            moved = current;
        }
        (incoming, incoming_length) = (outgoing, outgoing_length);
        current = next(current);
    }
}

/// Collects what skrifa draws. It draws curves with every point that lies on the outline, and here
/// those that follow from their neighbours are left out again.
#[derive(Default)]
pub(crate) struct Collector {
    pub(crate) outline: Outline,
}

impl Collector {
    fn start(&self) -> usize {
        self.outline.ends.last().copied().unwrap_or(0)
    }

    fn push(&mut self, x: f32, y: f32, kind: Kind) {
        let fixed = |value: f32| (value * 64.0).round() as i32;
        self.outline.points.push((fixed(x), fixed(y)));
        self.outline.kinds.push(kind);
    }

    fn pop(&mut self) {
        self.outline.points.pop();
        self.outline.kinds.pop();
    }

    fn finish(&mut self) {
        let start = self.start();
        let Outline {
            points,
            kinds,
            ends,
            ..
        } = &mut self.outline;
        if points.len() <= start {
            return;
        }
        let first = points[start];
        if points.len() > start + 1 && *kinds.last().unwrap() == Kind::On && points.last() == Some(&first)
        {
            points.pop();
            kinds.pop();
        }
        if points.len() > start + 2
            && *kinds.last().unwrap() == Kind::Quadratic
            && kinds[start + 1] == Kind::Quadratic
            && is_middle(first, points[points.len() - 1], points[start + 1])
        {
            points.remove(start);
            kinds.remove(start);
        }
        ends.push(points.len());
    }
}

/// Whether `point` is halfway between two others, however it was rounded.
fn is_middle(point: Point, a: Point, b: Point) -> bool {
    let is_middle = |point: i32, a: i32, b: i32| (2 * point - a - b).abs() <= 1;
    is_middle(point.0, a.0, b.0) && is_middle(point.1, a.1, b.1)
}

impl PathSink for Collector {
    fn move_to(&mut self, x: f32, y: f32) {
        self.finish();
        self.push(x, y, Kind::On);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.push(x, y, Kind::On);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.push(cx, cy, Kind::Quadratic);
        let (points, kinds) = (&self.outline.points, &self.outline.kinds);
        let count = points.len();
        if count >= self.start() + 4
            && kinds[count - 2] == Kind::On
            && kinds[count - 3] == Kind::Quadratic
            && is_middle(points[count - 2], points[count - 3], points[count - 1])
        {
            let control = points[count - 1];
            self.pop();
            *self.outline.points.last_mut().unwrap() = control;
            *self.outline.kinds.last_mut().unwrap() = Kind::Quadratic;
        }
        self.push(x, y, Kind::On);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.push(cx0, cy0, Kind::Cubic);
        self.push(cx1, cy1, Kind::Cubic);
        self.push(x, y, Kind::On);
    }

    fn close(&mut self) {
        self.finish();
    }
}
