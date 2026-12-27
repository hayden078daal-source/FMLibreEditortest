//! The languages a person speaks, a player or a member of staff, and how well.
//!
//! A person keeps the language he grew up with as its row in the game's table of languages (255 for the one of the
//! nation he is from), and a list `(begin, end, capacity)` of pointers to a record of 16 bytes for each other he speaks:
//! a pointer to the language and how well he speaks it, 1 to 10. The game's page words 8 and up as "Fluent", 5 to 7 as
//! "Good" and less as "Basic" (docs/recon/fm27-people.md). It takes the records from a pool of its own and keeps the
//! list sorted by nothing; one of the editor's lies in a block of the game's heap.

use fmlibre_mem::is_user_pointer;
use serde::Serialize;

use crate::edit::Target;
use crate::own_memory::CAN_ALLOCATE;
use crate::profile::PersonLayout;
use crate::session::Session;
use crate::text::read_fm_string;
use crate::transfer::{MoveError, Patches, PointerList, removal_patches};

/// How well a language can be spoken: 1 to 10.
pub const MOST_LEVEL: u8 = 10;

/// The size of the record of a language someone speaks.
const LINK: usize = 16;

/// Where the record keeps how well it is spoken.
const LEVEL: u64 = 8;

/// The most languages one person is taken to speak besides his own.
const MOST_SPOKEN: u64 = 64;

/// The first of the table's rows that are no languages of people: Latin American, Brazilian, the two kinds of Chinese
/// and American English, which the game is played in.
const FOR_THE_GAME: usize = 121;

/// A language of the game's, by its row in the table of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Language {
    pub id: u8,
    pub name: String,
}

/// A language someone speaks, and how well; None for the one he grew up with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spoken {
    pub id: u8,
    pub name: String,
    pub level: Option<u8>,
}

/// How well someone spoke a language before and after a change; None where he did not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageSet {
    pub person: Target,
    pub language: Language,
    pub before: Option<u8>,
    pub after: Option<u8>,
}

/// The record of a language someone speaks: its place in his list, where it is, the language and how well.
struct Link {
    index: usize,
    at: u64,
    language: u64,
    level: u8,
}

impl Session {
    /// The languages people speak, by name. Empty where the layout does not place them.
    pub fn languages(&self) -> Vec<Language> {
        let mut languages: Vec<Language> = self
            .language_records()
            .unwrap_or_default()
            .iter()
            .enumerate()
            .filter_map(|(row, &at)| self.language_named(row, at))
            .collect();
        languages.sort_by(|a, b| a.name.cmp(&b.name));
        languages
    }

    /// The languages `person` speaks: his own first, then the others, the best spoken first.
    pub fn spoken_languages(&self, person: &Target) -> Result<Vec<Spoken>, MoveError> {
        self.spoken_of(person, &self.language_records().ok_or(MoveError::UnknownLanguage)?)
    }

    fn spoken_of(&self, person: &Target, records: &[u64]) -> Result<Vec<Spoken>, MoveError> {
        let l = self.person_layout()?;
        let named = |row: usize| records.get(row).and_then(|&at| self.language_named(row, at));
        let own = self.process.read_bytes(self.person_block(person)? + l.native_language, 1)?[0];
        let own = named(usize::from(own));
        let mut others: Vec<Spoken> = self
            .language_links(l, person)?
            .1
            .iter()
            .filter_map(|link| {
                let row = records.iter().position(|&at| at == link.language)?;
                let Language { id, name } = named(row)?;
                Some(Spoken { id, name, level: Some(link.level) })
            })
            .collect();
        others.sort_by_key(|spoken| std::cmp::Reverse(spoken.level));
        let own = own.map(|Language { id, name }| Spoken { id, name, level: None });
        Ok(own.into_iter().chain(others).collect())
    }

    /// Has `person` speak `language` as well as `level` says, 1 to 10, or no more for None. Written at once.
    pub fn set_language(&self, person: &Target, language: u8, level: Option<u8>) -> Result<LanguageSet, MoveError> {
        let records = self.language_records().ok_or(MoveError::UnknownLanguage)?;
        let mut blocks = Vec::new();
        self.language_change(person, &records, language, level, &mut blocks)
            .and_then(|(patches, done)| self.apply_patches(&patches.0).map(|()| done))
            .inspect_err(|_| self.give_back(&blocks))
    }

