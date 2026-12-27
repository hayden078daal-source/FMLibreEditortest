//! Work permits: which players may not play for want of one, and giving them one.
//!
//! Clubs of some nations play a foreigner only while he has a permit there: in the United Kingdom anyone but the British
//! and the Irish, in Austria, Denmark, Norway and Switzerland anyone but Europeans, in Australia and South Africa
//! everyone from elsewhere. Who is foreign and who is European goes by the nation's terms (see `nation_terms.rs`). A player without one is marked "Wp" in the game's lists, "Work Permit Expired", and does not
//! play. The game gives it as it makes a transfer; a move the editor makes at once goes past that, so the editor gives
//! it too.
//!
//! A permit is a record in the transfer manager's list of them, `(begin, end, capacity)` of pointers sorted by the
//! player's row among the game's people: the nation it is for, his row, the matches he played and missed since, and the
//! day it was given where it holds for a year only (those given to a club as an exception; an ordinary one has no day).
//! A flag of the player's own says that he has one (see [`crate::profile::PlayerLayout::made_by_game`], the byte that
//! holds it). The game looks for the record, so the flag alone gives him nothing. Those a tie exempts need none (see
//! [`crate::Tie::WorkPermit`]).

use serde::Serialize;

use crate::clubs::ClubSummary;
use crate::date::FmDate;
use crate::edit::Kind;
use crate::nation_terms::LeagueTerms;
use crate::players::{PlayerSummary, club_uid_of_team};
use crate::profile::PermitLayout;
use crate::relations::Tie;
use crate::session::Session;
use crate::transfer::{MoveError, Patches, PointerList, removal_patches};

/// The flag of a player with a work permit, in the byte of flags that says whether the game made him.
const HAS_PERMIT: u8 = 0x04;

/// The nations of the United Kingdom, by UID: England, Northern Ireland, Scotland and Wales. A permit for one is good in
/// all of them.
const UNITED_KINGDOM: [u32; 4] = [765, 785, 793, 801];

/// The nations whose clubs need a permit for a foreigner, by UID, and whether a European plays there without one: as the
/// game gave them out on a save of July 2027, where of the foreigners at their clubs those had one whom this leaves
/// without another way, and the others had not. New Zealand gives some too, but not to all.
const NATIONS: [(u32, bool); 11] = [
    (765, false),
    (785, false),
    (793, false),
    (801, false),
    // Austria, Denmark, Norway, Switzerland and Ireland.
    (755, true),
    (764, true),
    (786, true),
    (798, true),
    (789, true),
    // South Africa and Australia.
    (45, false),
    (1435, false),
];

/// A permit that is not for an ordinary player holds this many days after the one it was given on.
const DAYS_HELD: i64 = 364;

/// The day of a permit that holds for good: day 1 of 1900, as the game writes a date that is not set.
const FOR_GOOD: [u8; 4] = [0x01, 0x00, 0x6C, 0x07];

/// The most permits the editor takes the manager's list to hold.
const MOST_PERMITS: u64 = 65_536;

/// Whether a player may play for a club as far as work permits go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PermitState {
    /// The club's nation asks him for none, or a tie exempts him.
    NotNeeded,
    Has,
    /// He needs one and has none: he may not play.
    Lacks,
}

/// A permit for a player who needs one, before it is given: whose it is, and the nation it is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PermitPlan {
    person: Person,
    /// The nation, by UID and where it is.
    nation: u32,
    nation_at: u64,
}

impl PermitPlan {
    /// The UID of the player it is for.
    pub(crate) fn player(&self) -> u32 {
        self.person.uid
    }
}

/// A player, as his permits are looked up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Person {
    uid: u32,
    address: u64,
    shift: u64,
}

impl From<&PlayerSummary> for Person {
    fn from(player: &PlayerSummary) -> Self {
        Self { uid: player.uid, address: player.address, shift: player.shift }
    }
}

/// A permit given to a player, or one he had for another nation made out for this one: what undoing it takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermitSet {
    person: Person,
    /// The nation it is for, by UID.
    nation: u32,
    /// The record's bytes before, for one he had.
    was: Option<Vec<u8>>,
}

