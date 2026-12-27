//! The promises people make one another in the game: a manager to a player that he will play, that the club will better
//! its training facilities, that it aims for the title, and a player to his manager.
//!
//! A promise is a record of its own: who gave it and to whom, the days it runs from and to, what it is about (a kind,
//! and a value: the competition aimed for, the level of the facilities that day) and how it came out. Three lists of
//! pointers hold it: those of the two people, and the one the game's interaction manager keeps of every promise, which
//! it goes through each day. When the last day is over the game settles it: kept, or not. It then stays in the lists for
//! some weeks more. The game's page of a player shows how many days are left, and "Succeeded" or "Failed"
//! (docs/recon/fm27-people.md).
//!
//! A promise the editor takes away leaves the lists as one the game takes away does, and its record stays where it is,
//! for the undo. One it settles as kept is seen as kept by the game at once, which then also drops the player's own
//! complaint about it.

use std::cell::OnceCell;

use fmlibre_mem::is_user_pointer;
use serde::{Deserialize, Serialize};

use crate::date::FmDate;
use crate::edit::{Kind, Target};
use crate::locate::objects_of;
use crate::profile::PromiseLayout;
use crate::session::Session;
use crate::text::read_fm_string;
use crate::transfer::{MoveError, Patch, Patches, PointerList, removal_patches};

/// What each kind of promise the game words is about, by a key the app has words for. Those of the board's to a manager
/// share one, and the kinds left out are the game's own notes, which it shows nowhere.
const ABOUT: &[(&str, &[u16])] = &[
    ("playing_time", &[1, 5, 43, 44, 69, 78, 120, 237, 242, 243, 247]),
    ("first_team", &[11]),
    ("position", &[24, 121, 122, 124, 125, 208]),
    ("contract", &[2, 42, 60]),
    ("sale", &[3, 13, 41, 63, 64]),
    ("loan", &[25, 51]),
    ("stay", &[57, 248]),
    ("signings", &[4, 48, 71, 213]),
    ("youth", &[47, 100, 220]),
    ("rivals", &[22, 72, 201]),
    ("captain", &[40, 244]),
    ("vice_captain", &[68, 245]),
    ("squad_number", &[200]),
    ("free_kicks", &[202]),
    ("penalties", &[203]),
    ("registration", &[74]),
    ("rest", &[8, 17]),
    ("league_position", &[6, 80]),
    ("win", &[33, 34, 73]),
    ("challenge", &[45, 217]),
    ("reach", &[30, 31, 46]),
    ("finish", &[36, 37, 215, 218, 219, 228, 229, 230, 231, 232, 234, 235]),
    ("cup", &[35, 214]),
    ("continental", &[32]),
    ("training_facilities", &[206]),
    ("coaching_staff", &[207]),
    ("coaching_course", &[216]),
    ("job", &[39]),
    ("mood", &[15, 52, 54, 65, 66, 79, 91, 97]),
    ("formation", &[59]),
    ("lower_wage", &[18, 238, 239, 240]),
    ("accept", &[19, 23, 38, 212, 241]),
    ("play_on", &[53]),
    (
        "board",
        &[
            62, 75, 76, 77, 81, 82, 83, 84, 85, 86, 87, 89, 90, 92, 93, 94, 96, 98, 99, 101, 102, 103, 105, 106, 107,
            108, 109, 110, 111, 112, 113, 114,
        ],
    ),
];

/// The kinds whose value is a competition, by its row.
const OF_COMPETITION: &[&str] = &["win", "challenge", "reach", "finish"];

/// Set where the game has settled a promise.
const SETTLED: u8 = 1;

/// How a promise came out, as the game keeps it: any other but 0 is one that was not kept.
const KEPT: u8 = 1;

/// How many days past today a promise's last day may be moved to: ten years.
const MOST_DAYS_ON: i64 = 3652;

/// The most promises a person's list, and the game's own, is taken to hold.
const MOST_PROMISES: u64 = 65_536;

/// How far a promise is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PromiseState {
    Open,
    Kept,
    Broken,
}

/// A promise a person gave or was given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Promise {
    /// Which one it is, among all the game holds.
    pub id: u64,
    /// What it is about, by a key (see `ABOUT`).
    pub about: &'static str,
    /// The competition it is about, where it is about one.
    pub competition: Option<String>,
    /// Whether the person gave it; else he was given it.
    pub given: bool,
    /// The other one: who gave it, or to whom.
    pub other_uid: Option<u32>,
    pub other: Option<String>,
    pub from: Option<FmDate>,
    /// Its last day.
    pub until: Option<FmDate>,
    pub state: PromiseState,
}

