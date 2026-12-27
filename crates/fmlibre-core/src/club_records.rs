//! What a club keeps in lists of records of its own: its sponsorship deals, its debts, its affiliated clubs, what its
//! board and its supporters want of it, and its kits (docs/recon/fm27-club-records.md).
//!
//! Each is a `(begin, end, capacity)` of pointers to records of one kind. A record is in its club's list alone, but for
//! an affiliation, which both its clubs list, and the game's list of them all (see `affiliates.rs`). One is changed
//! where it is, only in the words of it that differ. A new one goes to the end of the list: an affiliation in a slot of
//! the pool the game keeps them in (see `object_pool.rs`), which the game takes back when it ends, the others, which
//! come from pools as well, in a block of the game's heap as large as the game's own allocator would give it (see
//! `heap.rs`), which their pool takes as a slot once the game lets go of it. One taken out leaves the list and stays
//! where it is, so that an undo puts the same one back at its place: what the record leads to is then as it was.

use std::ops::Range;

use fmlibre_mem::is_user_pointer;
use serde::{Deserialize, Serialize};

use crate::date::FmDate;
use crate::edit::{Kind, Target};
use crate::object_pool::Placement;
use crate::own_memory::CAN_ALLOCATE;
use crate::profile::ClubRecordsLayout;
use crate::session::Session;
use crate::sponsorship::MOST_DEALS;
use crate::transfer::{MoveError, Patch, Patches, PointerList, removal_patches};

/// The most records one list is taken to hold; the most on a save were the 62 affiliations of one club.
const MOST_RECORDS: u64 = 256;

/// How many records of a kind are looked at for the pool they are in.
const FIRST: usize = 8;

/// The size of a `(begin, end, capacity)`.
const LIST: usize = 24;

/// The lists of a club the editor changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClubList {
    /// Its sponsorship deals (see `sponsorship.rs`).
    Deals,
    /// What it owes (see `debts.rs`).
    Debts,
    /// Its affiliated clubs (see `affiliates.rs`).
    Affiliates,
    /// What its board and its supporters want of it (see `vision.rs`).
    Objectives,
    /// What it plays in (see `kits.rs`).
    Kits,
}

impl ClubList {
    /// How much of a record the editor reads: all of it, but for an objective in a competition, which goes on past what
    /// every objective holds.
    pub(crate) const fn size(self) -> usize {
        match self {
            ClubList::Deals => 0x18,
            ClubList::Debts => 0x1C,
            ClubList::Affiliates => 0x38,
            ClubList::Objectives => 0x40,
            ClubList::Kits => 0x28,
        }
    }

    /// The most records a club's list of them can be given: no more than are read back.
    const fn most(self) -> usize {
        match self {
            ClubList::Deals => MOST_DEALS as usize,
            _ => MOST_RECORDS as usize,
        }
    }

    /// The part of a record that is as it was made, whatever was changed in it since: the club's reputation when a deal
    /// was signed, the day a debt began and its kind, the two clubs of an affiliation, the day an objective was given.
    /// By it an undo tells the record it added from one the game has made in the same place since.
    const fn stays(self) -> Range<usize> {
        match self {
            ClubList::Deals => 0x10..0x14,
            ClubList::Debts => 0x14..0x19,
            ClubList::Affiliates => 0x00..0x10,
            ClubList::Objectives => 0x20..0x24,
            ClubList::Kits => 0..0,
        }
    }
}

/// One record of a list, and where the game has it, which is what the window names it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Held {
    pub(crate) at: u64,
    pub(crate) bytes: Vec<u8>,
}

/// What a change did to a club's list, for its undo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClubRecordSet {
    pub list: ClubList,
    /// The record that was changed, added or taken out, as the window names it.
    pub id: u64,
    done: Done,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Done {
    /// Put into the lists of these clubs, and what of it stays (see [`ClubList::stays`]).
    Added(Vec<Target>, Vec<u8>),
    /// Taken out of the lists of these clubs, where it was at these places.
    Removed(Vec<(Target, usize)>),
    Changed(Vec<Patch>),
}