impl PermitSet {
    /// The UID of the player it was given to.
    pub fn player(&self) -> u32 {
        self.person.uid
    }

    /// The UID of the nation it is for.
    pub fn nation(&self) -> u32 {
        self.nation
    }
}

/// A permit of a player's: its place in the manager's list, and the record.
struct Permit {
    index: usize,
    at: u64,
    bytes: Vec<u8>,
}

/// Whether a club whose nation has `terms`, and lets Europeans play without a permit or not, needs one for a player of
/// `nations`, his first nationality and the others.
fn needs_one(terms: &LeagueTerms, europeans_free: bool, nations: &[u32]) -> bool {
    !nations.iter().any(|&uid| terms.is_own(uid) || (europeans_free && terms.is_european(uid, false)))
}

/// Whether a permit for the nation `permit` is good at a club of the nation `club`.
fn good_for(permit: u32, club: u32) -> bool {
    permit == club || (UNITED_KINGDOM.contains(&permit) && UNITED_KINGDOM.contains(&club))
}

/// The day the permit in `bytes` was given on, where it holds for a year from it; none for one that holds for good.
fn given_on(p: &PermitLayout, bytes: &[u8]) -> Option<FmDate> {
    let day = p.given as usize;
    FmDate::from_number(Kind::Date.decode(&bytes[day..day + 4]))
}

/// Whether the permit in `bytes` holds on `today`.
fn holds(p: &PermitLayout, bytes: &[u8], today: Option<FmDate>) -> bool {
    given_on(p, bytes).zip(today).is_none_or(|(given, today)| today <= given.plus_days(DAYS_HELD))
}

impl Session {
    /// Whether the editor can give a player a work permit on this build of the game.
    pub fn gives_permits(&self) -> bool {
        self.permit_layout().is_some() && self.takes_heap_blocks()
    }

    fn permit_layout(&self) -> Option<&PermitLayout> {
        self.layout.transfers.as_ref()?.permits.as_ref()
    }

    /// The UID of the club `player` plays for now, which the game may have moved him to since he was read; none for one
    /// without a club.
    pub fn plays_for(&self, player: &PlayerSummary) -> Option<u32> {
        let p = &self.layout.player;
        let team = self.process.read_u64(player.address + p.at(p.team, player.shift)).ok()?;
        club_uid_of_team(&self.process, &self.layout, team)
    }

    /// Whether `player` may play for a club of the nation `nation`, by UID, as far as work permits go; none where the
    /// editor does not know this build's.
    pub fn permit_state(&self, player: &PlayerSummary, nation: u32) -> Option<PermitState> {
        let p = self.permit_layout()?;
        let Some(&(_, europeans_free)) = NATIONS.iter().find(|&&(uid, _)| uid == nation) else {
            return Some(PermitState::NotNeeded);
        };
        let terms = self.league_terms(nation);
        if !terms.are_known() {
            return None;
        }
        let ties = self.relations(player).ok()?;
        let of = |tie: Tie| ties.iter().filter(move |held| held.tie == tie).map(|held| held.target_uid);
        let nations: Vec<u32> = player.nation_uid.into_iter().chain(of(Tie::Nationality)).collect();
        if !needs_one(&terms, europeans_free, &nations) || of(Tie::WorkPermit).any(|exempt| good_for(exempt, nation)) {
            return Some(PermitState::NotNeeded);
        }
        let person = Person::from(player);
        if !self.has_permit_flag(person)? {
            return Some(PermitState::Lacks);
        }
        let today = self.game_date();
        let held = self.permits(p, person).ok()?;
        let good = held.iter().any(|permit| {
            self.permit_nation(p, permit).is_some_and(|uid| good_for(uid, nation)) && holds(p, &permit.bytes, today)
        });
        Some(if good { PermitState::Has } else { PermitState::Lacks })
    }

    /// Gives `player` the work permit he needs to play for `club`, as the game does when it makes his transfer; none
    /// where he needs none, or has one.
    pub fn give_permit(&self, player: &PlayerSummary, club: &ClubSummary) -> Result<Option<PermitSet>, MoveError> {
        self.permit_for(player, club.address).map(|plan| self.grant(&plan)).transpose()
    }

