//! What a manager or another member of staff tends to do and tends not to: sign young players, make early changes, play
//! out of defence.
//!
//! His object leads to a list of two-byte entries: what, by the game's code, and how much, 1 to 20. His profile in the
//! game lists those of 15 and more as his tendencies and those below 6 as what he tends not to do, but for a few it words
//! elsewhere, such as how he dresses (docs/recon/fm27-staff.md). Half of the staff have a list, of one entry to fifty;
//! a human manager has none, as he does what he does.
//!
//! An entry is changed where it is. One taken out has those after it move up, and a new one goes to the end: as the
//! game's lists have no room to spare, into a longer block of the game's heap, which the list then points at.

use fmlibre_mem::is_user_pointer;
use serde::{Deserialize, Serialize};

use crate::edit::Target;
use crate::own_memory::CAN_ALLOCATE;
use crate::profile::StaffStyleLayout;
use crate::session::Session;
use crate::staff::StaffSummary;
use crate::transfer::{MoveError, Patches};

/// The codes of what someone can tend to do, as the game's own table words them (0x3125190 on Steam 27314995). The ones
/// it has no words for, which no list of the game's holds either, are left out.
pub const TENDENCIES: [u8; 70] = [
    0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x0F, 0x10, 0x11, 0x13, 0x14, 0x15, 0x16, 0x18, 0x19, 0x1B, 0x1F, 0x21, 0x22,
    0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x39, 0x3A, 0x3B, 0x3C, 0x3D,
    0x3E, 0x3F, 0x40, 0x41, 0x42, 0x43, 0x45, 0x48, 0x49, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F, 0x50, 0x51, 0x52, 0x54, 0x55,
    0x57, 0x59, 0x5A, 0x5B, 0x5C, 0x5D, 0x5E, 0x5F, 0x60, 0x61, 0x62, 0x63, 0x64,
];

/// The most someone tends to do something.
pub const MOST_TENDENCY: u8 = 20;

/// The size of a `(begin, end, capacity)`.
const LIST: usize = 24;

/// An entry of the list: the code, and how much.
type Entry = [u8; 2];
const ENTRY: usize = size_of::<Entry>();

/// Something a member of staff tends to do, by its code of [`TENDENCIES`], and how much, 1 to [`MOST_TENDENCY`]: the
/// game takes 15 and more for something he does and less than 6 for something he does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tendency {
    pub id: u8,
    pub value: u8,
}

/// How much a member of staff tended to do something before and after a change; 0 where he had no word on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TendencySet {
    pub member: Target,
    pub id: u8,
    pub before: u8,
    pub after: u8,
    /// Its place in the list, where an undo puts back one taken out.
    place: usize,
}

/// The list of what someone tends to do, as the game has it: where the pointer to its `(begin, end, capacity)` is, where
/// that is (0 for none yet) and what it says, and the entries.
struct Held {
    at: u64,
    header: u64,
    words: [u64; 3],
    entries: Vec<Entry>,
}

impl Session {
    /// What `member` tends to do and not to, in the game's order. None for a human manager, and where the layout does not
    /// place it.
    pub fn tendencies(&self, member: &StaffSummary) -> Result<Option<Vec<Tendency>>, MoveError> {
        let Some(style) = self.layout.staff.style.as_ref().filter(|_| !member.is_human) else {
            return Ok(None);
        };
        let held = self.held_tendencies(style, &member.target())?;
        Ok(Some(held.entries.iter().map(|&[id, value]| Tendency { id, value }).collect()))
    }

    /// Has `member` tend to do what `wanted` names as much as it says, 0 for no word on it. Written at once.
    pub fn set_tendency(&self, member: &StaffSummary, wanted: Tendency) -> Result<TendencySet, MoveError> {
        if member.is_human {
            return Err(MoveError::You);
        }
        self.change_tendency(&member.target(), wanted, None)
    }

    /// Puts back how much a member of staff tended to do what `done` changed, whatever the game made of the rest since.
    pub fn undo_tendency(&self, done: &TendencySet) -> Result<(), MoveError> {
        match self.change_tendency(&done.member, Tendency { id: done.id, value: done.before }, Some(done.place)) {
            Ok(_) | Err(MoveError::SameRelation) => Ok(()),
            Err(refused) => Err(refused),
        }
    }

