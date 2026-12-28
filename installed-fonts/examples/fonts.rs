//! Lists the fonts of this system and how long it took to find them. With names of families, shows
//! which font each gets.

use std::time::Instant;

use sanderling_installed_fonts::{Installed, Wish};

fn main() {
    let start = Instant::now();
    let installed = Installed::get();
    let found = start.elapsed();
    let names: Vec<String> = std::env::args().skip(1).collect();
    if names.is_empty() {
        for font in installed.fonts() {
            println!(
                "{}: {}",
                font.path(),
                font.families().collect::<Vec<_>>().join(", ")
            );
        }
    }
    let start = Instant::now();
    for name in &names {
        if let Some(font) = installed.best(Wish {
            families: &[name],
            ..Wish::default()
        }) {
            println!("{name}: {}", font.path());
        }
    }
    eprintln!(
        "{} fonts in {found:?}, {} answers in {:?}",
        installed.fonts().count(),
        names.len(),
        start.elapsed()
    );
}