    /// The work permit `player` lacks to play for the club at `club`; none where he needs none, has one, or the editor
    /// cannot give one.
    pub(crate) fn permit_for(&self, player: &PlayerSummary, club: u64) -> Option<PermitPlan> {
        if !self.gives_permits() {
            return None;
        }
        let nation_at = self.process.read_u64(club + self.layout.club.nation?).ok()?;
        let nation = self.process.read_u32(nation_at + self.layout.nation.uid).ok()?;
        (self.permit_state(player, nation)? == PermitState::Lacks).then(|| PermitPlan {
            person: player.into(),
            nation,
            nation_at,
        })
    }

    /// Gives the permit `plan` is for. One the player had for another nation is made out for this one.
    pub(crate) fn grant(&self, plan: &PermitPlan) -> Result<PermitSet, MoveError> {
        let &PermitPlan { person, nation, nation_at } = plan;
        let p = self.permit_layout().ok_or(MoveError::NoTransfers)?;
        let today = self.game_date().ok_or(MoveError::NoDate)?;
        let row = self.person_row(p, person)?;
        let bytes = record(p, nation_at, row, today);
        let flag = self.permit_flag(person)?;
        let raised = |patches: &mut Patches, byte: u8| patches.push(flag, [byte], [byte | HAS_PERMIT]);
        let byte = self.process.read_bytes(flag, 1)?[0];

        // One he had for a nation he no longer plays in: the same record, made out anew. The game keeps those with a day
        // in another list too, by that day, so one of them is left alone.
        let old = self.permits(p, person)?.into_iter().find(|permit| given_on(p, &permit.bytes).is_none());
        if let Some(old) = old {
            let mut patches = Patches::default();
            patches.push(old.at, old.bytes.clone(), bytes);
            raised(&mut patches, byte);
            self.apply_patches(&patches.0)?;
            return Ok(PermitSet { person, nation, was: Some(old.bytes) });
        }

        let mut blocks = Vec::new();
        let result = self.new_permit(p, row, &bytes, &mut blocks).and_then(|mut patches| {
            raised(&mut patches, byte);
            self.apply_patches(&patches.0)
        });
        if let Err(err) = result {
            self.give_back(&blocks);
            return Err(err);
        }
        Ok(PermitSet { person, nation, was: None })
    }

    /// Takes the permit `done` gave away again, whatever the game counted on it since; the record stays where it is, out
    /// of the list. Nothing when he has it no more.
    pub fn undo_permit(&self, done: &PermitSet) -> Result<(), MoveError> {
        let Some(p) = self.permit_layout() else {
            return Ok(());
        };
        let held = self.permits(p, done.person)?;
        let given = held.iter().find(|permit| self.permit_nation(p, permit) == Some(done.nation));
        let Some(given) = given else {
            return Ok(());
        };
        let mut patches = Patches::default();
        if let Some(was) = &done.was {
            patches.push(given.at, given.bytes.clone(), was.clone());
        } else {
            let list = self.permit_list(p)?;
            removal_patches(&list, given.index, &list.elements(&self.process)?, &mut patches);
            if held.len() == 1 {
                let flag = self.permit_flag(done.person)?;
                let byte = self.process.read_bytes(flag, 1)?[0];
                patches.push(flag, [byte], [byte & !HAS_PERMIT]);
            }
        }
        self.apply_patches(&patches.0)
    }

    /// The writes that put a permit of `bytes`, of the person at `row`, in its place in the manager's list. Its record,
    /// and a longer list where the list is full, go into blocks of the game's heap taken now.
    fn new_permit(
        &self,
        p: &PermitLayout,
        row: u32,
        bytes: &[u8],
        blocks: &mut Vec<u64>,
    ) -> Result<Patches, MoveError> {
        let list = self.permit_list(p)?;
        let elements = list.elements(&self.process)?;
        let index = self.place_of(p, &elements, row)?;
        let made = self.heap_block(p.size as usize)?;
        blocks.push(made);
        self.process.write_bytes(made, bytes)?;
        let mut patches = Patches::default();
        self.insert_in_list(&list, &elements, index, made, &mut patches, blocks)?;
        Ok(patches)
    }

