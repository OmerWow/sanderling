//! Turns outlines into pixels.
//!
//! A pixel is as dark as the part of it that is inside of the outline. Each line of the outline
//! adds to the pixels that it goes through, first how far up it went there (`cover`) and then the
//! part of the pixel on its left (`area`). The sum of `cover` from left to right says what is
//! inside.

use crate::outline::{Kind, Outline, Point};

/// Coordinates have 8 bits after the point here.
const ONE: i32 = 256;

#[derive(Clone, Copy, Default)]
struct Cell {
    cover: i32,
    area: i32,
}

struct Raster {
    /// Rows from the bottom up, each with one cell more than it has pixels. Lines along the right
    /// edge end up there.
    cells: Vec<Cell>,
    width: i32,
    height: i32,
    /// Where the cell of the current point is, if it is not outside.
    cell: usize,
    x: i32,
    y: i32,
}

/// How dark each pixel is, in rows from the top down. The outline must not start left of or below
/// the first pixel.
pub(crate) fn coverage(outline: &Outline, width: usize, height: usize) -> Vec<u8> {
    let mut pixels = vec![0; width * height];
    let mut raster = Raster {
        // The last one is for everything outside.
        cells: vec![Cell::default(); (width + 1) * height + 1],
        width: width as i32,
        height: height as i32,
        cell: 0,
        x: 0,
        y: 0,
    };
    raster.draw(outline);
    if width == 0 {
        return pixels;
    }
    let rows = pixels.chunks_exact_mut(width).rev();
    for (row, cells) in rows.zip(raster.cells.chunks_exact(width + 1)) {
        let mut cover = 0;
        for (pixel, cell) in row.iter_mut().zip(cells) {
            cover += cell.cover * (2 * ONE);
            let mut dark = (cover - cell.area) >> 9;
            if dark < 0 {
                dark = !dark;
            }
            *pixel = dark.min(255) as u8;
        }
    }
    pixels
}

/// The same with four times as many pixels in both directions, so that edges between shapes that
/// lie on each other are not seen.
pub(crate) fn coverage_with_overlaps(outline: &Outline, width: usize, height: usize) -> Vec<u8> {
    const SCALE: usize = 4;
    let mut large = outline.clone();
    for (x, y) in &mut large.points {
        *x *= SCALE as i32;
        *y *= SCALE as i32;
    }
    let large = coverage(&large, width * SCALE, height * SCALE);
    let mut pixels = vec![0_u8; width * height];
    if width == 0 {
        return pixels;
    }
    for (row, part) in large.chunks_exact(width * SCALE).enumerate() {
        let start = row / SCALE * width;
        let row = &mut pixels[start..start + width];
        for (pixel, parts) in row.iter_mut().zip(part.as_chunks::<SCALE>().0) {
            for part in parts {
                let sum = u32::from(*pixel) + (u32::from(*part) + 8) / 16;
                *pixel = (sum - (sum >> 8)) as u8;
            }
        }
    }
    pixels
}

/// Darkens the neighbours of each pixel in `line`, whose pixels are `step` apart. This is for
/// screens whose pixels are made of a red, a green and a blue one.
pub(crate) fn filter(line: &mut [u8], step: usize, weights: [u32; 5]) {
    let count = line.len().div_ceil(step);
    let mut window = [0_u32; 5];
    for index in 0..count + 2 {
        window.rotate_left(1);
        window[4] = if index < count {
            line[index * step].into()
        } else {
            0
        };
        if index >= 2 {
            let sum: u32 = window.iter().zip(weights).map(|(a, b)| a * b).sum();
            line[(index - 2) * step] = (sum >> 8).min(255) as u8;
        }
    }
}