/// What to do with a promise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PromiseEdit {
    /// Give it another last day.
    Until(FmDate),
    /// Have it count as kept, from today on.
    Keep,
    Remove,
}

/// A change to a promise: what undoing it takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromiseSet {
    pub person: Target,
    /// The promise as it was.
    pub before: Promise,
    /// Its last day and how far it is since; None for one taken away.
    pub after: Option<(Option<FmDate>, PromiseState)>,
    /// What was written, for one that still stands.
    written: Vec<Patch>,
    /// The lists one was taken out of, by where their headers are.
    left: Vec<u64>,
}

/// The game's competitions by row, read once they are asked for.
type Competitions = OnceCell<Vec<u64>>;

impl Session {
    /// The promises `person` gave or was given, those that end first first. None the game shows nowhere.
    pub fn promises(&self, person: &Target) -> Result<Vec<Promise>, MoveError> {
        let p = self.promise_layout()?;
        let him = self.person_pointer(person)?;
        let Some(list) = self.promise_list(him)? else {
            return Ok(Vec::new());
        };
        let (mut found, competitions) = (Vec::new(), Competitions::new());
        for at in list.elements(&self.process)? {
            let bytes = self.process.read_bytes(at, p.size as usize)?;
            found.extend(self.promise_at(p, him, at, &bytes, &competitions));
        }
        found.sort_by_key(|promise| promise.until);
        Ok(found)
    }

    /// Makes `edit` of the promise `id` of `person`. Written at once.
    pub fn edit_promise(&self, person: &Target, id: u64, edit: PromiseEdit) -> Result<PromiseSet, MoveError> {
        let p = self.promise_layout()?;
        let today = self.game_date().ok_or(MoveError::NoDate)?;
        let all = self.every_promise(p)?;
        let (before, patches) = self.promise_change(p, &all, person, id, edit, today)?;
        let held = self.holding(p, &all, id)?.into_iter().map(|(list, _)| list.header()).collect();
        self.apply_patches(&patches.0)?;
        if edit == PromiseEdit::Remove {
            return Ok(PromiseSet { person: *person, before, after: None, written: Vec::new(), left: held });
        }
        let (him, now) = (self.person_pointer(person)?, self.process.read_bytes(id, p.size as usize)?);
        let after = self.promise_at(p, him, id, &now, &Competitions::new());
        let after = after.map(|promise| (promise.until, promise.state));
        Ok(PromiseSet { person: *person, before, after, written: patches.0, left: Vec::new() })
    }

    /// The promise `id` of `person` as it is, and the writes that make `edit` of it on the day `today`, where `all` is
    /// the game's list of every promise.
    fn promise_change(
        &self,
        p: &PromiseLayout,
        all: &PointerList,
        person: &Target,
        id: u64,
        edit: PromiseEdit,
        today: FmDate,
    ) -> Result<(Promise, Patches), MoveError> {
        let him = self.person_pointer(person)?;
        let held = self.promise_list(him)?.map(|list| list.elements(&self.process)).transpose()?;
        if !held.unwrap_or_default().contains(&id) {
            return Err(MoveError::NoPromise);
        }
        let bytes = self.process.read_bytes(id, p.size as usize)?;
        let before = self.promise_at(p, him, id, &bytes, &Competitions::new()).ok_or(MoveError::NoPromise)?;
        let mut patches = Patches::default();
        let last_day = |patches: &mut Patches, day: FmDate| {
            let old = &bytes[p.last as usize..p.last as usize + 4];
            patches.push(id + p.last, old, Kind::Date.encode(day.to_number(), old));
        };
        match edit {
            PromiseEdit::Until(day) => {
                let latest = today.plus_days(MOST_DAYS_ON);
                // One the game has settled is over, whatever its last day.
                if day < today || day > latest || before.state != PromiseState::Open {
                    return Err(MoveError::PromiseDay { earliest: today.to_number(), latest: latest.to_number() });
                }
                last_day(&mut patches, day);
            }
            PromiseEdit::Keep => {
                for (offset, value) in [(p.settled, SETTLED), (p.result, KEPT)] {
                    patches.push(id + offset, [bytes[offset as usize]], [value]);
                }
                // The game takes it out of its lists some weeks after its last day.
                if before.until.is_some_and(|until| until > today) {
                    last_day(&mut patches, today);
                }
            }
            PromiseEdit::Remove => {
                let held = self.holding(p, all, id)?;
                // Held by a list the editor does not know, it would stay there.
                if held.len() as u64 != u64::from(u32_at(&bytes, p.holders)) {
                    return Err(MoveError::HeldPromise);
                }
                for (list, index) in held {
                    removal_patches(&list, index, &list.elements(&self.process)?, &mut patches);
                }
            }
        }
        if patches.0.is_empty() {
            return Err(MoveError::SameRelation);
        }
        Ok((before, patches))
    }