    /// The permits of `person`, of the manager's list.
    fn permits(&self, p: &PermitLayout, person: Person) -> Result<Vec<Permit>, MoveError> {
        let row = self.person_row(p, person)?;
        let elements = self.permit_list(p)?.elements(&self.process)?;
        let after = self.place_of(p, &elements, row)?;
        let mut found = Vec::new();
        for index in (0..after).rev() {
            let bytes = self.process.read_bytes(elements[index], p.size as usize)?;
            if row_of(p, &bytes) != row {
                break;
            }
            found.push(Permit { index, at: elements[index], bytes });
        }
        Ok(found)
    }

    /// The transfer manager's list of permits; empty in a save without any. Read also where the editor cannot give one
    /// (see [`Session::gives_permits`]).
    fn permit_list(&self, p: &PermitLayout) -> Result<PointerList, MoveError> {
        let layout = self.layout.transfers.as_ref().ok_or(MoveError::NoTransfers)?;
        let header = self.transfer_manager(layout)? + p.list;
        let list = match PointerList::read_up_to(&self.process, header, MOST_PERMITS)? {
            None => PointerList::read_or_empty(&self.process, header)?,
            found => found,
        };
        list.ok_or(MoveError::NoTransfers)
    }

    /// Where a permit of the person at `row` goes among `elements`, the list's, which are in the order of their rows:
    /// after every one of a row no greater.
    fn place_of(&self, p: &PermitLayout, elements: &[u64], row: u32) -> Result<usize, MoveError> {
        let (mut from, mut to) = (0, elements.len());
        while from < to {
            let middle = from + (to - from) / 2;
            if self.process.read_u32(elements[middle] + p.row)? as i32 <= row as i32 {
                from = middle + 1;
            } else {
                to = middle;
            }
        }
        Ok(from)
    }

    fn permit_nation(&self, p: &PermitLayout, permit: &Permit) -> Option<u32> {
        let at = p.nation as usize;
        let nation = u64::from_le_bytes(permit.bytes[at..at + 8].try_into().expect("8 bytes"));
        self.process.read_u32(nation + self.layout.nation.uid).ok()
    }

    /// Where `person` is among the game's people, which a permit names him by.
    fn person_row(&self, p: &PermitLayout, person: Person) -> Result<u32, MoveError> {
        Ok(self.process.read_u32(person.address + self.layout.player.at(p.player_row, person.shift))?)
    }

    fn permit_flag(&self, person: Person) -> Result<u64, MoveError> {
        let flags = self.layout.player.made_by_game.ok_or(MoveError::NoTransfers)?;
        Ok(person.address + self.layout.player.at(flags, person.shift))
    }

    fn has_permit_flag(&self, person: Person) -> Option<bool> {
        let byte = self.process.read_bytes(self.permit_flag(person).ok()?, 1).ok()?[0];
        Some(byte & HAS_PERMIT != 0)
    }
}