impl Raster {
    fn draw(&mut self, outline: &Outline) {
        let scaled = |point: Point| (point.0 * (ONE / 64), point.1 * (ONE / 64));
        let middle = |a: Point, b: Point| ((a.0 + b.0) / 2, (a.1 + b.1) / 2);
        for contour in outline.contours() {
            let points = &outline.points[contour.clone()];
            let kinds = &outline.kinds[contour];
            let (mut index, mut count) = (0, points.len());
            let start = match (kinds[0], kinds[count - 1]) {
                (Kind::Quadratic, Kind::On) => {
                    count -= 1;
                    points[count]
                }
                (Kind::Quadratic, _) => middle(points[0], points[count - 1]),
                _ => {
                    index = 1;
                    points[0]
                }
            };
            self.move_to(scaled(start));
            while index < count {
                match kinds[index] {
                    Kind::On => {
                        self.line_to(scaled(points[index]));
                        index += 1;
                    }
                    Kind::Quadratic => {
                        let control = points[index];
                        index += 1;
                        let end = match kinds.get(index).filter(|_| index < count) {
                            Some(Kind::On) => {
                                index += 1;
                                points[index - 1]
                            }
                            Some(_) => middle(control, points[index]),
                            None => start,
                        };
                        self.quadratic_to(scaled(control), scaled(end));
                    }
                    Kind::Cubic => {
                        let second = points.get(index + 1).copied().unwrap_or(start);
                        let end = points[..count].get(index + 2).copied().unwrap_or(start);
                        self.cubic_to(scaled(points[index]), scaled(second), scaled(end));
                        index += 3;
                    }
                }
            }
            self.line_to(scaled(start));
        }
    }

    fn set_cell(&mut self, x: i32, y: i32) {
        self.cell = if y < 0 || y >= self.height || x > self.width || x < 0 {
            self.cells.len() - 1
        } else {
            y as usize * (self.width as usize + 1) + x as usize
        };
    }

    #[inline]
    fn add(&mut self, up: i32, left: i32) {
        let cell = &mut self.cells[self.cell];
        cell.cover += up;
        cell.area += up * left;
    }

    fn move_to(&mut self, (x, y): Point) {
        self.set_cell(x >> 8, y >> 8);
        (self.x, self.y) = (x, y);
    }

    fn line_to(&mut self, (to_x, to_y): Point) {
        let (mut cell_x, mut cell_y) = (self.x >> 8, self.y >> 8);
        let (last_x, last_y) = (to_x >> 8, to_y >> 8);
        let (mut x, mut y) = (self.x & 255, self.y & 255);
        let (dx, dy) = (i64::from(to_x - self.x), i64::from(to_y - self.y));
        (self.x, self.y) = (to_x, to_y);

        if cell_x == last_x && cell_y == last_y {
            // It stays in this cell.
        } else if dy == 0 {
            self.set_cell(last_x, last_y);
            return;
        } else if dx == 0 {
            let (end, start, step) = if dy > 0 { (ONE, 0, 1) } else { (0, ONE, -1) };
            while cell_y != last_y {
                self.add(end - y, 2 * x);
                y = start;
                cell_y += step;
                self.set_cell(cell_x, cell_y);
            }
        } else {
            let one = i64::from(ONE);
            // Dividing once is enough, the rest are multiplications.
            let inverse = |needed: bool, by: i64| if needed { 0xffff_ffff / by } else { 0 };
            let inverse_x = inverse(cell_x != last_x, dx);
            let inverse_y = inverse(cell_y != last_y, dy);
            let divide = |a: i64, inverse: i64| {
                ((a as u64).wrapping_mul(inverse as u64) >> 32) as i32
            };
            // Its sign says on which side of a corner the line leaves the cell.
            let mut side = dx * i64::from(y) - dy * i64::from(x);
            while cell_x != last_x || cell_y != last_y {
                if side - dx * one > 0 && side <= 0 {
                    // To the left.
                    let end = divide(-side, -inverse_x);
                    side -= dy * one;
                    self.add(end - y, x);
                    (x, y) = (ONE, end);
                    cell_x -= 1;
                } else if side - dx * one + dy * one > 0 && side - dx * one <= 0 {
                    // Up.
                    side -= dx * one;
                    let end = divide(-side, inverse_y);
                    self.add(ONE - y, x + end);
                    (x, y) = (end, 0);
                    cell_y += 1;
                } else if side + dy * one >= 0 && side - dx * one + dy * one <= 0 {
                    // To the right.
                    side += dy * one;
                    let end = divide(side, inverse_x);
                    self.add(end - y, x + ONE);
                    (x, y) = (0, end);
                    cell_x += 1;
                } else {
                    // Down.
                    let end = divide(side, -inverse_y);
                    side += dx * one;
                    self.add(-y, x + end);
                    (x, y) = (end, ONE);
                    cell_y -= 1;
                }
                self.set_cell(cell_x, cell_y);
            }
        }
        self.add((to_y & 255) - y, x + (to_x & 255));
    }

