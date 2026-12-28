use std::borrow::Cow;
use std::collections::BTreeSet;

use super::writer::Writer;
use super::{Reader, Refused};

/// Platforms.
const UNICODE: u16 = 0;
const MACINTOSH: u16 = 1;
const WINDOWS: u16 = 3;

const FAMILY: u16 = 1;
const POSTSCRIPT: u16 = 6;

/// Written for names that every font must have.
const SUBSTITUTES: [(u16, &str); 5] = [
    (FAMILY, "OTS derived font"),
    (2, "Unspecified"),
    (4, "OTS derived font"),
    (5, "1.000"),
    (POSTSCRIPT, "OTS-derived-font"),
];

/// Fonts that only look right with their instructions, by a part of their family's name. From
/// FreeType.
const TRICKY: [&str; 20] = [
    "cpop",
    "DFGirl-W6-WIN-BF",
    "DFGothic-EB",
    "DFGyoSho-Lt",
    "DFHei",
    "DFHSGothic-W5",
    "DFHSMincho-W3",
    "DFHSMincho-W7",
    "DFKaiSho-SB",
    "DFKaiShu",
    "DFKai-SB",
    "DFMing",
    "DLC",
    "HuaTianKaiTi?",
    "HuaTianSongTi?",
    "Ming(for ISO10646)",
    "MingLiU",
    "MingMedium",
    "PMingLiU",
    "MingLi43",
];

pub(crate) struct Name<'a> {
    /// In the order of platform, encoding, language and name.
    records: Vec<Record<'a>>,
    languages: Vec<&'a [u8]>,
    pub(crate) ids: BTreeSet<u16>,
}

struct Record<'a> {
    /// Platform, encoding, language and name.
    key: [u16; 4],
    text: Cow<'a, [u8]>,
}

impl<'a> Name<'a> {
    pub(crate) fn parse(data: &'a [u8]) -> Result<Self, Refused> {
        let mut table = Reader::new(data);
        let format = table.u16()?;
        if format > 1 {
            return Err(Refused);
        }
        let count = table.u16()?;
        let strings_offset = usize::from(table.u16()?);
        let strings = data.get(strings_offset..).ok_or(Refused)?;
        let text = |offset: u16, length: u16| {
            strings
                .get(usize::from(offset)..)
                .and_then(|text| text.get(..usize::from(length)))
        };

        let mut records = Vec::with_capacity(count.into());
        let mut ids = BTreeSet::new();
        for _ in 0..count {
            let key = [table.u16()?, table.u16()?, table.u16()?, table.u16()?];
            let (length, offset) = (table.u16()?, table.u16()?);
            let [platform, encoding, _, id] = key;
            let is_known = match platform {
                UNICODE => encoding <= 6,
                MACINTOSH => encoding <= 32,
                2 => encoding <= 2,
                WINDOWS => encoding <= 6 || encoding == 10,
                4 => encoding <= 255,
                _ => false,
            };
            // Names that are not valid are left out.
            let Some(text) = text(offset, length).filter(|_| is_known) else {
                continue;
            };
            let text = if id == POSTSCRIPT {
                match platform {
                    MACINTOSH => postscript_name(text, 1),
                    UNICODE | WINDOWS => postscript_name(text, 2),
                    _ => Some(text.into()),
                }
            } else {
                Some(text.into())
            };
            let Some(text) = text else { continue };
            records.push(Record { key, text });
            ids.insert(id);
        }

        let mut languages = Vec::new();
        if format == 1 {
            for _ in 0..table.u16()? {
                let (length, offset) = (table.u16()?, table.u16()?);
                // Tags are at most 35 characters long. This is more than enough.
                if length > 200 {
                    return Err(Refused);
                }
                languages.push(text(offset, length).ok_or(Refused)?);
            }
        }
        if table.offset() > strings_offset {
            return Err(Refused);
        }

        for (id, substitute) in SUBSTITUTES {
            let is_there = records
                .iter()
                .any(|record| record.key[3] == id && matches!(record.key[0], MACINTOSH | WINDOWS));
            if !is_there {
                records.push(Record {
                    key: [MACINTOSH, 0, 0, id],
                    text: substitute.as_bytes().into(),
                });
                records.push(Record {
                    key: [WINDOWS, 1, 1033, id],
                    text: substitute.bytes().flat_map(|byte| [0, byte]).collect(),
                });
            }
        }
        records.sort_by_key(|record| record.key);
        Ok(Self {
            records,
            languages,
            ids,
        })
    }

    pub(crate) fn is_tricky(&self) -> bool {
        self.records
            .iter()
            .filter(|record| record.key[3] == FAMILY)
            .any(|record| {
                TRICKY.iter().any(|name| {
                    record
                        .text
                        .windows(name.len())
                        .any(|part| part == name.as_bytes())
                })
            })
    }

    pub(crate) fn write(&self, out: &mut Vec<u8>) -> Result<(), Refused> {
        let has_languages = !self.languages.is_empty();
        let mut strings_offset = 6 + self.records.len() * 12;
        if has_languages {
            strings_offset += 2 + self.languages.len() * 4;
        }
        let short = |number: usize| u16::try_from(number).map_err(|_| Refused);
        out.put_u16(has_languages.into());
        out.put_u16(short(self.records.len())?);
        out.put_u16(short(strings_offset)?);
        let mut strings = Vec::new();
        for record in &self.records {
            for part in record.key {
                out.put_u16(part);
            }
            out.put_u16(short(record.text.len())?);
            out.put_u16(short(strings.len())?);
            strings.extend_from_slice(&record.text);
            short(strings.len())?;
        }
        if has_languages {
            out.put_u16(short(self.languages.len())?);
            for language in &self.languages {
                out.put_u16(short(language.len())?);
                out.put_u16(short(strings.len())?);
                strings.extend_from_slice(language);
                short(strings.len())?;
            }
        }
        out.extend_from_slice(&strings);
        Ok(())
    }
}

/// Replaces characters that do not belong in this name, which programs put into files. Returns
/// None if the name cannot be used at all.
fn postscript_name(text: &[u8], bytes_per_character: usize) -> Option<Cow<'_, [u8]>> {
    let is_allowed =
        |byte: u8| byte == 0 || byte.is_ascii_alphanumeric() || b"-._~".contains(&byte);
    let (characters, rest) = (
        text.chunks_exact(bytes_per_character),
        text.len() % bytes_per_character,
    );
    if rest != 0 || characters.len() > 63 {
        return None;
    }
    let mut name = Cow::Borrowed(text);
    for (index, character) in characters.enumerate() {
        let (last, before) = character.split_last()?;
        if before.iter().any(|byte| *byte != 0) {
            return None;
        }
        if !is_allowed(*last) {
            name.to_mut()[(index + 1) * bytes_per_character - 1] = b'_';
        }
    }
    Some(name)
}