    /// Takes back what `done` did to a promise: its old day or state, or its places in the lists. Refused where the game
    /// has the promise no more, or one of the lists it was in.
    pub fn undo_promise(&self, done: &PromiseSet) -> Result<(), MoveError> {
        let p = self.promise_layout()?;
        let (all, id) = (self.every_promise(p)?, done.before.id);
        if done.after.is_some() {
            // The game lets go of a settled one some weeks after its last day, and of what it was kept in.
            if !all.elements(&self.process)?.contains(&id) {
                return Err(MoveError::NoPromise);
            }
            return self.undo_patches(&done.written);
        }
        let mut blocks = Vec::new();
        self.promise_back(p, &all, id, &done.left, &mut blocks)
            .and_then(|patches| self.apply_patches(&patches.0))
            .inspect_err(|_| self.give_back(&blocks))
    }

    /// The writes that put the promise at `id` back into the lists `left` it was taken out of, at their ends. A list
    /// without room is moved into a block of the game's heap, which `blocks` gets.
    fn promise_back(
        &self,
        p: &PromiseLayout,
        all: &PointerList,
        id: u64,
        left: &[u64],
        blocks: &mut Vec<u64>,
    ) -> Result<Patches, MoveError> {
        let bytes = self.process.read_bytes(id, p.size as usize)?;
        let mut lists = self.promise_lists(p, all, &bytes)?;
        lists.retain(|list| left.contains(&list.header()));
        // Someone who left football has a list no more.
        if lists.len() != left.len() {
            return Err(MoveError::NoPromise);
        }
        let mut patches = Patches::default();
        for list in lists {
            let elements = list.elements(&self.process)?;
            if !elements.contains(&id) {
                self.insert_in_list(&list, &elements, elements.len(), id, &mut patches, blocks)?;
            }
        }
        Ok(patches)
    }

    /// The lists that hold the promise at `id`, and its place in each.
    fn holding(&self, p: &PromiseLayout, all: &PointerList, id: u64) -> Result<Vec<(PointerList, usize)>, MoveError> {
        let bytes = self.process.read_bytes(id, p.size as usize)?;
        let mut held = Vec::new();
        for list in self.promise_lists(p, all, &bytes)? {
            let place = list.elements(&self.process)?.iter().position(|&at| at == id);
            held.extend(place.map(|place| (list, place)));
        }
        Ok(held)
    }

    /// The lists a promise of `bytes` belongs in: those of who gave it, of whom it was given to, of the person it is
    /// about where there is one, and `all`, the game's own.
    fn promise_lists(&self, p: &PromiseLayout, all: &PointerList, bytes: &[u8]) -> Result<Vec<PointerList>, MoveError> {
        let mut people = vec![u64_at(bytes, p.giver), u64_at(bytes, p.receiver)];
        // Two people and the game's own list are three; a fourth is that of the person its value names by his row.
        if u32_at(bytes, p.holders) > 3 {
            let row = u32_at(bytes, p.value) as usize;
            people.extend(self.table("PERSON").and_then(|people| people.get(row).copied()));
        }
        let mut lists = Vec::new();
        for him in people.into_iter().filter(|&him| is_user_pointer(him)) {
            lists.extend(self.promise_list(him)?);
        }
        lists.push(*all);
        Ok(lists)
    }

    /// The game's list of every promise.
    fn every_promise(&self, p: &PromiseLayout) -> Result<PointerList, MoveError> {
        let manager = objects_of(self, &p.manager_class).into_iter().next().ok_or(MoveError::NoPeople)?;
        self.list_of_promises(manager + p.manager_list)
    }

    /// The list of promises of the person the game points at with `him` (see [`Session::person_pointer`]), or None for one
    /// without a record of them, as someone who has left football is.
    fn promise_list(&self, him: u64) -> Result<Option<PointerList>, MoveError> {
        if self.left_football(him).is_some() {
            return Ok(None);
        }
        let p = &self.layout.player;
        let block = him - (p.identity() - p.person_block);
        let record = self.process.read_u64(block + self.person_layout()?.promises)?;
        is_user_pointer(record).then(|| self.list_of_promises(record)).transpose()
    }

