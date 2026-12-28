//! Compares with Fontconfig's own programs, where they are installed. Set FONTCONFIG_FILE to try
//! other settings and fonts.

use std::collections::BTreeMap;
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

/// None if there is no such program.
fn ask(program: &str, arguments: &[&str]) -> Option<String> {
    let output = Command::new(program).args(arguments).output().ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn numbers(value: Option<&Value>) -> String {
    match value.and_then(Value::as_range) {
        Some((first, last)) if first == last => format!("{first:.1}"),
        Some((first, last)) => format!("{first:.1} {last:.1}"),
        None => String::new(),
    }
}

/// The text of a list as Fontconfig writes it.
fn shown(font: &Pattern, name: Name) -> String {
    let texts = font.get(name).iter().map(|(value, _)| match value {
        Value::Text(text) => text.text.clone(),
        Value::Bool(value) => if *value == Some(true) {
            "True"
        } else {
            "False"
        }
        .into(),
        Value::Languages(languages) => {
            let mut names: Vec<_> = languages.names().collect();
            names.sort_unstable();
            names.join("|")
        }
        Value::Chars(chars) => {
            let mut ranges: Vec<(u32, u32)> = Vec::new();
            for (number, page) in chars.pages() {
                let characters =
                    (0..256u32).filter(|low| page[*low as usize / 64] >> (low % 64) & 1 != 0);
                for character in characters.map(|low| u32::from(*number) << 8 | low) {
                    match ranges.last_mut() {
                        Some((_, last)) if *last + 1 == character => *last = character,
                        _ => ranges.push((character, character)),
                    }
                }
            }
            let ranges = ranges.iter().map(|(first, last)| match first == last {
                true => format!("{first:x}"),
                false => format!("{first:x}-{last:x}"),
            });
            ranges.collect::<Vec<_>>().join(" ")
        }
        value => numbers(Some(value)),
    });
    texts.collect::<Vec<_>>().join(",")
}

const COMPARED: [(&str, Name); 20] = [
    ("family", Name::FAMILY),
    ("style", Name::STYLE),
    ("fullname", Name::FULL_NAME),
    ("foundry", Name::FOUNDRY),
    ("fontformat", Name::FORMAT),
    ("weight", Name::WEIGHT),
    ("width", Name::WIDTH),
    ("slant", Name::SLANT),
    ("size", Name::SIZE),
    ("pixelsize", Name::PIXEL_SIZE),
    ("outline", Name::OUTLINE),
    ("scalable", Name::SCALABLE),
    ("color", Name::COLOR),
    ("symbol", Name::SYMBOL),
    ("decorative", Name::DECORATIVE),
    ("fonthashint", Name::HAS_HINTS),
    ("namedinstance", Name::NAMED_INSTANCE),
    ("fontversion", Name::VERSION),
    ("lang", Name::LANGUAGES),
    ("charset", Name::CHARS),
];

/// Fontconfig writes numbers in several ways.
fn normal(name: Name, text: &str) -> String {
    match name {
        Name::WEIGHT
        | Name::WIDTH
        | Name::SLANT
        | Name::SIZE
        | Name::PIXEL_SIZE
        | Name::VERSION => {
            let values = text.split(',').map(|value| {
                let numbers = value.trim_matches(['[', ']']).split(' ');
                let mut numbers: Vec<_> = numbers
                    .filter_map(|number| number.parse::<f64>().ok())
                    .collect();
                numbers.dedup();
                numbers
                    .iter()
                    .map(|number| format!("{number:.1}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            });
            values.collect::<Vec<_>>().join(",")
        }
        Name::LANGUAGES => {
            let mut names: Vec<_> = text.split('|').collect();
            names.sort_unstable();
            names.join("|")
        }
        // Characters that control something are left out here.
        Name::CHARS => {
            let ranges = text.split(' ').filter_map(|range| {
                let (first, last) = range.split_once('-').unwrap_or((range, range));
                let number = |text| u32::from_str_radix(text, 16).ok();
                let (first, last) = (number(first)?.max(0x20), number(last)?);
                match first.cmp(&last) {
                    std::cmp::Ordering::Less => Some(format!("{first:x}-{last:x}")),
                    std::cmp::Ordering::Equal => Some(format!("{first:x}")),
                    std::cmp::Ordering::Greater => None,
                }
            });
            ranges.collect::<Vec<_>>().join(" ")
        }
        _ => text.to_owned(),
    }
}

#[test]
fn same_fonts_as_fontconfig() {
    let mut format = String::from("%{file}\t%{index}\t%{variable}");
    let mut arguments = vec![":", "file", "index", "variable"];
    for (name, _) in COMPARED {
        format += &format!("\t%{{{name}}}");
        arguments.push(name);
    }
    format += "\n";
    let format = format!("--format={format}");
    arguments.insert(0, &format);
    let Some(listed) = ask("fc-list", &arguments) else {
        return;
    };
    let mut theirs = BTreeMap::new();
    for line in listed.lines() {
        let parts: Vec<_> = line.split('\t').collect();
        if parts.len() == 3 + COMPARED.len() && matches!(parts[7], "TrueType" | "CFF") {
            theirs.insert(
                (parts[0].to_owned(), parts[1].to_owned(), parts[2] == "True"),
                parts[3..].join("\t"),
            );
        }
    }
    let mut differences = Vec::new();
    for font in Installed::get().fonts() {
        let key = (
            font.path().to_owned(),
            font.integer(Name::INDEX).to_string(),
            font.is_variable(),
        );
        let Some(their) = theirs.remove(&key) else {
            differences.push(format!("{key:?} is only here"));
            continue;
        };
        for ((label, name), their) in COMPARED.into_iter().zip(their.split('\t')) {
            let (our, their) = (shown(font.0, name), normal(name, their));
            // Some names it reads a second time in a wrong encoding, and gets nonsense at the end.
            let is_name = matches!(name, Name::FAMILY | Name::FULL_NAME) && !our.is_empty();
            if our != their && !(is_name && their.starts_with(&format!("{our},"))) {
                let start = our
                    .bytes()
                    .zip(their.bytes())
                    .take_while(|(a, b)| a == b)
                    .count()
                    .saturating_sub(12);
                let cut = |text: &str| {
                    String::from_utf8_lossy(&text.as_bytes()[start.min(text.len())..])
                        .chars()
                        .take(60)
                        .collect::<String>()
                };
                differences.push(format!(
                    "{key:?} {label}: {:?} instead of {:?}",
                    cut(&our),
                    cut(&their)
                ));
            }
        }
    }
    differences.extend(theirs.keys().map(|key| format!("{key:?} is missing")));
    assert!(
        differences.is_empty(),
        "{} differences\n{}",
        differences.len(),
        differences.join("\n")
    );
}

#[test]
fn same_choices_as_fontconfig() {
    if ask("fc-match", &[]).is_none() {
        return;
    }
    let installed = Installed::get();
    let mut families: Vec<&str> = installed.fonts().flat_map(|font| font.families()).collect();
    families.sort_unstable();
    families.dedup();
    let general = [
        "serif",
        "sans-serif",
        "monospace",
        "cursive",
        "fantasy",
        "system-ui",
        "emoji",
        "math",
    ];
    let common = [
        "Arial",
        "Helvetica",
        "Helvetica Neue",
        "Times New Roman",
        "Times",
        "Courier New",
        "Courier",
        "Georgia",
        "Verdana",
        "Tahoma",
        "Trebuchet MS",
        "Segoe UI",
        "Roboto",
        "Calibri",
        "Cambria",
        "Consolas",
        "Menlo",
        "Comic Sans MS",
        "Impact",
        "Palatino",
        "Garamond",
        "Symbol",
        "Wingdings",
        "MS Gothic",
        "SimSun",
        "Nimbus Sans",
        "Ubuntu",
        "Cantarell",
        "No Such Font",
        "arial narrow",
        "ui-monospace",
    ];
    let texts = "aé€жΩאعहিகక൧กလភ한あ漢字𠀀😀☀→∑♥\u{e000}\u{10ffff}ꙮ𝕏ሀᏣᠠ";
    let languages = [
        None,
        Some("ja"),
        Some("zh-CN"),
        Some("zh-TW"),
        Some("ko"),
        Some("ar"),
        Some("de"),
        Some("und"),
        Some("xx"),
    ];

    let mut wishes: Vec<Wish> = Vec::new();
    let mut names: Vec<[&str; 1]> = general.iter().chain(&common).map(|name| [*name]).collect();
    names.extend(
        families
            .iter()
            .step_by(families.len() / 300 + 1)
            .map(|name| [*name]),
    );
    for name in &names {
        wishes.push(Wish {
            families: name,
            ..Wish::default()
        });
    }
    for name in &names[..3] {
        for language in languages {
            wishes.push(Wish {
                families: name,
                language,
                ..Wish::default()
            });
            for character in texts.chars() {
                wishes.push(Wish {
                    families: name,
                    language,
                    character: Some(character),
                    color: false,
                });
            }
        }
    }
    for character in texts.chars() {
        wishes.push(Wish {
            families: &["sans-serif"],
            character: Some(character),
            color: true,
            language: None,
        });
    }

    let (next, differences) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, usize::from) {
            scope.spawn(|| {
                while let Some(wish) = wishes.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let mut pattern = wish
                        .families
                        .join(",")
                        .replace('-', "\\-")
                        .replace(':', "\\:");
                    if let Some(character) = wish.character {
                        pattern += &format!(":charset={:x}:scalable=true", character as u32);
                    }
                    if wish.color {
                        pattern += ":color=true";
                    }
                    if let Some(language) = wish.language {
                        pattern += &format!(":lang={language}");
                    }
                    let format = "--format=%{file}\t%{index}";
                    let their = ask("fc-match", &[format, &pattern]).unwrap_or_default();
                    let our = installed.best(*wish);
                    let our =
                        our.map(|font| format!("{}\t{}", font.path(), font.integer(Name::INDEX)));
                    let our = our.unwrap_or_default();
                    if our != their {
                        differences
                            .lock()
                            .unwrap()
                            .push(format!("{pattern}: {our} instead of {their}"));
                    }
                }
            });
        }
    });
    let differences = differences.into_inner().unwrap();
    let (count, all) = (differences.len(), wishes.len());
    assert!(
        differences.is_empty(),
        "{count} of {all} differ\n{}",
        differences.join("\n")
    );

    // In the order in which the browser's own text tries them.
    for name in ["system-ui,sans-serif", "monospace", "serif"] {
        let families: Vec<_> = name.split(',').collect();
        let their = ask(
            "fc-match",
            &[
                "-s",
                "--format=%{file}\t%{index}\n",
                &name.replace('-', "\\-"),
            ],
        );
        let their = their.unwrap_or_default();
        let our = installed.all(Wish {
            families: &families,
            ..Wish::default()
        });
        let our: Vec<_> = our
            .iter()
            .map(|font| format!("{}\t{}", font.path(), font.integer(Name::INDEX)))
            .collect();
        let their: Vec<_> = their.lines().collect();
        let first = our
            .iter()
            .zip(&their)
            .take_while(|(our, their)| our == *their)
            .count();
        let rest = |list: &[_]| format!("{:#?}", &list[first.min(list.len())..]);
        let their: Vec<_> = their.into_iter().map(str::to_owned).collect();
        assert!(
            our == their,
            "{name}: {} instead of {}",
            rest(&our),
            rest(&their)
        );
    }
}

#[test]
fn replacements() {
    let settings = r#"<fontconfig>
        <match target="pattern"><edit name="family" mode="prepend_first" binding="strong">
            <string>Everywhere</string>
        </edit></match>
        <alias binding="same"><family>Arial</family><accept>
            <family>Not There</family><family>Liberation  Sans</family>
        </accept></alias>
        <alias><family>Verdana</family><accept><family>Liberation Sans</family></accept></alias>
    </fontconfig>"#;
    let mut config = Config::default();
    config.read_text(settings, "".as_ref(), 0).unwrap();
    let font = |name| {
        let mut font = Pattern::default();
        font.add(Name::FAMILY, Value::text(name));
        font
    };
    let installed = Installed {
        config,
        fonts: vec![font("Everywhere"), font("Liberation Sans")],
    };
    assert_eq!(installed.replacement("arial"), Some("Liberation Sans"));
    assert_eq!(installed.replacement("Verdana"), None);
    assert_eq!(installed.replacement("Unknown"), None);
}

/// From version 2.18, Fontconfig prefers fonts of the general family that is wanted.
#[test]
fn general_families() {
    let settings = r#"<fontconfig>
        <alias><family>Nastaliq</family><default><family>cursive</family></default></alias>
        <alias><family>serif</family><prefer><family>Tinos</family></prefer></alias>
        <match target="pattern">
            <test name="family" compare="contains"><string>mono</string></test>
            <test qual="all" name="genericfamily" compare="contains">
                <const xsi:nil="true"/>
            </test>
            <edit name="genericfamily" mode="append"><const>monospace</const></edit>
        </match>
    </fontconfig>"#;
    let mut config = Config::default();
    config.read_text(settings, "".as_ref(), 0).unwrap();
    let font = |name, known| {
        let mut font = Pattern::default();
        font.add(Name::FAMILY, Value::text(name));
        font.add(Name::GENERIC, Value::Integer(known));
        config.add_generics(&mut font);
        let generics = font.get(Name::GENERIC).iter();
        generics.map(|(value, _)| value.clone()).collect::<Vec<_>>()
    };
    assert_eq!(font("Nastaliq", 0), [Value::Integer(4)]);
    assert_eq!(font("Tinos", 2), [Value::Integer(2), Value::Integer(1)]);
    assert_eq!(font("Other", 0), [Value::Integer(0)]);

    let wanted = |known: Option<i32>| {
        let mut wanted = Pattern::default();
        wanted.add(Name::FAMILY, Value::text("mono"));
        if let Some(known) = known {
            wanted.add(Name::GENERIC, Value::Integer(known));
        }
        rules::apply(&config.wanted, &mut wanted, config.names.count());
        wanted.first(Name::GENERIC).cloned()
    };
    assert_eq!(wanted(None), Some(Value::Integer(3)));
    assert_eq!(wanted(Some(1)), Some(Value::Integer(1)));
}