    /// Writes how much the member of staff tends to do something, and says what it was. A new entry goes to `place` of
    /// the list, or to its end.
    fn change_tendency(
        &self,
        member: &Target,
        wanted: Tendency,
        place: Option<usize>,
    ) -> Result<TendencySet, MoveError> {
        let mut blocks = Vec::new();
        self.tendency_patches(member, wanted, place, &mut blocks)
            .and_then(|(patches, done)| self.apply_patches(&patches.0).map(|()| done))
            .inspect_err(|_| self.give_back(&blocks))
    }

    /// The writes that have the member of staff tend to do what `wanted` says, and what they come to. A longer list, and
    /// one for someone without any, go into `blocks` of the game's heap.
    fn tendency_patches(
        &self,
        member: &Target,
        wanted: Tendency,
        place: Option<usize>,
        blocks: &mut Vec<u64>,
    ) -> Result<(Patches, TendencySet), MoveError> {
        if !TENDENCIES.contains(&wanted.id) || wanted.value > MOST_TENDENCY {
            return Err(MoveError::UnknownTendency);
        }
        let style = self.layout.staff.style.as_ref().ok_or(MoveError::NoPeople)?;
        let held = self.held_tendencies(style, member)?;
        let place = held.entries.iter().position(|entry| entry[0] == wanted.id).or(place);
        let place = place.unwrap_or(held.entries.len()).min(held.entries.len());
        let (entries, before) = with_tendency(&held.entries, wanted, place);
        if before == wanted.value {
            return Err(MoveError::SameRelation);
        }
        let mut patches = Patches::default();
        self.write_tendencies(&held, &entries, &mut patches, blocks)?;
        Ok((patches, TendencySet { member: *member, id: wanted.id, before, after: wanted.value, place }))
    }

    /// The writes that leave `held` with `entries`.
    fn write_tendencies(
        &self,
        held: &Held,
        entries: &[Entry],
        patches: &mut Patches,
        blocks: &mut Vec<u64>,
    ) -> Result<(), MoveError> {
        let [begin, end, capacity] = held.words;
        let bytes = entries.as_flattened();
        let len = bytes.len() as u64;
        if begin != 0 && begin + len <= capacity {
            patches.push(begin, self.process.read_bytes(begin, bytes.len())?, bytes);
            patches.push(held.header + 8, end.to_le_bytes(), (begin + len).to_le_bytes());
            return Ok(());
        }
        if !CAN_ALLOCATE {
            return Err(MoveError::RelationsFull);
        }
        let buffer = self.heap_block(bytes.len())?;
        blocks.push(buffer);
        self.process.write_bytes(buffer, bytes)?;
        let words: Vec<u8> = [buffer, buffer + len, buffer + len].iter().flat_map(|word| word.to_le_bytes()).collect();
        if held.header != 0 {
            let before: Vec<u8> = held.words.iter().flat_map(|word| word.to_le_bytes()).collect();
            patches.push(held.header, before, words);
            return Ok(());
        }
        let header = self.heap_block(LIST)?;
        blocks.push(header);
        self.process.write_bytes(header, &words)?;
        patches.push(held.at, 0u64.to_le_bytes(), header.to_le_bytes());
        Ok(())
    }

    /// What the game has of what the member of staff tends to do, checked to look like it.
    fn held_tendencies(&self, style: &StaffStyleLayout, member: &Target) -> Result<Held, MoveError> {
        self.person_block(member)?;
        let at = member.address + style.tendencies;
        let header = self.process.read_u64(at)?;
        if header == 0 {
            return Ok(Held { at, header, words: [0; 3], entries: Vec::new() });
        }
        if !is_user_pointer(header) {
            return Err(MoveError::NoPeople);
        }
        let list = self.process.read_bytes(header, LIST)?;
        let words = [0, 8, 16].map(|at| u64::from_le_bytes(list[at..at + 8].try_into().expect("8 bytes")));
        let [begin, end, capacity] = words;
        if begin == end {
            return Ok(Held { at, header, words, entries: Vec::new() });
        }
        let most = (u8::MAX as usize * ENTRY) as u64;
        if !(is_user_pointer(begin) && begin < end && end <= capacity && capacity - begin <= most) {
            return Err(MoveError::NoPeople);
        }
        let bytes = self.process.read_bytes(begin, (end - begin) as usize)?;
        let (entries, rest) = bytes.as_chunks::<ENTRY>();
        if !rest.is_empty() || entries.iter().any(|&[_, value]| value > MOST_TENDENCY) {
            return Err(MoveError::NoPeople);
        }
        Ok(Held { at, header, words, entries: entries.to_vec() })
    }
}