    /// The writes that have `person` speak the language at the row `language` of `records` as well as `level` says, and
    /// what they come to. The record of one he learns, and a longer list, go into `blocks` of the game's heap.
    fn language_change(
        &self,
        person: &Target,
        records: &[u64],
        language: u8,
        level: Option<u8>,
        blocks: &mut Vec<u64>,
    ) -> Result<(Patches, LanguageSet), MoveError> {
        if level.is_some_and(|level| !(1..=MOST_LEVEL).contains(&level)) {
            return Err(MoveError::UnknownLanguage);
        }
        let l = self.person_layout()?;
        let row = usize::from(language);
        let at = *records.get(row).ok_or(MoveError::UnknownLanguage)?;
        let language = self.language_named(row, at).ok_or(MoveError::UnknownLanguage)?;
        if self.process.read_bytes(self.person_block(person)? + l.native_language, 1)? == [language.id] {
            return Err(MoveError::NativeLanguage);
        }
        let (list, links) = self.language_links(l, person)?;
        let held = links.iter().find(|link| link.language == at);
        let before = held.map(|link| link.level);
        if before == level {
            return Err(MoveError::SameRelation);
        }
        let mut patches = Patches::default();
        match (held, level) {
            (Some(link), Some(level)) => patches.push(link.at + LEVEL, [link.level], [level]),
            // The record stays where it is, out of the list, as the game's own would be in its pool.
            (Some(link), None) => {
                removal_patches(&list, link.index, &list.elements(&self.process)?, &mut patches);
            }
            (None, Some(level)) => {
                if links.len() as u64 >= MOST_SPOKEN || !CAN_ALLOCATE {
                    return Err(MoveError::RelationsFull);
                }
                self.new_link(&list, at, level, &mut patches, blocks)?;
            }
            (None, None) => {}
        }
        Ok((patches, LanguageSet { person: *person, language, before, after: level }))
    }

    /// Puts back how well he spoke the language `done` changed, whatever the game made of it since.
    pub fn undo_language(&self, done: &LanguageSet) -> Result<(), MoveError> {
        match self.set_language(&done.person, done.language.id, done.before) {
            Ok(_) | Err(MoveError::SameRelation) => Ok(()),
            Err(err) => Err(err),
        }
    }

    /// The writes that put a record of the language at `at`, spoken as `level` says, at the end of `list`.
    fn new_link(
        &self,
        list: &PointerList,
        at: u64,
        level: u8,
        patches: &mut Patches,
        blocks: &mut Vec<u64>,
    ) -> Result<(), MoveError> {
        let made = self.heap_block(LINK)?;
        blocks.push(made);
        let mut bytes = [0u8; LINK];
        bytes[..8].copy_from_slice(&at.to_le_bytes());
        bytes[LEVEL as usize] = level;
        self.process.write_bytes(made, &bytes)?;
        let elements = list.elements(&self.process)?;
        self.insert_in_list(list, &elements, elements.len(), made, patches, blocks)
    }

    /// The list of languages `person` speaks besides his own, and its records.
    fn language_links(&self, l: &PersonLayout, person: &Target) -> Result<(PointerList, Vec<Link>), MoveError> {
        let header = self.person_block(person)? + l.languages;
        let list = PointerList::read_or_empty(&self.process, header)?.ok_or(MoveError::NoPeople)?;
        if list.len() > MOST_SPOKEN {
            return Err(MoveError::NoPeople);
        }
        let mut links = Vec::new();
        for (index, at) in list.elements(&self.process)?.into_iter().enumerate() {
            let bytes = self.process.read_bytes(at, LINK)?;
            let language = u64::from_le_bytes(bytes[..8].try_into().expect("8 bytes"));
            links.push(Link { index, at, language, level: bytes[LEVEL as usize] });
        }
        Ok((list, links))
    }

    /// Where the game's languages are, by row; None where the layout does not place them.
    fn language_records(&self) -> Option<Vec<u64>> {
        self.layout.person.as_ref()?;
        self.table("LANGUAGE")
    }

