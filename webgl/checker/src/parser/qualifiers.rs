//! The words before a type.

use super::{Parser, Storage, TokenKind};
use crate::Stage;
use crate::log::{Place, Result, error};
use crate::numbers::read_integer;
use crate::types::Precision;

/// What `layout(...)` says.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Layout {
    pub location: Option<(Place, u32)>,
    /// Whether it asks for matrices by row or by column.
    pub row_major: Option<bool>,
    pub std140: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Qualifiers {
    pub place: Place,
    pub invariant: bool,
    pub flat: bool,
    pub smooth: bool,
    pub layout: Option<Layout>,
    /// Such as `const` or `centroid in`, in their order.
    pub storage: Vec<&'static str>,
    pub precision: Option<Precision>,
}

impl Qualifiers {
    pub fn says_more_than_precision(&self) -> bool {
        self.invariant
            || self.flat
            || self.smooth
            || self.layout.is_some()
            || !self.storage.is_empty()
    }
}

impl Parser<'_, '_> {
    pub(super) fn qualifiers(&mut self) -> Result<Qualifiers> {
        let mut found = Qualifiers {
            place: self.place(),
            invariant: false,
            flat: false,
            smooth: false,
            layout: None,
            storage: Vec::new(),
            precision: None,
        };
        // They have to come in this order: `invariant`, `flat`, `layout`, `const`, `highp`.
        let mut last = 0;
        while let TokenKind::Keyword(word) = self.peek().kind {
            let place = self.place();
            let rank = match word {
                "invariant" => 1,
                "flat" | "smooth" => 2,
                "layout" => 3,
                "const" | "in" | "out" | "inout" | "uniform" | "attribute" | "varying"
                | "centroid" => 4,
                "lowp" | "mediump" | "highp" => 5,
                _ => break,
            };
            // Only `layout` may come before `invariant` too.
            let early = found.layout.is_some() && !found.invariant && !found.flat && !found.smooth;
            if rank < last && !(word == "invariant" && last == 3 && early) {
                return error(place, word, "this qualifier has to come before the others");
            }
            if rank == last && rank != 4 {
                return error(place, word, "The qualifier specified multiple times.");
            }
            last = rank;
            self.position += 1;
            if rank < 4 && !self.at_global_level() {
                return error(place, word, "only allowed at global scope");
            }
            match word {
                "invariant" => found.invariant = true,
                "flat" => found.flat = true,
                "smooth" => found.smooth = true,
                "layout" => found.layout = Some(self.layout()?),
                "lowp" => found.precision = Some(Precision::Low),
                "mediump" => found.precision = Some(Precision::Medium),
                "highp" => found.precision = Some(Precision::High),
                _ => found.storage.push(word),
            }
        }
        Ok(found)
    }

    fn layout(&mut self) -> Result<Layout> {
        let mut found = Layout::default();
        self.expect("(")?;
        loop {
            let place = self.place();
            let name = self.name()?;
            match self.name_text(name) {
                "location" => {
                    self.expect("=")?;
                    let number = self.next();
                    let value = match number.kind {
                        TokenKind::Number(text) => read_integer(text)
                            .filter(|number| !number.overflows)
                            .and_then(|number| i32::try_from(number.value).ok()),
                        TokenKind::Value(value) => Some(value).filter(|value| *value >= 0),
                        _ => None,
                    };
                    let Some(value) = value else {
                        self.position -= 1;
                        return self.unexpected();
                    };
                    if found.location.is_some() {
                        let reason = "layout location specified multiple times.";
                        return error(place, "location", reason);
                    }
                    found.location = Some((place, value as u32));
                }
                "std140" => found.std140 = true,
                "row_major" => found.row_major = Some(true),
                "column_major" => found.row_major = Some(false),
                other @ ("shared" | "packed") => {
                    return error(place, other, "Only std140 layout is allowed in WebGL");
                }
                other => return error(place, other, "invalid layout qualifier"),
            }
            if !self.eat(",") {
                break;
            }
        }
        self.expect(")")?;
        Ok(found)
    }

    /// Finds out what the qualifiers of a variable outside of functions make of it.
    pub(super) fn global_storage(&self, qualifiers: &Qualifiers) -> Result<Storage> {
        let vertex = self.settings.stage == Stage::Vertex;
        let place = qualifiers.place;
        let storage = match (&qualifiers.storage[..], self.es3) {
            ([], _) => Storage::Private,
            (["const"], _) => Storage::Const,
            (["uniform"], _) => Storage::Uniform,
            (["attribute"], _) if !vertex => {
                return error(place, "attribute", "supported in vertex shaders only");
            }
            (["attribute"], _) => Storage::Attribute,
            (["varying"], _) if vertex => Storage::VaryingOut,
            (["varying"], _) => Storage::VaryingIn,
            (["in"], true) if vertex => Storage::Attribute,
            (["out"], true) if !vertex => Storage::Output,
            (["in"] | ["centroid", "in"], true) if !vertex => Storage::VaryingIn,
            (["out"] | ["centroid", "out"], true) if vertex => Storage::VaryingOut,
            (["in" | "out"], false) => {
                let word = qualifiers.storage[0];
                let reason = "storage qualifier supported in GLSL ES 3.00 and above only";
                return error(place, word, reason);
            }
            (words, _) => return error(place, words.join(" "), "invalid qualifier combination"),
        };
        let varying = matches!(storage, Storage::VaryingIn | Storage::VaryingOut);
        if (qualifiers.flat || qualifiers.smooth) && !varying {
            let word = if qualifiers.flat { "flat" } else { "smooth" };
            return error(place, word, "invalid qualifier combination");
        }
        if qualifiers.invariant {
            if qualifiers
                .layout
                .is_some_and(|layout| layout.location.is_none())
            {
                return error(place, "invariant", "invalid qualifier combination");
            }
            let fits = match storage {
                Storage::VaryingOut | Storage::Output => true,
                Storage::VaryingIn => !self.es3,
                _ => false,
            };
            if !fits {
                return error(place, "invariant", "Cannot be qualified as invariant.");
            }
        }
        Ok(storage)
    }
}
