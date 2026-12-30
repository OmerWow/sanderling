//! The private names of the classes being compiled.

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

use j8bytecode::{ContextVariable, VariableMode, VariableRole};
use oxc_allocator::Allocator;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Private {
    Field,
    Method { statik: bool },
    Accessor { statik: bool, get: bool, set: bool },
}

pub struct ClassInfo<'a> {
    pub privates: Vec<(&'a str, Private)>,
    pub brands: [&'a str; 2],
    pub brand: bool,
    pub fields: bool,
}

impl Private {
    fn code(self) -> u16 {
        let bits = |list: &[bool]| list.iter().rev().fold(0, |n, &b| n << 1 | u16::from(b));
        match self {
            Self::Field => 0,
            Self::Method { statik } => 1 | bits(&[statik]) << 2,
            Self::Accessor { statik, get, set } => 2 | bits(&[statik, get, set]) << 2,
        }
    }

    fn from_code(code: u16) -> Self {
        let bit = |n: u16| code >> (n + 2) & 1 != 0;
        match code & 3 {
            0 => Self::Field,
            1 => Self::Method { statik: bit(0) },
            _ => Self::Accessor { statik: bit(0), get: bit(1), set: bit(2) },
        }
    }
}

impl<'a> ClassInfo<'a> {
    /// What the code of a direct `eval` inside these classes is told of them: for each class its brands, then its private names.
    pub fn told(classes: &[Arc<Self>]) -> Vec<ContextVariable> {
        let told = |name: &str, code| ContextVariable { name: name.into(), mode: VariableMode::Const, role: VariableRole::Parameter(code) };
        let some = classes.iter().filter(|c| !c.privates.is_empty());
        some.flat_map(|c| c.brands.iter().map(|b| told(b, 0)).chain(c.privates.iter().map(|&(name, p)| told(name, p.code())))).collect()
    }

    /// The names of variables among `all`, and what [`Self::told`] gave.
    pub fn split(all: &[ContextVariable]) -> (&[ContextVariable], &[ContextVariable]) {
        all.split_at(all.iter().position(|v| v.name.starts_with('.') && matches!(v.role, VariableRole::Parameter(_))).unwrap_or(all.len()))
    }

    /// The classes that [`Self::told`] tells of.
    pub fn from_told(told: &[ContextVariable], alloc: &'a Allocator) -> Vec<Arc<Self>> {
        let mut classes = Vec::<Self>::new();
        let mut brands = Vec::new();
        for v in told {
            let name: &'a str = alloc.alloc_str(&v.name);
            if !name.starts_with('#') {
                brands.push(name);
                if let [first, second] = brands[..] {
                    brands.clear();
                    classes.push(Self { privates: Vec::new(), brands: [first, second], brand: false, fields: false });
                }
            } else if let (Some(class), VariableRole::Parameter(code)) = (classes.last_mut(), v.role) {
                class.privates.push((name, Private::from_code(code)));
            }
        }
        classes.into_iter().map(Arc::new).collect()
    }

    /// The private names that [`Self::told`] tells of.
    pub fn told_names(told: &[ContextVariable]) -> Vec<String> {
        told.iter().filter(|v| v.name.starts_with('#')).map(|v| String::from(&*v.name)).collect()
    }
}
