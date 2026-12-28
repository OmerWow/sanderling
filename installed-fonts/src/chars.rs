//! Sets of characters.

/// The characters that a font has. Most fonts have few, and close together.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Chars {
    /// The upper bits of 256 characters, and which of them there are. Sorted, none is empty.
    pages: Vec<(u16, Page)>,
}

pub type Page = [u64; 4];

impl Chars {
    pub fn from_pages(mut pages: Vec<(u16, Page)>) -> Self {
        pages.retain(|(_, page)| *page != [0; 4]);
        pages.sort_unstable_by_key(|(number, _)| *number);
        Self { pages }
    }

    pub fn pages(&self) -> &[(u16, Page)] {
        &self.pages
    }

    fn page(&self, number: u16) -> Option<&Page> {
        let index = self
            .pages
            .binary_search_by_key(&number, |(number, _)| *number)
            .ok()?;
        Some(&self.pages[index].1)
    }

    /// Fastest if characters come in order.
    pub fn insert(&mut self, character: u32) {
        let Ok(number) = u16::try_from(character >> 8) else {
            return;
        };
        let index = match self.pages.last() {
            Some((last, _)) if *last == number => self.pages.len() - 1,
            _ => match self
                .pages
                .binary_search_by_key(&number, |(number, _)| *number)
            {
                Ok(index) => index,
                Err(index) => {
                    self.pages.insert(index, (number, [0; 4]));
                    index
                }
            },
        };
        self.pages[index].1[(character >> 6 & 3) as usize] |= 1 << (character & 63);
    }

    pub fn contains(&self, character: u32) -> bool {
        u16::try_from(character >> 8)
            .ok()
            .and_then(|number| self.page(number))
            .is_some_and(|page| page[(character >> 6 & 3) as usize] >> (character & 63) & 1 != 0)
    }

    /// How many of these characters `other` does not have.
    pub fn missing_in(&self, other: &Chars) -> usize {
        self.pages.iter().map(|page| missing(page, other)).sum()
    }

    pub fn is_subset(&self, other: &Chars) -> bool {
        self.pages.iter().all(|page| missing(page, other) == 0)
    }

    pub fn union(&self, other: &Chars) -> Chars {
        let mut all = self.clone();
        all.add(other);
        all
    }

    /// Returns whether there are more now.
    pub fn add(&mut self, other: &Chars) -> bool {
        if other.is_subset(self) {
            return false;
        }
        for (number, more) in &other.pages {
            match self
                .pages
                .binary_search_by_key(number, |(number, _)| *number)
            {
                Ok(index) => {
                    for (bits, more) in self.pages[index].1.iter_mut().zip(more) {
                        *bits |= more;
                    }
                }
                Err(index) => self.pages.insert(index, (*number, *more)),
            }
        }
        true
    }

    pub fn without(&self, other: &Chars) -> Chars {
        let left = self.pages.iter().map(|(number, page)| {
            let other = other.page(*number).copied().unwrap_or_default();
            (
                *number,
                std::array::from_fn(|index| page[index] & !other[index]),
            )
        });
        Chars::from_pages(left.collect())
    }
}

fn missing((number, page): &(u16, Page), other: &Chars) -> usize {
    let other = other.page(*number).copied().unwrap_or_default();
    page.iter()
        .zip(other)
        .map(|(page, other)| (page & !other).count_ones() as usize)
        .sum()
}

impl FromIterator<u32> for Chars {
    fn from_iter<I: IntoIterator<Item = u32>>(characters: I) -> Self {
        let mut chars = Self::default();
        for character in characters {
            chars.insert(character);
        }
        chars
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets() {
        let mut few: Chars = [0x41, 0x1f600, 0x42].into_iter().collect();
        let more: Chars = (0x40..0x500).collect();
        assert!(few.contains(0x1f600) && !few.contains(0x43) && !few.contains(u32::MAX));
        assert_eq!(few.missing_in(&more), 1);
        assert_eq!(more.missing_in(&few), 0x4c0 - 2);
        assert_eq!(few.without(&more), [0x1f600].into_iter().collect());
        assert!(few.add(&more) && !few.add(&more));
        assert!(more.is_subset(&few) && !few.is_subset(&more));
    }
}
