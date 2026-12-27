//! Memory the editor takes in the game, for what does not fit where the game put it: a stadium's longer name (see
//! `stadium_name.rs`), and a list of the game's with no room for one more, a player's relations (see `relations.rs`) or
//! a club's department of staff (see `staff_move.rs`).
//!
//! It takes it 64 KiB at a time (`Process::allocate`: `VirtualAllocEx` on Windows, `mach_vm_allocate` on macOS; private,
//! read-write, no code) and hands it out in blocks of 16 bytes and more, one after another, each zeroed; it never gives
//! any back, so whatever the game does with a block later, the memory stays. Where it cannot take memory, nothing that
//! needs it is offered.
//!
//! A list the game keeps as `(begin, end, capacity)` is grown by writing what it holds and the new element into a block
//! of the editor's own, as large as the game's allocator gives a buffer of that capacity, and pointing the list at it.
//! The old buffer stays as it was, for the undo, which points the list back at it. Seen in the game (Game Pass, a
//! player's relations): saving, loading the save and quitting, when the game lets go of such lists, went without a
//! crash, and it saved what they held.
//!
//! The game's allocator takes a buffer it lets go of into its class's list of free blocks without looking where it is,
//! and hands it out again (see the Mac notes, "The game's allocator"): hence the block's size. One larger than the
//! largest block it hands out (`[heap] largest_block`) it would give to the system's `free()`, which on macOS stops the
//! game for memory `malloc` never gave out: no list is grown past it.

use std::sync::PoisonError;

use crate::session::Session;
use crate::transfer::{MoveError, Patch};

/// Whether the editor can take memory in the game.
pub(crate) const CAN_ALLOCATE: bool = cfg!(any(windows, target_os = "macos"));

/// How much memory it takes at a time, unless one block needs more.
const POOL: u64 = 0x1_0000;

/// Blocks start at multiples of this many bytes, as the game's allocator's do.
const ALIGN: u64 = 16;

/// The room a grown list has past what it is grown for: so that the game, adding to it, finds room where it is.
pub(crate) const GROWN_ROOM: u64 = 3;

/// A list of the game's to grow into memory of the editor's own: what its header holds now, and what it is to hold
/// (see [`Session::growth`]).
#[derive(Debug, Clone)]
pub(crate) struct Growth {
    /// Where the list keeps its begin, end and capacity, and what they are now.
    pub(crate) header: u64,
    pub(crate) was: [u64; 3],
    /// Its elements and the new ones, as they are written.
    pub(crate) bytes: Vec<u8>,
    /// How many bytes the new buffer has room for.
    pub(crate) capacity: u64,
}

impl Session {
    /// A list at `header`, holding `was` now, to hold `bytes`, with room for [`GROWN_ROOM`] more elements of `element`
    /// bytes, to grow into memory of the editor's own: none where the editor cannot take memory in the game, or where
    /// the game would let go of a buffer that large through the system's allocator (see [`Session::grown_block_size`]).
    pub(crate) fn growth(&self, header: u64, was: [u64; 3], bytes: Vec<u8>, element: u64) -> Option<Growth> {
        let capacity = bytes.len() as u64 + GROWN_ROOM * element;
        (CAN_ALLOCATE && self.grown_block_size(capacity).is_some()).then_some(Growth { header, was, bytes, capacity })
    }

    /// The size of the block of the editor's own a list's buffer of `bytes` gets: as large as the game's allocator
    /// gives a buffer of that capacity. None where the game would let go of such a buffer through the system's
    /// allocator (past `[heap] largest_block`): such a list is not grown.
    pub(crate) fn grown_block_size(&self, bytes: u64) -> Option<u64> {
        self.layout.heap.grown_block(bytes)
    }