    fn list_of_promises(&self, header: u64) -> Result<PointerList, MoveError> {
        if self.process.read_bytes(header, 24)?.iter().all(|&byte| byte == 0) {
            return PointerList::read_or_empty(&self.process, header)?.ok_or(MoveError::NoPeople);
        }
        PointerList::read_up_to(&self.process, header, MOST_PROMISES)?.ok_or(MoveError::NoPeople)
    }

    /// The promise of `bytes` at `at`, as the person the game points at with `him` sees it. None for a kind the game shows
    /// nowhere.
    fn promise_at(
        &self,
        p: &PromiseLayout,
        him: u64,
        at: u64,
        bytes: &[u8],
        competitions: &Competitions,
    ) -> Option<Promise> {
        let about = about(u16_at(bytes, p.kind))?;
        let (giver, receiver) = (u64_at(bytes, p.giver), u64_at(bytes, p.receiver));
        let given = giver == him && receiver != him;
        let other = Some(if given { receiver } else { giver }).filter(|&other| is_user_pointer(other));
        let other = other.and_then(|other| self.person_at(other));
        let day = |offset: u64| {
            let raw = u32_at(bytes, offset);
            FmDate::from_raw(raw as u16, (raw >> 16) as u16)
        };
        let state = match (bytes[p.settled as usize], bytes[p.result as usize]) {
            (0, _) => PromiseState::Open,
            (_, KEPT) => PromiseState::Kept,
            _ => PromiseState::Broken,
        };
        let row = OF_COMPETITION.contains(&about).then(|| u32_at(bytes, p.value) as usize);
        Some(Promise {
            id: at,
            about,
            competition: row.and_then(|row| self.competition_named(row, competitions)),
            given,
            other_uid: other.as_ref().map(|(uid, _)| *uid),
            other: other.and_then(|(_, name)| name),
            from: day(p.first),
            until: day(p.last),
            state,
        })
    }

    /// The name of the competition at `row` of the game's table of them.
    fn competition_named(&self, row: usize, competitions: &Competitions) -> Option<String> {
        let competitions = competitions.get_or_init(|| self.table("COMP").unwrap_or_default());
        let at = *competitions.get(row).filter(|&&at| is_user_pointer(at))?;
        let name = self.process.read_u64(at + self.layout.competition.as_ref()?.name).ok()?;
        read_fm_string(&self.process, name)
    }

    fn promise_layout(&self) -> Result<&PromiseLayout, MoveError> {
        self.layout.promise.as_ref().ok_or(MoveError::NoPeople)
    }
}

/// What a promise of `kind` is about.
fn about(kind: u16) -> Option<&'static str> {
    ABOUT.iter().find(|(_, kinds)| kinds.contains(&kind)).map(|(about, _)| *about)
}