    fn quadratic_to(&mut self, control: Point, to: Point) {
        let b = (
            i64::from(control.0 - self.x),
            i64::from(control.1 - self.y),
        );
        let a = (
            i64::from(to.0 - control.0) - b.0,
            i64::from(to.1 - control.1) - b.1,
        );
        let mut distance = a.0.abs().max(a.1.abs());
        if distance <= i64::from(ONE / 4) {
            self.line_to(to);
            return;
        }
        // Each time that a curve is cut in half, it is four times closer to a line.
        let mut shift = 16;
        while distance > i64::from(ONE / 4) {
            distance >>= 2;
            shift -= 1;
        }
        let count = 0x10000 >> shift;
        let step = |a: i64, b: i64| {
            let change = a << (2 * shift);
            ((b << (shift + 17)) + change, 2 * change)
        };
        let (mut step_x, change_x) = step(a.0, b.0);
        let (mut step_y, change_y) = step(a.1, b.1);
        let (mut x, mut y) = (i64::from(self.x) << 32, i64::from(self.y) << 32);
        for _ in 0..count {
            x += step_x;
            y += step_y;
            step_x += change_x;
            step_y += change_y;
            self.line_to(((x >> 32) as i32, (y >> 32) as i32));
        }
    }

    fn cubic_to(&mut self, control1: Point, control2: Point, to: Point) {
        // Backwards, so that the part to draw next is at the end.
        let mut stack = [(0, 0); 16 * 3 + 1];
        stack[..4].copy_from_slice(&[to, control2, control1, (self.x, self.y)]);
        let mut top = 0;
        loop {
            let arc = &mut stack[top..];
            let is_far = |a: i32, b: i32, c: i32| (2 * a - 3 * b + c).abs() > ONE / 2;
            let is_curved = is_far(arc[0].0, arc[1].0, arc[3].0)
                || is_far(arc[0].1, arc[1].1, arc[3].1)
                || is_far(arc[3].0, arc[2].0, arc[0].0)
                || is_far(arc[3].1, arc[2].1, arc[0].1);
            if is_curved && arc.len() >= 7 {
                split(arc);
                top += 3;
                continue;
            }
            let end = arc[0];
            self.line_to(end);
            if top == 0 {
                return;
            }
            top -= 3;
        }
    }
}

/// Cuts a cubic curve of four points into two, which share the one in the middle.
fn split(arc: &mut [Point]) {
    let halves = |p0: i32, p1: i32, p2: i32, p3: i32| {
        let (a, b, c) = (p0 + p1, p1 + p2, p2 + p3);
        [
            p0,
            a >> 1,
            (a + b) >> 2,
            (a + 2 * b + c) >> 3,
            (b + c) >> 2,
            c >> 1,
            p3,
        ]
    };
    let x = halves(arc[0].0, arc[1].0, arc[2].0, arc[3].0);
    let y = halves(arc[0].1, arc[1].1, arc[2].1, arc[3].1);
    for (point, coordinates) in arc.iter_mut().zip(x.into_iter().zip(y)) {
        *point = coordinates;
    }
}