    /// Takes the memory `growth` needs, writes what the list is to hold into it, and returns the write that points the
    /// list at it, for the caller to make with its others.
    pub(crate) fn grown_list(&self, growth: &Growth) -> Result<Patch, MoveError> {
        if let Some(lock) = self.structure_lock() {
            return Err(MoveError::Locked(lock));
        }
        let size = self.grown_block_size(growth.capacity).unwrap_or(growth.capacity);
        let block = self.own_block(size)?;
        self.process.write_bytes(block, &growth.bytes)?;
        let words = |words: [u64; 3]| words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>();
        let now = [block, block + growth.bytes.len() as u64, block + growth.capacity];
        Ok(Patch { address: growth.header, before: words(growth.was), after: words(now) })
    }

    /// [`Session::grown_list`] for a list of people, a team's or a department's, with what has an undo refused once
    /// others are in it: pointed back at its old buffer, the list would have those who have left since, and lack those
    /// who have joined.
    pub(crate) fn grown_for_undo(&self, growth: &Growth) -> Result<[Patch; 2], MoveError> {
        let pointed = self.grown_list(growth)?;
        let buffer = u64::from_le_bytes(pointed.after[..8].try_into().expect("8 bytes"));
        Ok([pointed, Patch::kept(buffer, &growth.bytes)])
    }

    /// A block of at least `size` bytes of memory of the editor's own, zeroed: the next of its pool, or the first of a
    /// new one when the last is used up.
    pub(crate) fn own_block(&self, size: u64) -> Result<u64, MoveError> {
        let size = size.div_ceil(ALIGN) * ALIGN;
        let mut pool = self.own_memory.lock().unwrap_or_else(PoisonError::into_inner);
        let (region, length, used) = match *pool {
            Some((region, length, used)) if used + size <= length => (region, length, used),
            _ => {
                let length = POOL.max(size);
                (self.process.allocate(length as usize)?, length, 0)
            }
        };
        *pool = Some((region, length, used + size));
        Ok(region + used)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::session::Blocks;
    use crate::transfer::PointerList;
    use fmlibre_mem::Process;

    #[test]
    fn a_grown_list_goes_back_only_while_it_holds_the_same() {
        let memory = Blocks::new(2);
        let process = Process::open_read_write(std::process::id()).expect("the test opens its own process");
        let session = Session::over(process, crate::layout_for(27).expect("FM27 layout")).unlocked();
        // A list of two with no room left, and what the game makes of it as people come and go.
        let (header, buffer) = (memory.at(0), memory.at(1));
        let point = |begin: u64, len: u64, room: u64| {
            for (place, word) in (0..).zip([begin, begin + 8 * len, begin + 8 * room]) {
                session.put_pointer(header + 8 * place, word);
            }
        };
        let list = || PointerList::read(&session.process, header).expect("memory").expect("a list");
        let holds = || list().elements(&session.process).expect("its elements");
        let fill = |begin: u64, people: &[u64]| {
            for (place, &person) in (0..).zip(people) {
                session.put_pointer(begin + 8 * place, person);
            }
        };
        let people = [0x10_0000u64, 0x20_0000, 0x30_0000, 0x40_0000];
        fill(buffer, &people[..2]);
        point(buffer, 2, 2);

        let bytes: Vec<u8> = people[..3].iter().flat_map(|person| person.to_le_bytes()).collect();
        let growth = session.growth(header, list().words(), bytes, 8).expect("it can grow");
        let patches = session.grown_for_undo(&growth).expect("a new buffer");
        session.apply_patches(&patches).expect("the writes");
        assert_eq!(holds(), people[..3]);
        let grown = list().words()[0];
        assert_ne!(grown, buffer);

        // The second leaves and a fourth joins, the third stays in his slot: as many are in the list as before.
        fill(grown, &[people[0], people[3], people[2]]);
        assert!(matches!(session.undo_patches(&patches), Err(MoveError::Changed { address }) if address == grown));
        assert_eq!(holds(), [people[0], people[3], people[2]]);

        fill(grown, &people[..3]);
        session.undo_patches(&patches).expect("as it was");
        assert_eq!(holds(), people[..2]);
        assert_eq!(list().words()[0], buffer);
    }
}