    /// The language at `row`, whose record is at `at`; None for a row without one, or one that is no language of people.
    fn language_named(&self, row: usize, at: u64) -> Option<Language> {
        let name_at = self.layout.person.as_ref()?.language_name;
        if row >= FOR_THE_GAME || !is_user_pointer(at) {
            return None;
        }
        let name = read_fm_string(&self.process, self.process.read_u64(at + name_at).ok()?)?;
        Some(Language { id: u8::try_from(row).ok()?, name })
    }

    /// What the game keeps of every person, where the layout places it.
    pub(crate) fn person_layout(&self) -> Result<&PersonLayout, MoveError> {
        self.layout.person.as_ref().ok_or(MoveError::NoPeople)
    }
}

/// Languages written into a person laid out in memory of the test's own as the game lays him out (see
/// `Session::over`): Windows only.
#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::edit::Entity;
    use crate::session::Blocks;
    use fmlibre_mem::Process;

    #[test]
    fn a_language_is_spoken_better_and_forgotten() {
        let memory = Blocks::new(8);
        let process = Process::open_read_write(std::process::id()).expect("the test opens its own process");
        let session = Session::over(process, crate::layout_for(27).expect("FM27 layout"));
        let l = session.person_layout().expect("the languages are placed").clone();
        let (uid, block) = (7_458_500u32, memory.at(0) + session.layout.player.person_block);
        session.put(memory.at(0) + session.layout.player.uid, &uid.to_le_bytes());
        let me = Target { entity: Entity::Player, uid, address: memory.at(0), shift: 0 };

        // Three languages, whose names are FM strings: a `u32` length, then the text.
        let records: Vec<u64> = (0..3).map(|row| memory.at(1) + row * 0x40).collect();
        for (row, name) in ["Dutch", "English", "Turkish"].iter().enumerate() {
            let text = memory.at(2) + row as u64 * 0x40;
            session.put(text, &[&(name.len() as u32).to_le_bytes(), name.as_bytes()].concat());
            session.put_pointer(records[row] + l.language_name, text);
        }
        // He grew up with Dutch and speaks English; his list has room for one more.
        session.put(block + l.native_language, &[0]);
        let (list, link) = (memory.at(3), memory.at(4));
        session.put_pointer(link, records[1]);
        session.put(link + LEVEL, &[7]);
        session.put_pointer(list, link);
        for (at, value) in [(0, list), (8, list + 8), (16, list + 16)] {
            session.put_pointer(block + l.languages + at, value);
        }
        let spoken = || {
            let spoken = session.spoken_of(&me, &records).expect("his languages");
            spoken.into_iter().map(|spoken| (spoken.name, spoken.level)).collect::<Vec<_>>()
        };
        let speaks = |languages: &[(&str, Option<u8>)]| {
            let wanted: Vec<_> = languages.iter().map(|&(name, level)| (name.to_owned(), level)).collect();
            assert_eq!(spoken(), wanted);
        };
        speaks(&[("Dutch", None), ("English", Some(7))]);

        let set = |language: u8, level: Option<u8>| {
            let mut blocks = Vec::new();
            let (patches, done) = session.language_change(&me, &records, language, level, &mut blocks)?;
            session.write_patches(&patches.0)?;
            Ok::<_, MoveError>(done)
        };
        let done = set(1, Some(10)).expect("better");
        assert_eq!((done.before, done.after), (Some(7), Some(10)));
        speaks(&[("Dutch", None), ("English", Some(10))]);
        assert!(matches!(set(1, Some(10)), Err(MoveError::SameRelation)));
        assert!(matches!(set(2, None), Err(MoveError::SameRelation)));
        assert!(matches!(set(0, Some(5)), Err(MoveError::NativeLanguage)));
        for (language, level) in [(1, Some(0)), (1, Some(11)), (3, Some(5))] {
            assert!(matches!(set(language, level), Err(MoveError::UnknownLanguage)), "{language} {level:?}");
        }
        assert_eq!(set(1, None).expect("forgotten").before, Some(10));
        speaks(&[("Dutch", None)]);
    }
}
