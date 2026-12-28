//! Looks for fonts, and reads what they say about themselves.

use std::path::Path;
use std::sync::{Arc, Mutex};

use encoding_rs::{BIG5, EUC_KR, Encoding, GB18030, MACINTOSH, SHIFT_JIS};
use memmap2::Mmap;
use read_fonts::tables::cmap::CmapSubtable;
use read_fonts::tables::fvar::VariationAxisRecord;
use read_fonts::tables::name::Name as NameTable;
use read_fonts::types::Tag;
use read_fonts::{FileRef, FontRef, TableProvider};
use serde::{Deserialize, Serialize};

use crate::cache::{self, Stamp};
use crate::chars::Chars;
use crate::config::Config;
use crate::languages::Languages;
use crate::pattern::{Name, Pattern, Value};
use crate::rules;

/// How many threads read fonts. Disks and phones' processors gain little from more.
const MOST_THREADS: usize = 8;

/// What a file says, before the rules of the system change it.
#[derive(Debug, Serialize, Deserialize)]
pub struct Face {
    chars: Arc<Chars>,
    languages: Arc<Languages>,
    /// One for each style. All have the characters and languages above.
    styles: Vec<Pattern>,
}

/// All fonts, in Fontconfig's order: when two fit equally well, the first one is taken.
pub fn all(config: &Config, cache: Option<&Path>) -> Vec<Pattern> {
    let files = files(config);
    let mut known = cache.map(cache::read).unwrap_or_default();
    let mut found: Vec<File> = files
        .into_iter()
        .map(|path| {
            let stamp = Stamp::of(Path::new(&path));
            let faces = known
                .remove(&path)
                .filter(|(old, _)| stamp == Some(*old))
                .map(|(_, faces)| faces);
            File { path, stamp, faces }
        })
        .collect();
    let new: Vec<_> = found
        .iter_mut()
        .filter(|file| file.faces.is_none())
        .collect();
    if !new.is_empty() || !known.is_empty() {
        read(new);
        if let Some(cache) = cache {
            cache::write(cache, &found);
        }
    }

    let mut fonts = Vec::new();
    for face in found
        .into_iter()
        .flat_map(|file| file.faces.unwrap_or_default())
    {
        for mut font in face.styles {
            font.add(Name::CHARS, Value::Chars(face.chars.clone()));
            font.add(Name::LANGUAGES, Value::Languages(face.languages.clone()));
            config.add_generics(&mut font);
            rules::apply(&config.scanned, &mut font, config.names.count());
            if config.accepts_font(&font) {
                fonts.push(font);
            }
        }
    }
    fonts
}

pub struct File {
    pub path: String,
    pub stamp: Option<Stamp>,
    pub faces: Option<Vec<Face>>,
}

/// Several at once: a disk that has them all to fetch is twice as fast then.
fn read(files: Vec<&mut File>) {
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MOST_THREADS);
    let files = Mutex::new(files.into_iter());
    let next = || files.lock().ok()?.next();
    let work = || {
        while let Some(file) = next() {
            file.faces = Some(faces_of(&file.path));
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..threads {
            scope.spawn(work);
        }
        work();
    });
}

fn files(config: &Config) -> Vec<String> {
    let mut folders = config.folders.clone();
    let mut files = Vec::new();
    let mut at = 0;
    while let Some(folder) = folders.get(at).cloned() {
        at += 1;
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        let names = entries.flatten().map(|entry| entry.file_name());
        let mut names: Vec<_> = names
            .filter(|name| !name.as_encoded_bytes().starts_with(b"."))
            .collect();
        names.sort_unstable();
        for name in names {
            let path = folder.join(name);
            // Servo names fonts by paths that are text.
            let Some(text) = path.to_str() else {
                continue;
            };
            if !config.accepts_path(text) {
                continue;
            }
            // Links can lead in circles. The path gets longer with each, and the system stops.
            if path.is_dir() {
                if !folders.contains(&path) {
                    folders.push(path);
                }
            } else {
                files.push(text.to_owned());
            }
        }
    }
    files
}

