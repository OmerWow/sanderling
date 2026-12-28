//! Whether the uniforms fit into the vectors that there are for them, by the way of packing in
//! appendix A of GLSL ES 1.00, which WebGL asks for.

use std::cmp::Reverse;

use crate::types::{Base, Type, Types};

const COLUMNS: usize = 4;

/// Some variables of the same type.
#[derive(Clone, Copy)]
struct Item {
    /// The components in a row.
    width: usize,
    rows: usize,
    length: usize,
}

/// Whether uniforms of these types fit into this number of vectors.
pub fn fits(types: &Types, uniforms: &[Type], vectors: usize) -> bool {
    let mut items = Vec::new();
    for &uniform in uniforms {
        if !collect(types, uniform, vectors, &mut items) {
            return false;
        }
    }
    items.sort_by_key(|item| (Reverse(item.width), Reverse(item.length)));
    let mut rows = Rows {
        used: vec![[false; COLUMNS]; vectors],
    };
    let height = |width| -> usize {
        let items = items.iter().filter(|item| item.width == width);
        items.map(|item| item.rows).sum()
    };
    // Those of full width come first, then those of three.
    let top = height(4);
    let middle = top + height(3);
    if middle > vectors {
        return false;
    }
    rows.fill(0..top, 0..4);
    rows.fill(top..middle, 0..3);
    // Those of two go down on the left, and then up from the bottom on the right.
    let room = vectors - middle;
    let (mut left, mut right) = (0, 0);
    for item in items.iter().filter(|item| item.width == 2) {
        if left + item.rows <= room {
            left += item.rows;
        } else if right + item.rows <= room {
            right += item.rows;
        } else {
            return false;
        }
    }
    rows.fill(middle..middle + left, 0..2);
    rows.fill(vectors - right..vectors, 2..4);
    // Single ones go where they leave the least room.
    items
        .iter()
        .filter(|item| item.width == 1)
        .all(|item| rows.place(item.rows))
}

/// Takes a type apart into items. False if there are too many.
fn collect(types: &Types, ty: Type, vectors: usize, items: &mut Vec<Item>) -> bool {
    let length = ty.length.unwrap_or(1) as usize;
    if let Some(structure) = types.members(ty.element()) {
        return (0..length).all(|_| {
            let mut fields = structure.fields.iter();
            fields.all(|field| collect(types, field.ty, vectors, items))
        });
    }
    let (width, rows) = match ty.base {
        Base::Matrix { columns, rows } => {
            let most = columns.max(rows);
            // Two columns of two take whole rows.
            let width = if most == 2 { 4 } else { most };
            (width.into(), most.into())
        }
        base => (usize::from(base.components()), 1),
    };
    let rows = rows * length;
    // The limit also keeps the list short.
    if rows > vectors || items.len() > vectors * COLUMNS {
        return false;
    }
    items.push(Item {
        width,
        rows,
        length,
    });
    true
}

struct Rows {
    used: Vec<[bool; COLUMNS]>,
}

impl Rows {
    fn fill(&mut self, rows: std::ops::Range<usize>, columns: std::ops::Range<usize>) {
        for row in &mut self.used[rows] {
            row[columns.clone()].fill(true);
        }
    }

    /// Finds the smallest gap in a column for something one component wide.
    fn place(&mut self, height: usize) -> bool {
        let mut best: Option<(usize, usize, usize)> = None;
        for column in 0..COLUMNS {
            let mut start = 0;
            for row in 0..=self.used.len() {
                if row < self.used.len() && !self.used[row][column] {
                    continue;
                }
                let gap = row - start;
                if gap >= height && best.is_none_or(|(smallest, ..)| gap < smallest) {
                    best = Some((gap, column, start));
                }
                start = row + 1;
            }
        }
        let Some((_, column, start)) = best else {
            return false;
        };
        self.fill(start..start + height, column..column + 1);
        true
    }
}