/// The row in the permit `bytes`.
fn row_of(p: &PermitLayout, bytes: &[u8]) -> u32 {
    let at = p.row as usize;
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

/// An ordinary permit for the nation at `nation`, of the person at `row`, given on `today`: with no matches played or
/// missed yet, and for good.
fn record(p: &PermitLayout, nation: u64, row: u32, today: FmDate) -> Vec<u8> {
    let mut bytes = vec![0u8; p.size as usize];
    let mut put = |at: u64, value: &[u8]| bytes[at as usize..at as usize + value.len()].copy_from_slice(value);
    put(p.nation, &nation.to_le_bytes());
    put(p.row, &row.to_le_bytes());
    put(p.year, &today.year.to_le_bytes());
    put(p.given, &FOR_GOOD);
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGLAND: u32 = 765;
    const SCOTLAND: u32 = 793;
    const SWITZERLAND: u32 = 798;
    const SPAIN: u32 = 796;
    const BRAZIL: u32 = 1651;

    #[test]
    fn who_needs_a_permit_goes_by_the_nation_of_the_club() {
        // In England a Spaniard needs one, though a European there; a Scot and a Brazilian with an English passport do
        // not.
        let england = LeagueTerms::test(ENGLAND, &[SCOTLAND], &[SPAIN]);
        let needed = |nations: &[u32]| needs_one(&england, false, nations);
        assert!(needed(&[SPAIN]) && needed(&[BRAZIL, SPAIN]));
        assert!(!needed(&[SCOTLAND]) && !needed(&[BRAZIL, ENGLAND]));
        // In Switzerland a Brazilian and an Englishman do, a Spaniard does not.
        let switzerland = LeagueTerms::test(SWITZERLAND, &[], &[SPAIN]);
        let needed = |nations: &[u32]| needs_one(&switzerland, true, nations);
        assert!(needed(&[BRAZIL]) && needed(&[ENGLAND]));
        assert!(!needed(&[SPAIN]) && !needed(&[BRAZIL, SPAIN]) && !needed(&[SWITZERLAND]));
    }

    #[test]
    fn a_permit_for_one_british_nation_is_good_in_the_others() {
        assert!(good_for(ENGLAND, SCOTLAND));
        assert!(!good_for(SWITZERLAND, ENGLAND));
        assert!(good_for(SWITZERLAND, SWITZERLAND));
    }

    #[test]
    fn an_exceptional_permit_holds_for_a_year() {
        let p = layout();
        let day = |number| FmDate::from_number(number).expect("a day");
        let mut permit = record(&p, 0x1_2345, 7, day(20270709));
        assert_eq!(permit.len(), 0x18);
        assert!(holds(&p, &permit, Some(day(20990101))));
        // Given on 2 September 2026, as Edvin Austbø's was.
        permit[p.given as usize..p.given as usize + 4].copy_from_slice(&[0xF5, 0x00, 0xEA, 0x07]);
        assert!(holds(&p, &permit, Some(day(20270901))));
        assert!(!holds(&p, &permit, Some(day(20270902))));
    }

    fn layout() -> PermitLayout {
        crate::profile::windows_layout().transfers.and_then(|t| t.permits).expect("the Windows layout places permits")
    }

    /// Players given permits in a list laid out in memory of the test's own as the game lays it out (see
    /// `Session::over`): Windows only.
    #[cfg(windows)]
    #[test]
    fn a_permit_goes_where_its_row_is_and_comes_out_again() {
        use crate::session::Blocks;
        use fmlibre_mem::Process;

        let memory = Blocks::new(12);
        let process = Process::open_read_write(std::process::id()).expect("the test opens its own process");
        let session = Session::over(process, crate::layout_for(27).expect("FM27 layout"));
        let p = layout();
        let (nations, header, list) = (memory.at(0), memory.at(1), memory.at(2));
        session.put(nations + session.layout.nation.uid, &ENGLAND.to_le_bytes());
        let today = FmDate::from_number(20270709).expect("a day");
        for (index, row) in (0u64..).zip([3u32, 8, 8, 21]) {
            let at = memory.at(3 + index);
            session.put(at, &record(&p, nations, row, today));
            session.put_pointer(list + 8 * index, at);
        }
        for (at, value) in [(0, list), (8, list + 32), (16, list + 48)] {
            session.put_pointer(header + at, value);
        }
        let read = || PointerList::read(&session.process, header).expect("memory").expect("a list");
        let rows = || {
            let elements = read().elements(&session.process).expect("the list");
            elements.iter().map(|&at| session.process.read_u32(at + p.row).expect("a row")).collect::<Vec<_>>()
        };
        let elements = read().elements(&session.process).expect("the list");
        for (row, index) in [(1, 0), (3, 1), (8, 3), (9, 3), (30, 4)] {
            assert_eq!(session.place_of(&p, &elements, row).expect("a place"), index, "row {row}");
        }

        // One of row 9 goes before the last, in the room the list has.
        let made = memory.at(8);
        session.put(made, &record(&p, nations, 9, today));
        let mut patches = Patches::default();
        session.insert_in_list(&read(), &elements, 3, made, &mut patches, &mut Vec::new()).expect("there is room");
        session.write_patches(&patches.0).expect("the writes");
        assert_eq!(rows(), [3, 8, 8, 9, 21]);

        // And out again, whatever came after it.
        let mut patches = Patches::default();
        removal_patches(&read(), 3, &read().elements(&session.process).expect("the list"), &mut patches);
        session.write_patches(&patches.0).expect("the writes");
        assert_eq!(rows(), [3, 8, 8, 21]);
    }
}