fn faces_of(path: &str) -> Vec<Face> {
    let Ok(file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    // SAFETY: the system's fonts do not change while programs use them. Servo does the same.
    let Ok(data) = (unsafe { Mmap::map(&file) }) else {
        return Vec::new();
    };
    // Old kinds are left out: nothing here could draw them.
    if !matches!(
        data.get(..4),
        Some([0, 1, 0, 0] | b"true" | b"OTTO" | b"ttcf")
    ) {
        return Vec::new();
    }
    match FileRef::new(&data) {
        Ok(file) => {
            let faces = file.fonts().enumerate();
            faces
                .filter_map(|(index, font)| face(&font.ok()?, path, index as i32))
                .collect()
        }
        Err(_) => Vec::new(),
    }
}

const WEIGHT: Tag = Tag::new(b"wght");
const WIDTH: Tag = Tag::new(b"wdth");
const SIZE: Tag = Tag::new(b"opsz");

/// One of the styles that a variable font names.
struct Instance {
    style: u16,
    /// For each axis.
    values: Vec<f64>,
}

#[derive(Clone, Copy)]
enum Kind<'a> {
    /// As it is without any settings.
    Usual,
    Instance(&'a Instance),
    /// All that can be set.
    Variable,
}

fn has(font: &FontRef, table: &[u8; 4]) -> bool {
    font.table_data(Tag::new(table))
        .is_some_and(|data| !data.is_empty())
}

fn face(font: &FontRef, path: &str, index: i32) -> Option<Face> {
    // Without these, FreeType does not open a font.
    if ![b"head", b"hhea", b"hmtx", b"maxp"]
        .into_iter()
        .all(|table| has(font, table))
    {
        return None;
    }
    let glyphs = font.maxp().map_or(0, |maxp| u32::from(maxp.num_glyphs()));
    let (chars, is_symbol) = characters(font, glyphs);
    let code_pages = font.os2().ok().filter(|os2| os2.version() >= 1);
    let code_pages = code_pages
        .and_then(|os2| os2.ul_code_page_range_1())
        .unwrap_or(0);
    // Fonts for symbols often claim Latin letters.
    let languages = if is_symbol {
        Languages::default()
    } else {
        Languages::of(&chars, code_pages)
    };

    let fvar = font.fvar().ok();
    let axes = fvar
        .as_ref()
        .and_then(|fvar| fvar.axes().ok())
        .unwrap_or_default();
    let instances: Vec<_> = fvar
        .as_ref()
        .and_then(|fvar| fvar.instances().ok())
        .into_iter()
        .flat_map(|instances| instances.iter().collect::<Vec<_>>())
        .map(|instance| {
            let instance = instance.ok()?;
            let values = instance
                .coordinates
                .iter()
                .map(|value| value.get().to_f64())
                .collect();
            Some(Instance {
                style: instance.subfamily_name_id.to_u16(),
                values,
            })
        })
        .collect();

    let mut styles = Vec::with_capacity(1);
    let mut add = |kind, index| {
        if let Some(mut pattern) = pattern(font, path, axes, kind) {
            pattern.add(Name::INDEX, Value::Integer(index));
            pattern.add(Name::SYMBOL, Value::Bool(Some(is_symbol)));
            styles.push(pattern);
        }
    };
    add(Kind::Usual, index);
    for (number, instance) in instances.iter().enumerate() {
        let Some(instance) = instance else {
            continue;
        };
        let usual = instance
            .values
            .iter()
            .zip(axes)
            .all(|(value, axis)| *value == axis.default_value().to_f64());
        if !usual && number < 0x7fff {
            add(Kind::Instance(instance), (number as i32 + 1) << 16 | index);
        }
    }
    if !axes.is_empty() {
        add(Kind::Variable, index);
    }
    Some(Face {
        chars: Arc::new(chars),
        languages: Arc::new(languages),
        styles,
    })
}

fn pattern(
    font: &FontRef,
    path: &str,
    axes: &[VariationAxisRecord],
    kind: Kind,
) -> Option<Pattern> {
    let has = |table| has(font, table);
    let yes = |value| Value::Bool(Some(value));
    let mut pattern = Pattern::default();
    // Next to pictures from Apple, outlines are only boxes.
    let is_outline = (has(b"glyf") || has(b"CFF ") || has(b"CFF2")) && !has(b"sbix");
    let picture_sizes = picture_sizes(font);
    let has_colors = !picture_sizes.is_empty() || has(b"SVG ") || has(b"COLR") && has(b"CPAL");
    // Old fonts of pictures with one color, which nothing here draws.
    if !is_outline && !has_colors {
        return None;
    }
    pattern.add(Name::OUTLINE, yes(is_outline));
    pattern.add(Name::COLOR, yes(has_colors));
    pattern.add(Name::SCALABLE, yes(true));
    if !is_outline {
        pattern.add(Name::ANTIALIAS, yes(false));
        for size in picture_sizes {
            pattern.add(Name::PIXEL_SIZE, Value::Real(f64::from(size)));
        }
    }

    let os2 = font.os2().ok().filter(|os2| os2.version() != 0xffff);
    let (mut weight, mut width) = (None, None);
    let mut has_size = false;
    let (mut weight_factor, mut width_factor) = (1.0, 1.0);
    match kind {
        Kind::Usual => {
            for axis in axes.iter().filter(|axis| axis.axis_tag() == SIZE) {
                pattern.add(Name::SIZE, Value::Real(axis.default_value().to_f64()));
                has_size = true;
            }
        }
        Kind::Instance(instance) => {
            for (axis, value) in axes.iter().zip(&instance.values) {
                let usual = axis.default_value().to_f64();
                let factor = if usual != 0.0 { value / usual } else { 1.0 };
                match axis.axis_tag() {
                    WEIGHT => weight_factor = factor,
                    WIDTH => width_factor = factor,
                    SIZE => {
                        pattern.add(Name::SIZE, Value::Real(*value));
                        has_size = true;
                    }
                    _ => {}
                }
            }
        }
        Kind::Variable => {
            for axis in axes {
                let (least, most) = (axis.min_value().to_f64(), axis.max_value().to_f64());
                let usual = axis.default_value().to_f64();
                if least > usual || usual > most || least == most {
                    continue;
                }
                match axis.axis_tag() {
                    WEIGHT => {
                        weight = Some(Value::Range(weight_from_css(least), weight_from_css(most)));
                    }
                    WIDTH => width = Some(Value::Range(least, most)),
                    SIZE => {
                        pattern.add(Name::SIZE, Value::Range(least, most));
                        has_size = true;
                    }
                    _ => {}
                }
            }
            if weight.is_none() && width.is_none() && !has_size {
                return None;
            }
        }
    }
    let is_variable = matches!(kind, Kind::Variable);
    pattern.add(Name::VARIABLE, yes(is_variable));
    pattern.add(Name::NAMED_INSTANCE, yes(matches!(kind, Kind::Instance(_))));

    add_names(&mut pattern, font, path, kind);

    pattern.add(Name::FILE, Value::text(path));
    let is_cff = font.table_directory().sfnt_version() == u32::from_be_bytes(*b"OTTO");
    pattern.add(
        Name::FORMAT,
        Value::text(if is_cff { "CFF" } else { "TrueType" }),
    );
    pattern.add(Name::HAS_HINTS, yes(has(b"prep")));
    pattern.add(Name::ORDER, Value::Integer(0));
    let head = font.head().ok();
    let version = head.as_ref().map_or(0, |head| {
        i32::from_be_bytes(head.font_revision().to_be_bytes())
    });
    pattern.add(Name::VERSION, Value::Integer(version));

    let mut foundry = String::from("unknown");
    if let Some(os2) = &os2 {
        if weight.is_none() {
            let class = f64::from(os2.us_weight_class());
            weight = Some(Value::Real(weight_from_css(class * weight_factor)));
        }
        if width.is_none() {
            const WIDTHS: [f64; 9] = [50.0, 63.0, 75.0, 87.0, 100.0, 113.0, 125.0, 150.0, 200.0];
            let class = usize::from(os2.us_width_class()).wrapping_sub(1);
            width = WIDTHS
                .get(class)
                .map(|width| Value::Real(width * width_factor));
        }
        let sizes = os2
            .us_lower_optical_point_size()
            .zip(os2.us_upper_optical_point_size());
        if let Some((least, most)) = sizes.filter(|_| !has_size && os2.version() >= 5) {
            let (least, most) = (f64::from(least) / 20.0, f64::from(most) / 20.0);
            pattern.add(
                Name::SIZE,
                if least == most {
                    Value::Real(least)
                } else {
                    Value::Range(least, most)
                },
            );
        }
        let vendor = os2.ach_vend_id().to_be_bytes();
        if os2.version() >= 1 && vendor[0] != 0 {
            let end = vendor.iter().position(|byte| *byte == 0).unwrap_or(4);
            foundry = vendor[..end].iter().map(|byte| char::from(*byte)).collect();
        }
    }
    pattern.add(Name::FOUNDRY, Value::text(&foundry));
    let generic = generic(font, &pattern).unwrap_or(0);
    pattern.add(Name::GENERIC, Value::Integer(generic));

    // The rest from the names of the style.
    let styles: Vec<String> = pattern
        .get(Name::STYLE)
        .iter()
        .filter_map(|(style, _)| Some(style.as_text()?.squeezed.clone()))
        .collect();
    let find = |words: &[(&str, i32)]| {
        styles.iter().find_map(|style| {
            words
                .iter()
                .find(|(word, _)| style.contains(word))
                .map(|(_, value)| *value)
        })
    };
    let (is_italic, is_bold) = match (&os2, &head) {
        (Some(os2), _) if is_outline => {
            let bits = os2.fs_selection().bits();
            (bits & (1 << 9 | 1) != 0, bits & 1 << 5 != 0)
        }
        (_, Some(head)) => {
            let bits = head.mac_style().bits();
            (bits & 2 != 0, bits & 1 != 0)
        }
        _ => (false, false),
    };
    let slant = find(&[("italic", 100), ("kursiv", 100), ("oblique", 110)]);
    pattern.add(
        Name::SLANT,
        Value::Integer(slant.unwrap_or(if is_italic { 100 } else { 0 })),
    );
    let weight = weight.unwrap_or_else(|| {
        let weight = find(&WEIGHTS).unwrap_or(if is_bold { 200 } else { 100 });
        Value::Real(f64::from(weight))
    });
    pattern.add(Name::WEIGHT, weight);
    let width = width.unwrap_or_else(|| Value::Real(f64::from(find(&WIDTHS).unwrap_or(100))));
    pattern.add(Name::WIDTH, width);
    const FANCY: [(&str, i32); 6] = [
        ("shadow", 1),
        ("caps", 1),
        ("antiqua", 1),
        ("romansc", 1),
        ("embosed", 1),
        ("dunhill", 1),
    ];
    pattern.add(Name::DECORATIVE, yes(find(&FANCY).is_some()));
    Some(pattern)
}

/// Which general family a font belongs to, by the numbers that Fontconfig has for them, if the font
/// says so itself. Fontconfig also knows many by name. The rules of the system say it of some more.
fn generic(font: &FontRef, pattern: &Pattern) -> Option<i32> {
    // What says more comes first: "Sans Mono" is monospace.
    const WORDS: [(&str, i32); 9] = [
        ("emoji", 11),
        ("math", 12),
        ("fangsong", 13),
        ("mono", 3),
        ("nastaliq", 4),
        ("naskh", 1),
        ("kufi", 2),
        ("sans", 2),
        ("serif", 1),
    ];
    let name = &pattern.first(Name::FAMILY)?.as_text()?.folded;
    if name.ends_with(" ui") {
        return Some(6);
    }
    let word = WORDS.iter().find(|(word, _)| name.contains(word));
    if let Some((_, generic)) = word {
        return Some(*generic);
    }
    if font.post().is_ok_and(|post| post.is_fixed_pitch() != 0) {
        return Some(3);
    }
    // The kind of the font, that of its serifs, its weight, and how wide its letters are.
    match font.os2().ok()?.panose_10() {
        [2, _, _, 9, ..] => Some(3),
        [2, 2..=10, ..] => Some(1),
        [2, 11..=15, ..] => Some(2),
        _ => None,
    }
}

/// The sizes of its pictures with colors.
fn picture_sizes(font: &FontRef) -> Vec<u16> {
    if let Ok(cblc) = font.cblc() {
        cblc.bitmap_sizes()
            .iter()
            .map(|size| u16::from(size.ppem_y()))
            .collect()
    } else if let Ok(sbix) = font.sbix() {
        sbix.strikes()
            .iter()
            .filter_map(|strike| Some(strike.ok()?.ppem()))
            .collect()
    } else {
        Vec::new()
    }
}

/// The first one that fits counts.
const WEIGHTS: [(&str, i32); 22] = [
    ("thin", 0),
    ("extralight", 40),
    ("ultralight", 40),
    ("demilight", 55),
    ("semilight", 55),
    ("light", 50),
    ("book", 75),
    ("regular", 80),
    ("normal", 80),
    ("medium", 100),
    ("demibold", 180),
    ("demi", 180),
    ("semibold", 180),
    ("extrabold", 205),
    ("superbold", 205),
    ("ultrabold", 205),
    ("bold", 200),
    ("ultrablack", 215),
    ("superblack", 215),
    ("extrablack", 215),
    ("black", 210),
    ("heavy", 210),
];

const WIDTHS: [(&str, i32); 10] = [
    ("ultracondensed", 50),
    ("extracondensed", 63),
    ("semicondensed", 87),
    ("condensed", 75),
    ("normal", 100),
    ("semiexpanded", 113),
    ("extraexpanded", 150),
    ("ultraexpanded", 200),
    ("expanded", 125),
    ("extended", 125),
];

/// From the scale of fonts and style sheets to Fontconfig's own.
fn weight_from_css(weight: f64) -> f64 {
    const SCALE: [(f64, f64); 13] = [
        (0.0, 0.0),
        (100.0, 0.0),
        (200.0, 40.0),
        (300.0, 50.0),
        (350.0, 55.0),
        (380.0, 75.0),
        (400.0, 80.0),
        (500.0, 100.0),
        (600.0, 180.0),
        (700.0, 200.0),
        (800.0, 205.0),
        (900.0, 210.0),
        (1000.0, 215.0),
    ];
    let weight = weight.clamp(0.0, 1000.0);
    let above = SCALE
        .iter()
        .position(|(css, _)| *css >= weight)
        .unwrap_or(0)
        .max(1);
    let ((from, first), (to, last)) = (SCALE[above - 1], SCALE[above]);
    first + (weight - from) * (last - first) / (to - from)
}

const FAMILIES: [u16; 3] = [21, 16, 1];
const FULL_NAMES: [u16; 2] = [18, 4];
const STYLES: [u16; 3] = [22, 17, 2];

fn add_names(pattern: &mut Pattern, font: &FontRef, path: &str, kind: Kind) {
    let table = font.name().ok();
    let names = table.as_ref().map(|table| names(table)).unwrap_or_default();
    let is_variable = matches!(kind, Kind::Variable);
    // Windows, Unicode, Macintosh, ISO.
    for platform in [3, 0, 1, 2] {
        for (ids, target) in [
            (&FAMILIES[..], Name::FAMILY),
            (&FULL_NAMES, Name::FULL_NAME),
            (&STYLES, Name::STYLE),
        ] {
            if is_variable && target != Name::FAMILY {
                continue;
            }
            for id in ids {
                let id = match (kind, id) {
                    (Kind::Instance(_), 22 | 17 | 4) => continue,
                    (Kind::Instance(instance), 2) => instance.style,
                    _ => *id,
                };
                for name in names
                    .iter()
                    .filter(|name| name.platform == platform && name.id == id)
                {
                    let Some(text) = name.text(table.as_ref()) else {
                        continue;
                    };
                    let text = Value::text(text.trim_matches(' '));
                    let squeezed =
                        |value: &Value| value.as_text().map(|text| text.squeezed.clone());
                    let known = pattern
                        .get(target)
                        .iter()
                        .any(|(old, _)| squeezed(old) == squeezed(&text));
                    if !known {
                        pattern.add(target, text);
                    }
                }
            }
        }
    }
    if !pattern.has(Name::FAMILY) {
        let file = Path::new(path).file_stem().unwrap_or_default();
        pattern.add(Name::FAMILY, Value::text(&file.to_string_lossy()));
    }
    if is_variable {
        return;
    }
    if !pattern.has(Name::STYLE) {
        pattern.add(Name::STYLE, Value::text("Regular"));
    }
    if !pattern.has(Name::FULL_NAME) {
        let first = |name| {
            pattern
                .first(name)
                .and_then(Value::as_text)
                .map_or("", |text| &text.text)
        };
        let full = format!("{} {}", first(Name::FAMILY), first(Name::STYLE));
        pattern.add(Name::FULL_NAME, Value::text(&full));
    }
}

struct RawName {
    platform: u16,
    encoding: u16,
    language: u16,
    id: u16,
    place: (usize, usize),
}

/// English first.
fn names(table: &NameTable) -> Vec<RawName> {
    let mut names: Vec<_> = table
        .name_record()
        .iter()
        .map(|record| RawName {
            platform: record.platform_id(),
            encoding: record.encoding_id(),
            language: record.language_id(),
            id: record.name_id().to_u16(),
            place: (
                record.string_offset().to_u32() as usize,
                usize::from(record.length()),
            ),
        })
        .collect();
    names.sort_by_key(|name| {
        let is_english = matches!((name.platform, name.language), (1, 0) | (3, 0x409));
        (
            name.platform,
            name.id,
            name.encoding,
            !is_english,
            name.language,
        )
    });
    names
}

impl RawName {
    fn text(&self, table: Option<&NameTable>) -> Option<String> {
        let (start, length) = self.place;
        let bytes = table?
            .string_data()
            .as_bytes()
            .get(start..start.checked_add(length)?)?;
        let text = match (self.platform, self.encoding) {
            (0, _) | (3, 0 | 1 | 10) | (2, 1) => wide(bytes)?,
            // Names for the Macintosh with languages of Windows are broken.
            (1, 0) if self.language >= 0x100 => return None,
            (1, 0) if self.language == 11 => decode(SHIFT_JIS, bytes)?,
            (1, 0) => decode(MACINTOSH, bytes)?,
            (1, 1) | (3, 2) => decode(SHIFT_JIS, bytes)?,
            (3, 3) => decode(GB18030, bytes)?,
            (3, 4) => decode(BIG5, bytes)?,
            (3, 5) => decode(EUC_KR, bytes)?,
            (2, 0 | 2) => bytes.iter().map(|byte| char::from(*byte)).collect(),
            _ => return None,
        };
        let text = text.split('\0').next()?.to_owned();
        (!text.trim_matches(' ').is_empty()).then_some(text)
    }
}

/// Some that should be in an old encoding are not.
fn decode(encoding: &'static Encoding, bytes: &[u8]) -> Option<String> {
    match encoding.decode_without_bom_handling_and_without_replacement(bytes) {
        Some(text) => Some(text.into_owned()),
        None => wide(bytes),
    }
}

fn wide(bytes: &[u8]) -> Option<String> {
    let (units, []) = bytes.as_chunks::<2>() else {
        return None;
    };
    char::decode_utf16(units.iter().map(|two| u16::from_be_bytes(*two)))
        .collect::<Result<_, _>>()
        .ok()
}

/// Also returns whether it is a font for symbols, with places of its own instead of characters.
fn characters(font: &FontRef, glyphs: u32) -> (Chars, bool) {
    let Ok(cmap) = font.cmap() else {
        return (Chars::default(), false);
    };
    let tables: Vec<_> = cmap
        .encoding_records()
        .iter()
        .filter_map(|record| {
            let table = record.subtable(cmap.offset_data()).ok()?;
            let kind = (record.platform_id() as u16, record.encoding_id());
            (!matches!(table, CmapSubtable::Format14(_))).then_some((kind, table))
        })
        .collect();
    // As FreeType chooses: those with all characters first, and from the end.
    let find = |fits: fn((u16, u16)) -> bool| tables.iter().rev().find(|(kind, _)| fits(*kind));
    let unicode = find(|kind| matches!(kind, (3, 10) | (0, 4)))
        .or_else(|| find(|kind| matches!(kind, (3, 1) | (0 | 2, _))));
    let read = |table: &CmapSubtable| -> Chars {
        // Characters that control something are often there, but never asked for.
        let characters = table.iter().filter(|(character, glyph)| {
            *character > 0x1f && glyph.to_u32() != 0 && glyph.to_u32() < glyphs
        });
        characters.map(|(character, _)| character).collect()
    };
    if let Some((_, table)) = unicode {
        return (read(table), false);
    }
    if let Some((_, table)) = tables.iter().find(|(kind, _)| *kind == (3, 0)) {
        let mut chars = read(table);
        for character in 0xf000..0xf100 {
            if chars.contains(character) {
                chars.insert(character - 0xf000);
            }
        }
        return (chars, true);
    }
    (Chars::default(), false)
}
