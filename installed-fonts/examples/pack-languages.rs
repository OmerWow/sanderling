//! Packs Fontconfig's lists of the characters that each language needs into `src/languages.bin`:
//! `cargo run --example pack-languages <fontconfig>/fc-lang src/languages.bin`

use std::collections::BTreeMap;
use std::path::Path;

type Page = [u8; 32];

fn read(folder: &Path, file: &str, pages: &mut BTreeMap<u16, Page>) {
    let text = std::fs::read_to_string(folder.join(file)).unwrap();
    for line in text.lines() {
        let line = line.split('#').next().unwrap().trim();
        if let Some(file) = line.strip_prefix("include ") {
            read(folder, file.trim(), pages);
            continue;
        }
        let line = line.split('\t').next().unwrap().trim();
        if line.is_empty() {
            continue;
        }
        let (take, range) = match line.strip_prefix('-') {
            Some(line) => (true, line),
            None => (false, line),
        };
        let number =
            |text: &str| u32::from_str_radix(text.trim().trim_start_matches("0x"), 16).unwrap();
        let ends = range.split_once('-').or_else(|| range.split_once(".."));
        let (first, last) = ends.unwrap_or((range, range));
        for character in number(first)..=number(last) {
            let page = pages.entry((character >> 8) as u16).or_default();
            let bit = 1 << (character & 7);
            let byte = &mut page[(character >> 3 & 31) as usize];
            *byte = if take { *byte & !bit } else { *byte | bit };
        }
    }
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let folder = Path::new(&args[0]);
    let mut languages = BTreeMap::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let file = entry.unwrap().file_name().into_string().unwrap();
        if let Some(name) = file.strip_suffix(".orth") {
            let mut pages = BTreeMap::new();
            read(folder, &file, &mut pages);
            pages.retain(|_, page| *page != [0; 32]);
            languages.insert(name.replace('_', "-").to_lowercase(), pages);
        }
    }
    let mut numbers = BTreeMap::<Page, u16>::new();
    for page in languages.values().flat_map(|pages| pages.values()) {
        numbers.insert(*page, 0);
    }
    for (number, value) in numbers.values_mut().enumerate() {
        *value = number as u16;
    }
    let mut out = (numbers.len() as u16).to_le_bytes().to_vec();
    out.extend(numbers.keys().flatten());
    out.extend((languages.len() as u16).to_le_bytes());
    for (name, pages) in &languages {
        out.extend((name.len() as u16).to_le_bytes());
        out.extend(name.bytes());
        out.extend((pages.len() as u16).to_le_bytes());
        for (number, page) in pages {
            out.extend(number.to_le_bytes());
            out.extend(numbers[page].to_le_bytes());
        }
    }
    std::fs::write(&args[1], &out).unwrap();
    println!(
        "{} languages, {} pages, {} bytes",
        languages.len(),
        numbers.len(),
        out.len()
    );
}