/// Where a club has one of its lists.
enum Place {
    At(u64),
    /// It has none: where it would point at one.
    None(u64),
}

/// `u16`, `u32`, `i32` and `u64` out of the bytes of a record.
pub(crate) fn u16_in(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().expect("2 bytes"))
}

pub(crate) fn u32_in(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

pub(crate) fn i32_in(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

pub(crate) fn u64_in(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().expect("8 bytes"))
}

/// Writes `value` over the bytes of a record at `at`.
pub(crate) fn put<const N: usize>(bytes: &mut [u8], at: usize, value: [u8; N]) {
    bytes[at..at + N].copy_from_slice(&value);
}

/// The day a record holds at `at`; None for the game's own for no day, the first of 1900.
pub(crate) fn date_in(bytes: &[u8], at: usize) -> Option<FmDate> {
    FmDate::from_raw(u16_in(bytes, at), u16_in(bytes, at + 2))
}

/// A day as a record holds it.
pub(crate) fn date_bytes(date: Option<FmDate>) -> [u8; 4] {
    match date {
        Some(date) => Kind::Date.encode(date.to_number(), &[0; 4]).try_into().expect("4 bytes"),
        None => [0x01, 0x00, 0x6C, 0x07],
    }
}

/// Whether a pointer of a list can lead to a record: the game packs records of one size, so one of 28 bytes starts at
/// any multiple of 4.
fn is_record(at: u64) -> bool {
    at.is_multiple_of(4) && is_user_pointer(at & !7)
}

/// The writes that turn a record at `at` from `before` into `after`: the words of 4 bytes that differ, those next to one
/// another together.
pub(crate) fn word_patches(at: u64, before: &[u8], after: &[u8], patches: &mut Patches) {
    let mut from = None;
    for start in (0..before.len()).step_by(4) {
        let end = (start + 4).min(before.len());
        let same = before[start..end] == after[start..end];
        match (same, from) {
            (false, None) => from = Some(start),
            (true, Some(first)) => {
                patches.push(at + first as u64, &before[first..start], &after[first..start]);
                from = None;
            }
            _ => {}
        }
    }
    if let Some(first) = from {
        patches.push(at + first as u64, &before[first..], &after[first..]);
    }
}

impl Session {
    /// The records of one of `club`'s lists, in the game's order; none for a club without that list.
    pub(crate) fn held_records(&self, list: ClubList, club: &Target) -> Result<Vec<Held>, MoveError> {
        Ok(self.club_list(list, club)?.1)
    }

    /// Whether the layout places one of a club's lists.
    pub fn reads_club_list(&self, list: ClubList) -> bool {
        match list {
            ClubList::Deals => self.layout.sponsorship.is_some(),
            _ => self.layout.club.records.is_some(),
        }
    }

    /// Puts a new record of `bytes` into the lists of `clubs`.
    pub(crate) fn add_record(
        &self,
        list: ClubList,
        clubs: &[Target],
        bytes: &[u8],
    ) -> Result<ClubRecordSet, MoveError> {
        if !CAN_ALLOCATE {
            return Err(MoveError::NoGameMemory);
        }
        let (mut patches, mut blocks) = (Patches::default(), Vec::new());
        self.making(list, clubs, bytes, &mut patches, &mut blocks)
            .and_then(|done| self.apply_patches(&patches.0).map(|()| done))
            .inspect_err(|_| self.give_back(&blocks))
    }

    /// Has the record of `list` at `id` hold `bytes`.
    pub(crate) fn change_record(
        &self,
        list: ClubList,
        club: &Target,
        id: u64,
        bytes: &[u8],
    ) -> Result<ClubRecordSet, MoveError> {
        let held =
            self.held_records(list, club)?.into_iter().find(|held| held.at == id).ok_or(MoveError::GoneRecord)?;
        let mut patches = Patches::default();
        word_patches(held.at, &held.bytes, bytes, &mut patches);
        self.change_records(list, id, patches)
    }

    /// Writes `patches`, which change records of `list`, `id` the one the window named.
    pub(crate) fn change_records(&self, list: ClubList, id: u64, patches: Patches) -> Result<ClubRecordSet, MoveError> {
        if patches.0.is_empty() {
            return Err(MoveError::SameRecord);
        }
        self.apply_patches(&patches.0)?;
        Ok(ClubRecordSet { list, id, done: Done::Changed(patches.0) })
    }

    /// Takes the record at `id` out of the lists of `clubs`.
    pub(crate) fn remove_record(&self, list: ClubList, clubs: &[Target], id: u64) -> Result<ClubRecordSet, MoveError> {
        let (patches, done) = self.removing(list, clubs, id)?;
        self.apply_patches(&patches.0)?;
        Ok(done)
    }

    /// Takes back what `done` changed: a record it put in leaves again, one it took out goes back to its place, and one
    /// it changed is as it was, unless the game has changed the same words of it since.
    pub fn undo_club_record(&self, done: &ClubRecordSet) -> Result<(), MoveError> {
        let mut blocks = Vec::new();
        match &done.done {
            Done::Changed(patches) => self.undo_patches(patches),
            Done::Added(clubs, stays) => {
                for club in clubs {
                    let held = self.held_records(done.list, club)?;
                    let added = |held: &Held| held.at == done.id && held.bytes[done.list.stays()] == stays[..];
                    if !held.iter().any(added) {
                        return Err(MoveError::GoneRecord);
                    }
                }
                self.removing(done.list, clubs, done.id).and_then(|(p, _)| self.write_patches(&p.0))
            }
            Done::Removed(clubs) => self
                .putting_back(done.list, clubs, done.id, &mut blocks)
                .and_then(|patches| self.write_patches(&patches.0))
                .inspect_err(|_| self.give_back(&blocks)),
        }
    }

    /// The writes that make a record of `bytes` and put it into the lists of `clubs`, and what they come to.
    fn making(
        &self,
        list: ClubList,
        clubs: &[Target],
        bytes: &[u8],
        patches: &mut Patches,
        blocks: &mut Vec<u64>,
    ) -> Result<ClubRecordSet, MoveError> {
        debug_assert_eq!(bytes.len(), list.size());
        let made = self.place(&self.place_for(list)?, bytes, patches, blocks)?;
        self.adding(list, clubs, Held { at: made, bytes: bytes.to_vec() }, patches, blocks)
    }

    /// The writes that put the record `made` at the end of the lists of `clubs`, and what they come to.
    fn adding(
        &self,
        list: ClubList,
        clubs: &[Target],
        made: Held,
        patches: &mut Patches,
        blocks: &mut Vec<u64>,
    ) -> Result<ClubRecordSet, MoveError> {
        for club in clubs {
            self.put_in(list, club, None, made.at, patches, blocks)?;
        }
        self.put_in_every(list, made.at, patches, blocks)?;
        let stays = made.bytes[list.stays()].to_vec();
        Ok(ClubRecordSet { list, id: made.at, done: Done::Added(clubs.to_vec(), stays) })
    }

    /// The writes that take the record at `id` out of the lists of `clubs`, and what they come to.
    fn removing(&self, list: ClubList, clubs: &[Target], id: u64) -> Result<(Patches, ClubRecordSet), MoveError> {
        let mut patches = Patches::default();
        let mut places = Vec::new();
        for club in clubs {
            let (Some(pointers), held) = self.club_list(list, club)? else {
                return Err(MoveError::GoneRecord);
            };
            let place = held.iter().position(|held| held.at == id).ok_or(MoveError::GoneRecord)?;
            if list == ClubList::Deals && held.len() == 1 {
                // A club without deals has no list of them: the game keeps no empty one. This one stays as it is.
                patches.push(self.deals_pointer(club)?, pointers.header().to_le_bytes(), 0u64.to_le_bytes());
                let done = Done::Changed(patches.0.clone());
                return Ok((patches, ClubRecordSet { list, id, done }));
            }
            let elements: Vec<u64> = held.iter().map(|held| held.at).collect();
            removal_patches(&pointers, place, &elements, &mut patches);
            places.push((*club, place));
        }
        if let Some((every, elements)) = self.every_record(list)?
            && let Some(place) = elements.iter().position(|&at| at == id)
        {
            removal_patches(&every, place, &elements, &mut patches);
        }
        Ok((patches, ClubRecordSet { list, id, done: Done::Removed(places) }))
    }

    /// The writes that put the record at `id` back into the lists of `clubs`, each at its place.
    fn putting_back(
        &self,
        list: ClubList,
        clubs: &[(Target, usize)],
        id: u64,
        blocks: &mut Vec<u64>,
    ) -> Result<Patches, MoveError> {
        let mut patches = Patches::default();
        for (club, place) in clubs {
            self.put_in(list, club, Some(*place), id, &mut patches, blocks)?;
        }
        self.put_in_every(list, id, &mut patches, blocks)?;
        Ok(patches)
    }

    /// The list in which the game keeps every record of a kind beside those of the clubs, for the kind that has one, and
    /// what it holds.
    fn every_record(&self, list: ClubList) -> Result<Option<(PointerList, Vec<u64>)>, MoveError> {
        match list {
            ClubList::Affiliates => self.every_affiliation().map(Some),
            ClubList::Deals | ClubList::Debts | ClubList::Objectives | ClubList::Kits => Ok(None),
        }
    }

    /// The writes that put the record at `record` at the end of that list.
    fn put_in_every(
        &self,
        list: ClubList,
        record: u64,
        patches: &mut Patches,
        blocks: &mut Vec<u64>,
    ) -> Result<(), MoveError> {
        let Some((every, elements)) = self.every_record(list)? else {
            return Ok(());
        };
        if elements.contains(&record) {
            return Err(MoveError::Changed { address: every.header() });
        }
        self.insert_in_list(&every, &elements, elements.len(), record, patches, blocks)
    }

    /// The writes that put the record at `record` into the club's list, at `place` or at its end, and give a club
    /// without a list one.
    fn put_in(
        &self,
        list: ClubList,
        club: &Target,
        place: Option<usize>,
        record: u64,
        patches: &mut Patches,
        blocks: &mut Vec<u64>,
    ) -> Result<(), MoveError> {
        let (pointers, held) = self.club_list(list, club)?;
        let pointers = match pointers {
            Some(pointers) => pointers,
            None => {
                let Place::None(pointer) = self.list_place(list, club)? else {
                    return Err(MoveError::NoPeople);
                };
                let header = self.heap_block(LIST)?;
                blocks.push(header);
                patches.push(pointer, 0u64.to_le_bytes(), header.to_le_bytes());
                PointerList::read_or_empty(&self.process, header)?.ok_or(MoveError::NoPeople)?
            }
        };
        if held.len() >= list.most() {
            return Err(MoveError::BadRecord);
        }
        if held.iter().any(|held| held.at == record) {
            return Err(MoveError::Changed { address: pointers.header() });
        }
        let elements: Vec<u64> = held.iter().map(|held| held.at).collect();
        let place = place.unwrap_or(elements.len()).min(elements.len());
        self.insert_in_list(&pointers, &elements, place, record, patches, blocks)
    }

    /// Where a new record goes: see the module's notes.
    fn place_for(&self, list: ClubList) -> Result<Placement, MoveError> {
        let Some((_, every)) = self.every_record(list)? else {
            return Ok(Placement::Heap);
        };
        // The first ones came with the save, each in a slot.
        let (pools, size) = (self.layout.pool.as_ref().ok_or(MoveError::NoPeople)?, list.size() as u64);
        let model = every.iter().take(FIRST).find(|&&at| self.pool_holding(at, size).is_ok());
        self.placement(*model.ok_or(MoveError::NoPeople)?, size, pools)
    }

    /// One of the club's lists, None for one it does not have, and its records in their order.
    fn club_list(&self, list: ClubList, club: &Target) -> Result<(Option<PointerList>, Vec<Held>), MoveError> {
        let Place::At(header) = self.list_place(list, club)? else {
            return Ok((None, Vec::new()));
        };
        let pointers = PointerList::read_or_empty(&self.process, header)?.ok_or(MoveError::NoPeople)?;
        if pointers.len() > MOST_RECORDS {
            return Err(MoveError::NoPeople);
        }
        let mut held = Vec::new();
        for at in pointers.elements(&self.process)? {
            if !is_record(at) {
                return Err(MoveError::NoPeople);
            }
            held.push(Held { at, bytes: self.process.read_bytes(at, list.size())? });
        }
        Ok((Some(pointers), held))
    }

    pub(crate) fn records_layout(&self) -> Result<&ClubRecordsLayout, MoveError> {
        self.layout.club.records.as_ref().ok_or(MoveError::NoPeople)
    }

    /// Where the club points at the list of its deals.
    fn deals_pointer(&self, club: &Target) -> Result<u64, MoveError> {
        Ok(club.address + self.layout.sponsorship.as_ref().ok_or(MoveError::NoPeople)?.club_list)
    }

    /// Where the club has one of its lists.
    fn list_place(&self, list: ClubList, club: &Target) -> Result<Place, MoveError> {
        let c = &self.layout.club;
        if self.process.read_u32(club.address + c.uid)? != club.uid {
            return Err(MoveError::Changed { address: club.address });
        }
        // The record a pointer of `from` leads to.
        let led = |from: u64| -> Result<u64, MoveError> {
            let at = self.process.read_u64(from)?;
            if is_user_pointer(at) { Ok(at) } else { Err(MoveError::NoPeople) }
        };
        Ok(match list {
            ClubList::Deals => {
                let pointer = self.deals_pointer(club)?;
                match self.process.read_u64(pointer)? {
                    0 => Place::None(pointer),
                    _ => Place::At(led(pointer)?),
                }
            }
            ClubList::Debts => Place::At(led(club.address + c.info)? + self.records_layout()?.debts),
            ClubList::Affiliates => Place::At(club.address + self.records_layout()?.affiliates),
            ClubList::Kits => {
                let record = led(club.address + c.attendance_record.ok_or(MoveError::NoPeople)?)?;
                Place::At(record + self.records_layout()?.kits)
            }
            ClubList::Objectives => match self.vision(club)? {
                Some(vision) => Place::At(vision),
                None => return Err(MoveError::NoPeople),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_starts_at_any_multiple_of_four() {
        assert!(is_record(0x2_CAFE_0008) && is_record(0x2_CAFE_000C));
        assert!(!is_record(0x2_CAFE_000A) && !is_record(0) && !is_record(4));
    }

    #[test]
    fn only_the_words_that_differ_are_written() {
        let before: Vec<u8> = (0..24).collect();
        let mut after = before.clone();
        after[5] = 99;
        after[9] = 99;
        after[23] = 99;
        let mut patches = Patches::default();
        word_patches(0x1000, &before, &after, &mut patches);
        let written: Vec<(u64, usize)> = patches.0.iter().map(|patch| (patch.address, patch.after.len())).collect();
        assert_eq!(written, [(0x1004, 8), (0x1014, 4)]);
        let mut none = Patches::default();
        word_patches(0x1000, &before, &before, &mut none);
        assert!(none.0.is_empty());
        // A record whose size is no multiple of 4 is written to its end.
        let mut odd = Patches::default();
        word_patches(0x1000, &before[..22], &[&before[..21], &[77]].concat(), &mut odd);
        assert_eq!(odd.0.iter().map(|patch| (patch.address, patch.after.len())).collect::<Vec<_>>(), [(0x1014, 2)]);
    }
}

/// The lists of clubs laid out in memory of the test's own (see `Session::over`): Windows only.
#[cfg(all(test, windows))]
pub(crate) mod testing {
    use super::*;
    use crate::edit::Entity;
    use crate::session::Blocks;
    use fmlibre_mem::Process;

    /// Clubs in memory of the test's own, each with its senior team, its info record and what leads to its kits and its
    /// vision, and room for the records a test puts into a list; and the list of every affiliation, empty, with room.
    pub(crate) struct Clubs {
        pub(crate) session: Session,
        memory: Blocks,
        count: u64,
    }

    /// The blocks a club takes: the club, its team, its info, its team container, the team's record and the manager's,
    /// the vision, the lists' blocks, and the records.
    const EACH: u64 = 10;

    impl Clubs {
        pub(crate) fn new(count: u64) -> Self {
            let process = Process::open_read_write(std::process::id()).expect("the test opens its own process");
            let session = Session::over(process, crate::layout_for(27).expect("FM27 layout"));
            let clubs = Self { session, memory: Blocks::new(count * EACH + 1), count };
            for club in 0..count {
                clubs.lay_out(club);
            }
            let (at, list, room) = (clubs.every(), clubs.every() + 0x10, clubs.every() + 0x40);
            clubs.session.put_pointer(at, list);
            for (word, value) in [(0, room), (8, room), (16, room + 0x100)] {
                clubs.session.put_pointer(list + word, value);
            }
            clubs.session.affiliations_at.set(at).expect("not looked for yet");
            clubs
        }

        /// What points at the list of every affiliation.
        pub(crate) fn every(&self) -> u64 {
            self.memory.at(self.count * EACH)
        }

        fn block(&self, club: u64, block: u64) -> u64 {
            self.memory.at(club * EACH + block)
        }

        fn lay_out(&self, club: u64) {
            let (session, at) = (&self.session, |block| self.block(club, block));
            let layout = &session.layout;
            let records = layout.club.records.clone().expect("placed");
            session.put(at(0) + layout.club.uid, &self.club(club).uid.to_le_bytes());
            session.put_pointer(at(0) + layout.club.teams, at(7));
            session.put_pointer(at(7), at(1));
            session.put_pointer(at(0) + layout.club.info, at(2));
            session.put_pointer(at(0) + layout.club.attendance_record.expect("placed"), at(3));
            session.put_pointer(at(1) + records.team_record, at(4));
            session.put_pointer(at(4) + records.team_manager, at(5));
            session.put_pointer(at(5) + records.manager_vision, at(6));
            session.put_pointer(at(6) + crate::vision::CLUB, at(0));
        }

        pub(crate) fn club(&self, club: u64) -> Target {
            Target { entity: Entity::Club, uid: 700 + club as u32, address: self.block(club, 0), shift: 0 }
        }

        /// Fills a list of `club` with `records`, with room for `spare` more.
        pub(crate) fn fill(&self, list: ClubList, club: u64, records: &[Vec<u8>], spare: u64) {
            let session = &self.session;
            let deals = session.layout.sponsorship.as_ref().expect("placed").club_list;
            let header = match list {
                ClubList::Deals => {
                    let header = self.block(club, 7) + 0x100;
                    session.put_pointer(self.block(club, 0) + deals, header);
                    header
                }
                _ => match session.list_place(list, &self.club(club)).expect("placed") {
                    Place::At(header) => header,
                    Place::None(_) => unreachable!("only the deals have a list of their own"),
                },
            };
            let nth = [ClubList::Deals, ClubList::Debts, ClubList::Affiliates, ClubList::Objectives, ClubList::Kits]
                .iter()
                .position(|&one| one == list)
                .expect("a list") as u64;
            let block = self.block(club, 8) + nth * 0x180;
            let held = self.block(club, 9) + nth * 0x180;
            for (place, record) in records.iter().enumerate() {
                let at = held + (place * list.size().next_multiple_of(16)) as u64;
                session.put(at, record);
                session.put_pointer(block + 8 * place as u64, at);
            }
            let end = block + 8 * records.len() as u64;
            for (at, word) in [(0, block), (8, end), (16, end + 8 * spare)] {
                session.put_pointer(header + at, word);
            }
        }

        pub(crate) fn held(&self, list: ClubList, club: u64) -> Vec<Held> {
            self.session.held_records(list, &self.club(club)).expect("the list")
        }

        /// [`Session::add_record`] with a record in memory of the test's own, which has no game to take blocks from.
        pub(crate) fn add(&self, list: ClubList, clubs: &[Target], bytes: &[u8]) -> Result<ClubRecordSet, MoveError> {
            let made = self.block(0, 9) + 0x780 - 0x40;
            self.session.put(made, bytes);
            let mut patches = Patches::default();
            let made = Held { at: made, bytes: bytes.to_vec() };
            let done = self.session.adding(list, clubs, made, &mut patches, &mut Vec::new())?;
            self.session.write_patches(&patches.0)?;
            Ok(done)
        }

        /// [`Session::add_record`] of an affiliation, which takes a slot of the pool [`Clubs::pool`] laid out.
        pub(crate) fn make(&self, clubs: &[Target], bytes: &[u8]) -> Result<ClubRecordSet, MoveError> {
            let mut patches = Patches::default();
            let done = self.session.making(ClubList::Affiliates, clubs, bytes, &mut patches, &mut Vec::new())?;
            self.session.write_patches(&patches.0)?;
            Ok(done)
        }

        /// Lays out the pool of the affiliations, of `slots` slots, the first of them in use and in the list of them
        /// all, and says where that one is.
        pub(crate) fn pool(&self, slots: u64) -> u64 {
            let (session, every, size) = (&self.session, self.every(), ClubList::Affiliates.size() as u64);
            let pool = session.layout.pool.clone().expect("placed");
            let (at, chunks, chunk) = (every + 0x200, every + 0x280, every + 0x300);
            let slot = |nth: u64| if nth < slots { chunk + nth * size } else { 0 };
            for nth in 1..slots {
                session.put_pointer(slot(nth), slot(nth + 1));
            }
            session.put_pointer(chunks, chunk);
            for (word, value) in [(0, chunks), (8, chunks + 8), (16, chunks + 8)] {
                session.put_pointer(at + pool.chunks + word, value);
            }
            session.put_pointer(at + pool.first_free, slot(1));
            let counts = [
                (pool.free, slots - 1),
                (pool.used, 1),
                (pool.slot_size, size),
                (pool.first_chunk, slots),
                (pool.later_chunks, 64),
            ];
            for (field, count) in counts {
                session.put(at + field, &(count as u32).to_le_bytes());
            }
            session.pools_found.lock().expect("the pools").push(at);
            session.put_pointer(every + 0x40, chunk);
            session.put_pointer(every + 0x18, every + 0x48);
            chunk
        }

        pub(crate) fn remove(&self, list: ClubList, clubs: &[Target], id: u64) -> Result<ClubRecordSet, MoveError> {
            let (patches, done) = self.session.removing(list, clubs, id)?;
            self.session.write_patches(&patches.0)?;
            Ok(done)
        }
    }

    #[test]
    fn a_record_comes_and_goes_and_back_to_its_place() {
        let clubs = Clubs::new(2);
        let records: Vec<Vec<u8>> = (1..=3u8).map(|n| vec![n; ClubList::Affiliates.size()]).collect();
        clubs.fill(ClubList::Affiliates, 0, &records, 1);
        clubs.fill(ClubList::Affiliates, 1, &records[..1], 1);
        let firsts = |club| clubs.held(ClubList::Affiliates, club).iter().map(|held| held.bytes[0]).collect::<Vec<_>>();
        let both = [clubs.club(0), clubs.club(1)];
        // One that both clubs list, in at the end and out again.
        let done = clubs.add(ClubList::Affiliates, &both, &[9; 0x38]).expect("added");
        assert_eq!((firsts(0), firsts(1)), (vec![1, 2, 3, 9], vec![1, 9]));
        assert_eq!(done.id, clubs.held(ClubList::Affiliates, 1)[1].at);
        clubs.session.undo_club_record(&done).expect("undone");
        assert_eq!((firsts(0), firsts(1)), (vec![1, 2, 3], vec![1]));
        assert!(matches!(clubs.session.undo_club_record(&done), Err(MoveError::GoneRecord)));
        // One that has come to lie in the place of the one added is the game's; one with other terms is still it.
        let done = clubs.add(ClubList::Affiliates, &both, &[9; 0x38]).expect("added");
        clubs.session.put(done.id + 0x10, &[5; 4]);
        clubs.session.put(done.id, &[5; 8]);
        assert!(matches!(clubs.session.undo_club_record(&done), Err(MoveError::GoneRecord)));
        assert_eq!(clubs.held(ClubList::Affiliates, 0).len(), 4);
        clubs.session.put(done.id, &[9; 8]);
        clubs.session.undo_club_record(&done).expect("undone");
        assert_eq!((firsts(0), firsts(1)), (vec![1, 2, 3], vec![1]));
        // One taken out goes back between the others, the same one.
        let second = clubs.held(ClubList::Affiliates, 0)[1].at;
        let done = clubs.remove(ClubList::Affiliates, &both[..1], second).expect("taken out");
        assert_eq!(firsts(0), [1, 3]);
        assert!(matches!(clubs.remove(ClubList::Affiliates, &both[..1], second), Err(MoveError::GoneRecord)));
        clubs.session.undo_club_record(&done).expect("undone");
        assert_eq!(clubs.held(ClubList::Affiliates, 0)[1].at, second);
        assert!(matches!(clubs.session.undo_club_record(&done), Err(MoveError::Changed { .. })));
        // A club that is not the one that was read.
        let other = Target { uid: 1, ..both[0] };
        assert!(clubs.session.held_records(ClubList::Affiliates, &other).is_err());
    }

    #[test]
    fn a_club_without_deals_has_none() {
        let clubs = Clubs::new(1);
        assert_eq!(clubs.held(ClubList::Deals, 0), []);
        clubs.fill(ClubList::Deals, 0, &[vec![1; 24]], 0);
        assert_eq!(clubs.held(ClubList::Deals, 0).len(), 1);
        // Lists of three zeros are empty ones.
        for list in [ClubList::Debts, ClubList::Affiliates, ClubList::Objectives, ClubList::Kits] {
            assert_eq!(clubs.held(list, 0), [], "{list:?}");
        }
    }

    /// Without its only deal the club points at no list, rather than at an empty one.
    #[test]
    fn a_club_loses_its_list_with_its_last_deal() {
        let clubs = Clubs::new(1);
        clubs.fill(ClubList::Deals, 0, &[vec![1; 24], vec![2; 24]], 0);
        let club = [clubs.club(0)];
        let pointer = clubs.session.deals_pointer(&club[0]).expect("placed");
        let points_at = || clubs.session.process.read_u64(pointer).expect("read");
        let [first, second] = [0, 1].map(|place: usize| clubs.held(ClubList::Deals, 0)[place].at);
        let list = points_at();
        let one = clubs.remove(ClubList::Deals, &club, first).expect("taken out");
        assert_eq!((points_at(), clubs.held(ClubList::Deals, 0).len()), (list, 1));
        let other = clubs.remove(ClubList::Deals, &club, second).expect("taken out");
        assert_eq!((points_at(), clubs.held(ClubList::Deals, 0).len()), (0, 0));
        assert!(matches!(clubs.remove(ClubList::Deals, &club, second), Err(MoveError::GoneRecord)));
        clubs.session.undo_club_record(&other).expect("undone");
        clubs.session.undo_club_record(&one).expect("undone");
        assert_eq!(points_at(), list);
        assert_eq!(clubs.held(ClubList::Deals, 0).iter().map(|held| held.at).collect::<Vec<_>>(), [first, second]);
    }

    /// No more deals than are read back.
    #[test]
    fn a_full_list_takes_no_more() {
        let clubs = Clubs::new(1);
        let most = ClubList::Deals.most() as u64;
        clubs.fill(ClubList::Deals, 0, &[vec![1; 24]], 0);
        let header = clubs.session.process.read_u64(clubs.session.deals_pointer(&clubs.club(0)).unwrap()).unwrap();
        let (first, begin) = (clubs.held(ClubList::Deals, 0)[0].at, clubs.every() + 0x400);
        for place in 0..most {
            clubs.session.put_pointer(begin + 8 * place, first);
        }
        for (word, value) in [(0, begin), (8, begin + 8 * most), (16, begin + 8 * most)] {
            clubs.session.put_pointer(header + word, value);
        }
        assert_eq!(clubs.held(ClubList::Deals, 0).len() as u64, most);
        let added = clubs.add(ClubList::Deals, &[clubs.club(0)], &[3; 24]);
        assert!(matches!(added, Err(MoveError::BadRecord)));
    }
}