/// What becomes of the entries `held` with what is wanted of one, which is at `place` of them or goes there, and how
/// much that was before: 0 for no entry.
fn with_tendency(held: &[Entry], Tendency { id, value }: Tendency, place: usize) -> (Vec<Entry>, u8) {
    let mut entries = held.to_vec();
    let held = entries.get(place).filter(|entry| entry[0] == id).map(|entry| entry[1]);
    match (held, value) {
        (None, 0) => {}
        (None, _) => entries.insert(place, [id, value]),
        (Some(_), 0) => {
            entries.remove(place);
        }
        (Some(_), _) => entries[place][1] = value,
    }
    (entries, held.unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_changed_added_and_taken_out() {
        let held = [[0x4B, 13], [0x4C, 7], [0x4E, 10]];
        let with = |id, value, place| with_tendency(&held, Tendency { id, value }, place);
        assert_eq!(with(0x4C, 18, 1), (vec![[0x4B, 13], [0x4C, 18], [0x4E, 10]], 7));
        assert_eq!(with(0x4B, 0, 0), (vec![[0x4C, 7], [0x4E, 10]], 13));
        assert_eq!(with(0x63, 20, 3), (vec![[0x4B, 13], [0x4C, 7], [0x4E, 10], [0x63, 20]], 0));
        // One not there and not wanted changes nothing.
        assert_eq!(with(0x01, 0, 3), (held.to_vec(), 0));
    }

    #[test]
    fn a_code_is_named_once() {
        assert!(TENDENCIES.is_sorted_by(|a, b| a < b));
    }
}

/// Lists written in memory of the test's own, laid out as the game lays them out (see `Session::over`): Windows only.
#[cfg(all(test, windows))]
mod written {
    use super::*;
    use crate::edit::Entity;
    use crate::session::Blocks;
    use fmlibre_mem::Process;

    #[test]
    fn a_list_with_room_is_written_where_it_is() {
        let memory = Blocks::new(3);
        let process = Process::open_read_write(std::process::id()).expect("the test opens its own process");
        let session = Session::over(process, crate::layout_for(27).expect("FM27 layout"));
        let style = session.layout.staff.style.clone().expect("the style is placed");
        let uid = 2_005_372u32;
        session.put(memory.at(0) + session.layout.staff.uid, &uid.to_le_bytes());
        let member = Target { entity: Entity::Staff, uid, address: memory.at(0), shift: 0 };
        let tends = || session.held_tendencies(&style, &member).expect("the list").entries;
        assert!(tends().is_empty(), "no list yet");

        // Two entries, and room for a third.
        let (header, list) = (memory.at(1), memory.at(2));
        session.put(list, &[0x4B, 13, 0x4C, 7]);
        for (at, value) in [(0, list), (8, list + 4), (16, list + 6)] {
            session.put_pointer(header + at, value);
        }
        session.put_pointer(memory.at(0) + style.tendencies, header);
        let write = |id, value, place| {
            let (patches, done) = session.tendency_patches(&member, Tendency { id, value }, place, &mut Vec::new())?;
            session.write_patches(&patches.0)?;
            Ok::<_, MoveError>(done)
        };
        let set = |id, value| write(id, value, None).map(|done| (done.before, done.after));
        assert_eq!(set(0x4C, 20).expect("changed"), (7, 20));
        assert_eq!(set(0x63, 3).expect("added"), (0, 3));
        assert_eq!(tends(), [[0x4B, 13], [0x4C, 20], [0x63, 3]]);
        let gone = write(0x4B, 0, None).expect("taken out");
        assert_eq!((gone.before, gone.after), (13, 0));
        assert_eq!(tends(), [[0x4C, 20], [0x63, 3]]);
        // Put back, it is where it was.
        write(0x4B, gone.before, Some(gone.place)).expect("put back");
        assert_eq!(tends(), [[0x4B, 13], [0x4C, 20], [0x63, 3]]);
        assert!(matches!(set(0x63, 3), Err(MoveError::SameRelation)));
        for (id, value) in [(0x07, 5), (0x63, 21)] {
            assert!(matches!(set(id, value), Err(MoveError::UnknownTendency)));
        }
    }
}
