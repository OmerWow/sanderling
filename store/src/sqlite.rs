//! Reads tables from SQLite files: those of Sanderling's first versions, and of other browsers for
//! the import. It never writes, takes no locks, and works while another program has the file open.
//!
//! The format is described at <https://sqlite.org/fileformat2.html>. There is no SQL here: a table
//! is read from start to end, or a row is found by its number. What is in the file is not trusted.
//! Damaged files give errors, or too few rows, but never a panic or a loop without end.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::{fmt, io};

/// How many pages are kept in memory.
const CACHED_PAGES: usize = 512;
/// No sound tree is deeper.
const DEEPEST: usize = 40;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// This is not an SQLite file, or it is damaged.
    Damaged(&'static str),
    /// It has no such table or column.
    Missing(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(to, "{error}"),
            Self::Damaged(what) => write!(to, "the SQLite file is damaged: {what}"),
            Self::Missing(name) => write!(to, "the SQLite file has no {name}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            ErrorKind::UnexpectedEof => Self::Damaged("it is too short"),
            _ => Self::Io(error),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Integer(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

#[derive(Clone, Copy)]
enum Encoding {
    Utf8,
    Utf16Le,
    Utf16Be,
}

pub struct Database {
    file: File,
    page_size: usize,
    /// How much of a page is used. The rest is for extensions of SQLite.
    usable: usize,
    pages: u32,
    encoding: Encoding,
    /// The file next to it with pages that are newer, or that undo a change that was cut short.
    other: Option<File>,
    /// Where in that file a page is.
    in_other: HashMap<u32, u64>,
    cache: RefCell<HashMap<u32, Rc<[u8]>>>,
}

fn read_at(mut file: &File, place: u64, bytes: &mut [u8]) -> io::Result<()> {
    file.seek(SeekFrom::Start(place))?;
    file.read_exact(bytes)
}

fn u16_at(bytes: &[u8], place: usize) -> Result<usize> {
    let bytes = bytes.get(place..place + 2);
    let bytes = bytes.ok_or(Error::Damaged("a page is too short"))?;
    Ok(u16::from_be_bytes([bytes[0], bytes[1]]).into())
}

fn u32_at(bytes: &[u8], place: usize) -> Result<u32> {
    let bytes = bytes.get(place..place + 4);
    let bytes = bytes.ok_or(Error::Damaged("a page is too short"))?;
    Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// Reads a number of one to nine bytes and moves on.
fn varint(bytes: &[u8], place: &mut usize) -> Result<u64> {
    let mut number = 0_u64;
    for count in 0..9 {
        let byte = bytes
            .get(*place)
            .ok_or(Error::Damaged("a row is cut off"))?;
        *place += 1;
        if count == 8 {
            return Ok(number << 8 | u64::from(*byte));
        }
        number = number << 7 | u64::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            break;
        }
    }
    Ok(number)
}

/// The name of a file that SQLite puts next to a database, such as `history.sqlite3-wal`.
fn next_to(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

/// The database and what SQLite may have left next to it.
pub fn files_of(path: &Path) -> [PathBuf; 4] {
    [
        path.to_owned(),
        next_to(path, "-wal"),
        next_to(path, "-shm"),
        next_to(path, "-journal"),
    ]
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        let mut head = [0; 100];
        read_at(&file, 0, &mut head)?;
        if !head.starts_with(b"SQLite format 3\0") {
            return Err(Error::Damaged("it is something else"));
        }
        let page_size = match u16_at(&head, 16)? {
            1 => 65536,
            size if size >= 512 && size.is_power_of_two() => size,
            _ => return Err(Error::Damaged("the size of a page")),
        };
        let mut database = Self {
            page_size,
            usable: page_size - usize::from(head[20]),
            pages: u32::try_from(file.metadata()?.len() / page_size as u64).unwrap_or(u32::MAX),
            encoding: Encoding::Utf8,
            file,
            other: None,
            in_other: HashMap::new(),
            cache: RefCell::default(),
        };
        if database.usable < 480 {
            return Err(Error::Damaged("the size of a page"));
        }
        let uses_wal = head[19] == 2;
        let other = next_to(path, if uses_wal { "-wal" } else { "-journal" });
        if let Ok(other) = File::open(other) {
            // At its end is what was not finished, so errors are expected.
            let _ = if uses_wal {
                database.look_through_wal(&other)
            } else {
                database.look_through_journal(&other)
            };
            database.other = Some(other);
        }
        // The first page can be in the other file too.
        let first = database.page(1)?;
        database.encoding = match u32_at(&first, 56)? {
            2 => Encoding::Utf16Le,
            3 => Encoding::Utf16Be,
            _ => Encoding::Utf8,
        };
        Ok(database)
    }

    /// Finds the newest committed pages in a write-ahead log.
    fn look_through_wal(&mut self, wal: &File) -> Result<()> {
        let mut head = [0; 32];
        read_at(wal, 0, &mut head)?;
        let magic = u32_at(&head, 0)?;
        if magic & !1 != 0x377f_0682 || u32_at(&head, 8)? as usize != self.page_size {
            return Ok(());
        }
        let is_big_endian = magic & 1 == 1;
        let add = |sums: &mut (u32, u32), bytes: &[u8]| {
            for pair in bytes.chunks_exact(8) {
                let word = |at: usize| {
                    let bytes = [pair[at], pair[at + 1], pair[at + 2], pair[at + 3]];
                    if is_big_endian {
                        u32::from_be_bytes(bytes)
                    } else {
                        u32::from_le_bytes(bytes)
                    }
                };
                sums.0 = sums.0.wrapping_add(word(0)).wrapping_add(sums.1);
                sums.1 = sums.1.wrapping_add(word(4)).wrapping_add(sums.0);
            }
        };
        let mut sums = (0, 0);
        add(&mut sums, &head[..24]);
        if sums != (u32_at(&head, 24)?, u32_at(&head, 28)?) {
            return Ok(());
        }
        let mut place = 32;
        let mut frame = vec![0; 24 + self.page_size];
        // Pages of a change count once all of the change is there.
        let mut waiting = Vec::new();
        loop {
            read_at(wal, place, &mut frame)?;
            if frame[8..16] != head[16..24] {
                return Ok(());
            }
            add(&mut sums, &frame[..8]);
            add(&mut sums, &frame[24..]);
            if sums != (u32_at(&frame, 16)?, u32_at(&frame, 20)?) {
                return Ok(());
            }
            waiting.push((u32_at(&frame, 0)?, place + 24));
            let pages = u32_at(&frame, 4)?;
            if pages != 0 {
                self.in_other.extend(waiting.drain(..));
                self.pages = pages;
            }
            place += frame.len() as u64;
        }
    }

    /// Finds the pages as they were before a change that was cut short.
    fn look_through_journal(&mut self, journal: &File) -> Result<()> {
        let mut place = 0;
        loop {
            let mut head = [0; 28];
            read_at(journal, place, &mut head)?;
            let sector = u64::from(u32_at(&head, 20)?);
            if head[..8] != [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7]
                || u32_at(&head, 24)? as usize != self.page_size
                || !(32..=65536).contains(&sector)
            {
                return Ok(());
            }
            let count = u32_at(&head, 8)?;
            let nonce = u32_at(&head, 12)?;
            if place == 0 {
                self.pages = u32_at(&head, 16)?;
            }
            place += sector;
            let mut record = vec![0; self.page_size + 8];
            for _ in 0..count {
                read_at(journal, place, &mut record)?;
                let page = &record[4..4 + self.page_size];
                let picked = (1..).map_while(|step| self.page_size.checked_sub(200 * step));
                let sum = picked
                    .filter(|at| *at > 0)
                    .fold(nonce, |sum, at| sum.wrapping_add(page[at].into()));
                if sum != u32_at(&record, 4 + self.page_size)? {
                    return Ok(());
                }
                self.in_other
                    .entry(u32_at(&record, 0)?)
                    .or_insert(place + 4);
                place += record.len() as u64;
            }
            place = place.next_multiple_of(sector);
        }
    }

    fn page(&self, number: u32) -> Result<Rc<[u8]>> {
        if let Some(page) = self.cache.borrow().get(&number) {
            return Ok(page.clone());
        }
        if number == 0 || number > self.pages {
            return Err(Error::Damaged("a page is missing"));
        }
        let mut page = vec![0; self.page_size];
        match (&self.other, self.in_other.get(&number)) {
            (Some(other), Some(place)) => read_at(other, *place, &mut page)?,
            _ => {
                let place = u64::from(number - 1) * self.page_size as u64;
                read_at(&self.file, place, &mut page)?;
            }
        }
        let page: Rc<[u8]> = page.into();
        let mut cache = self.cache.borrow_mut();
        if cache.len() >= CACHED_PAGES {
            cache.clear();
        }
        cache.insert(number, page.clone());
        Ok(page)
    }

    fn text(&self, bytes: &[u8]) -> String {
        let wide = |join: fn([u8; 2]) -> u16| {
            let units: Vec<_> = bytes
                .chunks_exact(2)
                .map(|pair| join([pair[0], pair[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        };
        match self.encoding {
            Encoding::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
            Encoding::Utf16Le => wide(u16::from_le_bytes),
            Encoding::Utf16Be => wide(u16::from_be_bytes),
        }
    }

    /// Finds a table with these columns. Rows have their values in the same order.
    pub fn table(&self, name: &str, columns: &[&str]) -> Result<Table<'_>> {
        // The list of tables is a table too: type, name, tbl_name, rootpage, sql.
        let list = Table {
            database: self,
            root: 1,
            has_row_ids: true,
            places: (0..5).collect(),
            row_id_column: None,
        };
        let mut found = None;
        list.each(|row| {
            if row.text(0)? == "table" && row.text(1)?.eq_ignore_ascii_case(name) {
                found = Some((row.integer(3)?, row.text(4)?));
            }
            Ok(())
        })?;
        let (root, sql) = found.ok_or_else(|| Error::Missing(format!("table {name}")))?;
        let made = Definition::read(&sql);
        let places = columns.iter().map(|column| {
            let is_it = |other: &String| other.eq_ignore_ascii_case(column);
            let place = made.stored.iter().position(is_it);
            place.ok_or_else(|| Error::Missing(format!("column {column} in {name}")))
        });
        let places = places.collect::<Result<Vec<_>>>()?;
        Ok(Table {
            database: self,
            root: u32::try_from(root).map_err(|_| Error::Damaged("the place of a table"))?,
            has_row_ids: !made.is_without_row_ids,
            row_id_column: made
                .row_id_column
                .and_then(|id| places.iter().position(|place| *place == id)),
            places,
        })
    }
}

/// What `CREATE TABLE` says about the columns.
struct Definition {
    /// The names, in the order in which the values are stored.
    stored: Vec<String>,
    /// The column that is the number of the row and is not stored with the others.
    row_id_column: Option<usize>,
    is_without_row_ids: bool,
}

/// The words of a statement, without comments. Names lose their quotes. The second value is
/// whether they had some, so that no name is taken for a word of the language.
fn words(sql: &str) -> Vec<(String, bool)> {
    let mut words = Vec::new();
    let mut rest = sql.chars().peekable();
    while let Some(next) = rest.next() {
        match next {
            '-' if rest.peek() == Some(&'-') => {
                rest.by_ref().find(|next| *next == '\n');
            }
            '/' if rest.peek() == Some(&'*') => {
                rest.next();
                let mut before = ' ';
                rest.by_ref()
                    .find(|next| std::mem::replace(&mut before, *next) == '*' && *next == '/');
            }
            '"' | '\'' | '`' | '[' => {
                let end = if next == '[' { ']' } else { next };
                let mut word = String::new();
                while let Some(next) = rest.next() {
                    if next == end {
                        // Twice stands for itself.
                        if end == ']' || rest.peek() != Some(&end) {
                            break;
                        }
                        rest.next();
                    }
                    word.push(next);
                }
                words.push((word, true));
            }
            next if next.is_alphanumeric() || next == '_' => {
                let mut word = String::from(next);
                while let Some(next) =
                    rest.next_if(|next| next.is_alphanumeric() || matches!(next, '_' | '$'))
                {
                    word.push(next);
                }
                words.push((word, false));
            }
            next if next.is_whitespace() => {}
            next => words.push((next.into(), false)),
        }
    }
    words
}

impl Definition {
    fn read(sql: &str) -> Self {
        let words = words(sql);
        let is = |(word, is_quoted): &(String, bool), wanted: &str| {
            !is_quoted && word.eq_ignore_ascii_case(wanted)
        };
        let mut depth = 0;
        // One for each column or rule about the table.
        let mut parts: Vec<&[(String, bool)]> = Vec::new();
        let mut started = 0;
        let mut end = words.len();
        for (place, word) in words.iter().enumerate() {
            if is(word, "(") {
                depth += 1;
                if depth == 1 {
                    started = place + 1;
                }
            } else if is(word, ")") {
                depth -= 1;
                if depth == 0 {
                    parts.push(&words[started..place]);
                    end = place;
                    break;
                }
            } else if is(word, ",") && depth == 1 {
                parts.push(&words[started..place]);
                started = place + 1;
            }
        }
        let is_without_row_ids = words[end..]
            .windows(2)
            .any(|pair| is(&pair[0], "without") && is(&pair[1], "rowid"));
        let mut columns = Vec::new();
        let mut key = Vec::new();
        // The columns whose kind is `INTEGER` and nothing else.
        let mut whole = Vec::new();
        for part in parts {
            let Some(first) = part.first() else { continue };
            let key_at = part
                .windows(2)
                .position(|pair| is(&pair[0], "primary") && is(&pair[1], "key"));
            let rules = ["constraint", "primary", "unique", "check", "foreign"];
            if !rules.iter().any(|rule| is(first, rule)) {
                let after = [
                    "constraint",
                    "primary",
                    "not",
                    "null",
                    "unique",
                    "check",
                    "default",
                    "collate",
                    "references",
                    "generated",
                    "as",
                ];
                let is_whole = part.get(1).is_some_and(|kind| is(kind, "integer"))
                    && part
                        .get(2)
                        .is_none_or(|next| after.iter().any(|word| is(next, word)));
                if is_whole {
                    whole.push(first.0.clone());
                }
                if key_at.is_some() {
                    key.push(first.0.clone());
                }
                columns.push(first.0.clone());
            } else if let Some(at) = key_at {
                let names = part[at + 2..].iter().take_while(|word| !is(word, ")"));
                let names = names.filter(|word| {
                    !["(", ",", "asc", "desc"]
                        .iter()
                        .any(|other| is(word, other))
                });
                key.extend(names.map(|(word, _)| word.clone()));
            }
        }
        let same = |one: &str, other: &str| one.eq_ignore_ascii_case(other);
        let row_id_column = match &key[..] {
            [key] if whole.iter().any(|name| same(name, key)) => {
                columns.iter().position(|name| same(name, key))
            }
            _ => None,
        };
        if is_without_row_ids {
            // The key comes first.
            let mut stored: Vec<String> = Vec::new();
            for name in key.into_iter().chain(columns) {
                if !stored.iter().any(|other| same(other, &name)) {
                    stored.push(name);
                }
            }
            return Self {
                stored,
                row_id_column: None,
                is_without_row_ids,
            };
        }
        Self {
            stored: columns,
            row_id_column,
            is_without_row_ids,
        }
    }
}

pub struct Table<'a> {
    database: &'a Database,
    root: u32,
    has_row_ids: bool,
    /// Where the wanted columns are in a row.
    places: Vec<usize>,
    /// Which of the wanted columns is the number of the row.
    row_id_column: Option<usize>,
}

struct Page {
    bytes: Rc<[u8]>,
    /// The first page has the head of the file before its own.
    head: usize,
    kind: u8,
    cells: usize,
}

const TABLE_BRANCH: u8 = 5;
const TABLE_LEAF: u8 = 13;
const INDEX_BRANCH: u8 = 2;
const INDEX_LEAF: u8 = 10;

impl Page {
    fn read(database: &Database, number: u32) -> Result<Self> {
        let bytes = database.page(number)?;
        let head = if number == 1 { 100 } else { 0 };
        Ok(Self {
            head,
            kind: bytes[head],
            cells: u16_at(&bytes, head + 3)?,
            bytes,
        })
    }

    fn is_branch(&self) -> bool {
        matches!(self.kind, TABLE_BRANCH | INDEX_BRANCH)
    }

    fn cell(&self, number: usize) -> Result<usize> {
        let list = self.head + if self.is_branch() { 12 } else { 8 };
        u16_at(&self.bytes, list + 2 * number)
    }

    /// The page below that has what comes before a cell. After the last cell there is one more.
    fn below(&self, number: usize) -> Result<u32> {
        let place = if number == self.cells {
            self.head + 8
        } else {
            self.cell(number)?
        };
        u32_at(&self.bytes, place)
    }
}

impl<'a> Table<'a> {
    fn check(&self, page: &Page) -> Result<()> {
        let is_right = match page.kind {
            TABLE_BRANCH | TABLE_LEAF => self.has_row_ids,
            INDEX_BRANCH | INDEX_LEAF => !self.has_row_ids,
            _ => false,
        };
        if is_right {
            Ok(())
        } else {
            Err(Error::Damaged("a page is of the wrong kind"))
        }
    }

    /// Reads all rows. Their order is that of their numbers, or of their keys.
    pub fn each(&self, mut read: impl FnMut(&Row) -> Result<()>) -> Result<()> {
        // Pages that point to each other would go on for ever.
        let mut left = self.database.pages;
        let mut above = vec![(Page::read(self.database, self.root)?, 0)];
        self.check(&above[0].0)?;
        while let Some((page, next)) = above.last_mut() {
            let number = *next;
            *next += 1;
            if !page.is_branch() {
                for cell in 0..page.cells {
                    read(&self.row(page, cell)?)?;
                }
                above.pop();
                continue;
            }
            // In a tree of keys, the branches have rows too.
            if number > 0 && number <= page.cells && page.kind == INDEX_BRANCH {
                read(&self.row(page, number - 1)?)?;
            }
            if number > page.cells {
                above.pop();
                continue;
            }
            let below = Page::read(self.database, page.below(number)?)?;
            self.check(&below)?;
            left = left.saturating_sub(1);
            if left == 0 || above.len() >= DEEPEST {
                return Err(Error::Damaged("its pages go in circles"));
            }
            above.push((below, 0));
        }
        Ok(())
    }

    /// Finds the row with this number.
    pub fn find(&self, id: i64) -> Result<Option<Row<'a>>> {
        let mut page = Page::read(self.database, self.root)?;
        for _ in 0..DEEPEST {
            self.check(&page)?;
            if !self.has_row_ids {
                return Err(Error::Missing("numbers of rows".into()));
            }
            // The first cell with this number or a higher one.
            let (mut low, mut high) = (0, page.cells);
            while low < high {
                let middle = (low + high) / 2;
                let mut place = page.cell(middle)?;
                if page.is_branch() {
                    place += 4;
                } else {
                    varint(&page.bytes, &mut place)?;
                }
                if (varint(&page.bytes, &mut place)? as i64) < id {
                    low = middle + 1;
                } else {
                    high = middle;
                }
            }
            if !page.is_branch() {
                if low == page.cells {
                    return Ok(None);
                }
                let row = self.row(&page, low)?;
                return Ok(Some(row).filter(|row| row.id == id));
            }
            page = Page::read(self.database, page.below(low)?)?;
        }
        Err(Error::Damaged("its pages go in circles"))
    }

    fn row(&self, page: &Page, cell: usize) -> Result<Row<'a>> {
        let mut place = page.cell(cell)?;
        if page.kind == INDEX_BRANCH {
            place += 4;
        }
        let length = varint(&page.bytes, &mut place)?;
        let usable = self.database.usable;
        // A chain of pages that goes in a circle would fill the memory.
        if length > self.database.pages as u64 * usable as u64 {
            return Err(Error::Damaged("a row is too long"));
        }
        let length = length as usize;
        let id = if self.has_row_ids {
            varint(&page.bytes, &mut place)? as i64
        } else {
            0
        };
        let most = if self.has_row_ids {
            usable - 35
        } else {
            (usable - 12) * 64 / 255 - 23
        };
        let here = if length <= most {
            length
        } else {
            let least = (usable - 12) * 32 / 255 - 23;
            let fitting = least + (length - least) % (usable - 4);
            if fitting <= most { fitting } else { least }
        };
        let bytes = page.bytes.get(place..place + here);
        let bytes = bytes.ok_or(Error::Damaged("a row is cut off"))?.to_vec();
        let next = if here < length {
            u32_at(&page.bytes, place + here)?
        } else {
            0
        };
        let mut row = Row {
            database: self.database,
            id,
            length,
            bytes: RefCell::new(bytes),
            next: Cell::new(next),
            values: Vec::with_capacity(self.places.len()),
            row_id_column: self.row_id_column,
        };
        row.find_values(&self.places)?;
        Ok(row)
    }
}

/// Values are only read when they are asked for, as large ones are spread over many pages.
pub struct Row<'a> {
    database: &'a Database,
    pub id: i64,
    length: usize,
    /// As much of it as has been read.
    bytes: RefCell<Vec<u8>>,
    /// The page with the next part, or 0.
    next: Cell<u32>,
    /// The kind of each wanted value and where it starts.
    values: Vec<(u64, usize)>,
    row_id_column: Option<usize>,
}

fn size_of(kind: u64) -> usize {
    match kind {
        0..=4 => kind as usize,
        5 => 6,
        6 | 7 => 8,
        8..=11 => 0,
        _ => usize::try_from((kind - 12) / 2).unwrap_or(usize::MAX),
    }
}

impl Row<'_> {
    /// Reads on until there are this many bytes.
    fn read_to(&self, end: usize) -> Result<()> {
        if end > self.length {
            return Err(Error::Damaged("a value is cut off"));
        }
        let mut bytes = self.bytes.borrow_mut();
        while bytes.len() < end {
            let page = self.database.page(self.next.get())?;
            let part = (self.length - bytes.len()).min(self.database.usable - 4);
            bytes.extend_from_slice(&page[4..4 + part]);
            self.next.set(u32_at(&page, 0)?);
        }
        Ok(())
    }

    fn find_values(&mut self, places: &[usize]) -> Result<()> {
        self.read_to(self.length.min(9))?;
        let mut place = 0;
        let head = varint(&self.bytes.borrow(), &mut place)?;
        let head = usize::try_from(head).unwrap_or(usize::MAX);
        self.read_to(head)?;
        let mut kinds = Vec::new();
        let mut start = head;
        while place < head {
            let kind = varint(&self.bytes.borrow()[..head], &mut place)?;
            kinds.push((kind, start));
            start = start.saturating_add(size_of(kind));
        }
        for wanted in places {
            // Rows from before a column was added do not have it.
            let value = kinds.get(*wanted).copied();
            self.values.push(value.unwrap_or((0, head)));
        }
        Ok(())
    }

    /// How many bytes a text or blob has in the file.
    pub fn size(&self, column: usize) -> usize {
        match self.values[column].0 {
            kind @ 12.. => size_of(kind),
            _ => 0,
        }
    }

    pub fn value(&self, column: usize) -> Result<Value> {
        let (kind, start) = self.values[column];
        if kind == 0 && self.row_id_column == Some(column) {
            return Ok(Value::Integer(self.id));
        }
        let end = start.saturating_add(size_of(kind));
        self.read_to(end)?;
        let bytes = self.bytes.borrow();
        let bytes = &bytes[start..end];
        Ok(match kind {
            0 => Value::Null,
            1..=6 => {
                let first = if bytes[0] & 0x80 == 0 { 0 } else { -1 };
                let add = |number: i64, byte: &u8| number << 8 | i64::from(*byte);
                Value::Integer(bytes.iter().fold(first, add))
            }
            7 => Value::Real(f64::from_be_bytes(bytes.try_into().unwrap_or_default())),
            8 => Value::Integer(0),
            9 => Value::Integer(1),
            10 | 11 => return Err(Error::Damaged("a value of an unknown kind")),
            _ if kind % 2 == 0 => Value::Blob(bytes.to_vec()),
            _ => Value::Text(self.database.text(bytes)),
        })
    }

    /// The bytes of a text or blob as they are in the file. Empty for anything else.
    pub fn raw(&self, column: usize) -> Result<Vec<u8>> {
        let (kind, start) = self.values[column];
        let end = start.saturating_add(size_of(kind));
        if kind < 12 {
            return Ok(Vec::new());
        }
        self.read_to(end)?;
        Ok(self.bytes.borrow()[start..end].to_vec())
    }

    /// 0 if there is none.
    pub fn integer(&self, column: usize) -> Result<i64> {
        Ok(match self.value(column)? {
            Value::Integer(number) => number,
            Value::Real(number) => number as i64,
            // Tables can say that a column holds numbers, and hold texts.
            Value::Text(text) => text.trim().parse().unwrap_or(0),
            Value::Null | Value::Blob(_) => 0,
        })
    }

    /// 0 if there is none.
    pub fn real(&self, column: usize) -> Result<f64> {
        Ok(match self.value(column)? {
            Value::Real(number) => number,
            Value::Integer(number) => number as f64,
            _ => 0.0,
        })
    }

    /// Empty if there is none.
    pub fn text(&self, column: usize) -> Result<String> {
        Ok(match self.value(column)? {
            Value::Text(text) => text,
            Value::Blob(bytes) => self.database.text(&bytes),
            Value::Integer(number) => number.to_string(),
            Value::Real(number) => number.to_string(),
            Value::Null => String::new(),
        })
    }

    /// Empty if there is none.
    pub fn blob(&self, column: usize) -> Result<Vec<u8>> {
        Ok(match self.value(column)? {
            Value::Blob(bytes) => bytes,
            Value::Text(text) => text.into_bytes(),
            _ => Vec::new(),
        })
    }
}