fn u16_at(bytes: &[u8], offset: u64) -> u16 {
    let at = offset as usize;
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], offset: u64) -> u32 {
    let at = offset as usize;
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

fn u64_at(bytes: &[u8], offset: u64) -> u64 {
    let at = offset as usize;
    u64::from_le_bytes(bytes[at..at + 8].try_into().expect("8 bytes"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_is_about_one_thing() {
        let mut seen = std::collections::HashSet::new();
        for (about, kinds) in ABOUT {
            assert!(kinds.iter().all(|kind| seen.insert(*kind)), "{about}");
        }
        assert_eq!(about(206), Some("training_facilities"));
        // The game's own notes, which it shows nowhere.
        assert_eq!(about(9), None);
        for about in OF_COMPETITION {
            assert!(ABOUT.iter().any(|(key, _)| key == about), "{about}");
        }
    }

    /// A promise of a manager to a player, in memory of the test's own as the game lays it out (see `Session::over`):
    /// Windows only.
    #[cfg(windows)]
    #[test]
    fn a_promise_is_put_off_kept_and_taken_away() {
        use crate::edit::Entity;
        use crate::session::Blocks;
        use fmlibre_mem::Process;

        let memory = Blocks::new(9);
        let process = Process::open_read_write(std::process::id()).expect("the test opens its own process");
        let session = Session::over(process, crate::layout_for(27).expect("FM27 layout"));
        let p = session.promise_layout().expect("promises are placed").clone();
        let l = session.person_layout().expect("people are placed").clone();
        let day = |number| FmDate::from_number(number).expect("a day");
        let today = day(20270721);

        // Two people, each with a list of promises, and the game's own list, which holds two.
        let (uid, me) = (18_010_782u32, memory.at(0));
        let person = |block: u64| memory.at(block) + session.layout.player.person_block;
        session.put(me + session.layout.player.uid, &uid.to_le_bytes());
        let target = Target { entity: Entity::Player, uid, address: me, shift: 0 };
        let (promise, other) = (memory.at(5), memory.at(6));
        let lay_out = |header: u64, buffer: u64, held: &[u64]| {
            for (index, &at) in (0u64..).zip(held) {
                session.put_pointer(buffer + 8 * index, at);
            }
            let end = buffer + 8 * held.len() as u64;
            for (at, value) in [(0, buffer), (8, end), (16, end)] {
                session.put_pointer(header + at, value);
            }
        };
        for (block, list) in [(0, 2), (1, 3)] {
            session.put_pointer(person(block) + l.promises, memory.at(list));
            lay_out(memory.at(list), memory.at(list) + 0x40, &[promise]);
        }
        lay_out(memory.at(4), memory.at(4) + 0x40, &[other, promise]);
        let lay_out_promise = |holders: u32| {
            session.put(promise + p.holders, &holders.to_le_bytes());
            session.put_pointer(promise + p.giver, person(1));
            session.put_pointer(promise + p.receiver, person(0));
            // 21 May 2029, with a mark above the day.
            session.put(promise + p.first, &[198, 0x02, 0xEB, 0x07]);
            session.put(promise + p.last, &[141, 0x04, 0xED, 0x07]);
            session.put(promise + p.kind, &206u16.to_le_bytes());
        };
        lay_out_promise(3);
        let all = || session.list_of_promises(memory.at(4)).expect("the game's list");
        let change = |edit: PromiseEdit| session.promise_change(&p, &all(), &target, promise, edit, today);
        let edit = |edit: PromiseEdit| {
            let (before, patches) = change(edit)?;
            session.write_patches(&patches.0)?;
            Ok::<_, MoveError>(before)
        };
        let read = || session.promises(&target).expect("his promises");
        let held = || [2, 3, 4].map(|list| session.list_of_promises(memory.at(list)).expect("a list").len());

        let first = read().remove(0);
        assert_eq!((first.about, first.given, first.state), ("training_facilities", false, PromiseState::Open));
        assert_eq!((first.from, first.until), (Some(day(20270717)), Some(day(20290521))));

        // Put off: the mark above the day stays.
        edit(PromiseEdit::Until(day(20300630))).expect("put off");
        assert_eq!(read()[0].until, Some(day(20300630)));
        assert_eq!(session.process.read_bytes(promise + p.last, 2).expect("the day"), [181, 0x04]);
        for refused in [20270720, 20371231] {
            assert!(matches!(change(PromiseEdit::Until(day(refused))), Err(MoveError::PromiseDay { .. })), "{refused}");
        }

        // Taken away from all three lists, and put back at their ends: into those alone.
        let left: Vec<u64> =
            session.holding(&p, &all(), promise).expect("the lists").iter().map(|(list, _)| list.header()).collect();
        assert_eq!(left, [memory.at(3), memory.at(2), memory.at(4)]);
        edit(PromiseEdit::Remove).expect("taken away");
        assert_eq!((read(), held()), (vec![], [0, 0, 1]));
        assert!(matches!(change(PromiseEdit::Keep), Err(MoveError::NoPromise)));
        let back = |left: &[u64]| session.promise_back(&p, &all(), promise, left, &mut Vec::new());
        assert!(matches!(back(&[left.as_slice(), &[7]].concat()), Err(MoveError::NoPromise)), "a list is gone");
        assert_eq!(back(&left[..1]).expect("there is room").0.len(), back(&left).expect("there is room").0.len() / 3);
        session.write_patches(&back(&left).expect("there is room").0).expect("the writes");
        assert_eq!((read().len(), held()), (1, [1, 1, 2]));

        // Kept, from today on: it is over, so its day stays.
        edit(PromiseEdit::Keep).expect("kept");
        assert_eq!((read()[0].state, read()[0].until), (PromiseState::Kept, Some(today)));
        assert!(matches!(change(PromiseEdit::Until(day(20280101))), Err(MoveError::PromiseDay { .. })));

        // Held once more than the editor finds: left alone.
        lay_out_promise(4);
        assert!(matches!(change(PromiseEdit::Remove), Err(MoveError::HeldPromise)));
    }
}
