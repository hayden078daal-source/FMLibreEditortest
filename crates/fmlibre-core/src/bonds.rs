//! Whom a person likes and dislikes: clubs, other people, and the human manager among them; and whether he still plays
//! for his country.
//!
//! These are entries of a person's list of relations, as his nationalities and trainings are (see `relations.rs`), of a
//! player and of a member of staff alike. One points at a club or at another person's block and says how strong the tie
//! is, 1 to 100, and why: as a supporter or a player of the club, or for a person as his father, his friend, his manager
//! and so on. There is a kind for those he likes and one for those he does not, so the editor gives a strength below 0
//! for the latter, as the game does where it words them: 76 and up "Very Close", 51 "Close", 11 "Acquaintance", and
//! below 0 "Distant", "Adversary" and "Rival". What the game's page calls his relationship with you is his tie to the
//! human manager. It lists the clubs and people of strength 50 and up as favoured (docs/recon/fm27-people.md).
//!
//! A person who no longer plays for his country has an entry of another kind, which points at nothing.

use fmlibre_mem::is_user_pointer;
use serde::{Deserialize, Serialize};

use crate::clubs::ClubSummary;
use crate::edit::{Entity, Target};
use crate::relations::{ListChange, RelationList};
use crate::rtti::{class_of, mangled};
use crate::session::Session;
use crate::text::{display_name, read_fm_string, read_name_entry};
use crate::transfer::{MoveError, Patches};

/// The strongest tie, for and against.
pub const MOST_STRENGTH: i16 = 100;

/// The relation of someone retired from international football, which has no target.
const RETIRED: (u8, u8) = (0, 10);

/// The byte after the strength: as the ties of the game's own database have it. Those the game makes in a career have 0
/// there, and fade.
const LASTING: u8 = 0x4F;

/// The classes of the short records the game keeps of people who have left football: their names as entries of the tables
/// of names, or as texts of their own.
const LEFT_WITH_ENTRIES: &str = "db::RETIRED_PERSON_NAME_POINTERS";
const LEFT_WITH_TEXTS: &str = "db::RETIRED_PERSON_NAME_STRINGS";

/// What a tie is to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BondKind {
    Club,
    Person,
}

impl BondKind {
    /// The game's code for the kind of target, and for the relation to one he likes and one he does not.
    fn codes(self) -> (u8, u8, u8) {
        match self {
            BondKind::Club => (1, 3, 4),
            BondKind::Person => (3, 1, 2),
        }
    }

    /// The most the game's code for why he likes one goes to: for a club as a supporter, player, manager or member of
    /// staff; for a person as his parent, brother or sister, child, relative, team-mate, manager, player, member of
    /// staff, idol, friend, or youth staff.
    pub fn reasons(self) -> u8 {
        match self {
            BondKind::Club => 4,
            BondKind::Person => 11,
        }
    }

    /// The kind of tie and whether it is for or against, of an entry with the codes `target` and `relation`.
    fn read(target: u8, relation: u8) -> Option<(Self, bool)> {
        [BondKind::Club, BondKind::Person].into_iter().find_map(|kind| {
            let (code, liked, disliked) = kind.codes();
            (code == target && (relation == liked || relation == disliked)).then_some((kind, relation == liked))
        })
    }
}

/// A club or a person someone likes or dislikes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bond {
    pub kind: BondKind,
    /// Which one it is, among those he has: where the club is, or the other person's block.
    #[serde(rename = "id")]
    pub at: u64,
    /// `u32::MAX` for a person who has left football since the save was loaded.
    pub uid: u32,
    pub name: Option<String>,
    /// 1 to 100 for one he likes, below 0 for one he does not.
    pub strength: i16,
    /// Why, by the game's code (see [`BondKind::reasons`]); 0 for one he does not like.
    pub reason: u8,
}

/// What a tie is set to: a club, or the person `target` finds.
#[derive(Debug, Clone, Copy)]
pub enum BondTo<'a> {
    Club(&'a ClubSummary),
    Person(&'a Target),
}

/// A person's tie before and after a change: none before for one added, none after for one taken away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BondSet {
    pub person: Target,
    pub before: Option<Bond>,
    pub after: Option<Bond>,
}

/// A change of whether a player still plays for his country.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InternationalSet {
    pub person: Target,
    pub retired: bool,
}

impl Session {
    /// The clubs and people `person`, a player or a member of staff, likes and dislikes, as his list has them.
    pub fn bonds(&self, person: &Target) -> Result<Vec<Bond>, MoveError> {
        let Some(list) = self.relations_of(person)? else {
            return Ok(Vec::new());
        };
        Ok(list.entries.iter().filter_map(|entry| self.bond_at(entry)).collect())
    }

    /// Whether `person` has retired from international football.
    pub fn retired_from_internationals(&self, person: &Target) -> Result<bool, MoveError> {
        Ok(self.relations_of(person)?.is_some_and(|list| self.retirement_in(&list).is_some()))
    }

    /// Sets how `person` feels about `to`: the strength, below 0 for one he does not like, and why he likes it; None takes
    /// the tie away. Written at once.
    pub fn set_bond(&self, person: &Target, to: BondTo, bond: Option<(i16, u8)>) -> Result<BondSet, MoveError> {
        let (kind, at) = self.bond_target(person, to)?;
        self.put_bond(person, kind, at, bond)
    }

    /// Sets the tie `id` that `person` has already (see [`Bond::at`]), as [`Session::set_bond`] does: to someone who has
    /// left football, too.
    pub fn change_bond(&self, person: &Target, id: u64, bond: Option<(i16, u8)>) -> Result<BondSet, MoveError> {
        let held = self.bonds(person)?.into_iter().find(|held| held.at == id).ok_or(MoveError::GoneBond)?;
        self.put_bond(person, held.kind, held.at, bond)
    }

    /// Puts the tie `done` changed back as it was, whatever the game made of it since.
    pub fn undo_bond(&self, done: &BondSet) -> Result<(), MoveError> {
        let Some(bond) = done.before.as_ref().or(done.after.as_ref()) else {
            return Ok(());
        };
        let before = done.before.as_ref().map(|bond| (bond.strength, bond.reason));
        match self.put_bond(&done.person, bond.kind, bond.at, before) {
            // It is as it was already.
            Ok(_) | Err(MoveError::SameRelation) => Ok(()),
            Err(err) => Err(err),
        }
    }

    /// Has `person` retire from international football, or play for his country again. Refused where he does already.
    pub fn set_international_retirement(&self, person: &Target, retired: bool) -> Result<InternationalSet, MoveError> {
        self.write_relations(&self.international_change(person, retired)?)?;
        Ok(InternationalSet { person: *person, retired })
    }

    /// The change of his list that has `person` retire from international football, or play for his country again.
    fn international_change(&self, person: &Target, retired: bool) -> Result<ListChange, MoveError> {
        let list = self.relations_of(person)?.ok_or(MoveError::RelationsFull)?;
        match (self.retirement_in(&list), retired) {
            (Some(index), false) => Ok(self.entry_removed(&list, index)),
            (None, true) => {
                let r = &self.layout.relation;
                let mut entry = vec![0u8; r.size as usize];
                (entry[r.target_kind as usize], entry[r.relation as usize]) = RETIRED;
                entry[r.value as usize] = 100;
                entry[r.value as usize + 1] = 0xFF;
                entry[r.size as usize - 1] = 0xFF;
                self.entry_added(&list, &entry)
            }
            _ => Err(MoveError::SameRelation),
        }
    }

    /// Takes back a change of whether a player still plays for his country; nothing where he does as before already.
    pub fn undo_international_retirement(&self, done: &InternationalSet) -> Result<(), MoveError> {
        match self.set_international_retirement(&done.person, !done.retired) {
            Ok(_) | Err(MoveError::SameRelation) => Ok(()),
            Err(err) => Err(err),
        }
    }

    /// Writes the tie of `person` to what is at `at`: the entry he has for it, a new one, or none.
    fn put_bond(
        &self,
        person: &Target,
        kind: BondKind,
        at: u64,
        bond: Option<(i16, u8)>,
    ) -> Result<BondSet, MoveError> {
        let (change, done) = self.bond_change(person, kind, at, bond)?;
        self.write_relations(&change)?;
        Ok(done)
    }

    /// The change of his list that makes the tie of `person` to what is at `at` be `bond`, and what it comes to.
    fn bond_change(
        &self,
        person: &Target,
        kind: BondKind,
        at: u64,
        bond: Option<(i16, u8)>,
    ) -> Result<(ListChange, BondSet), MoveError> {
        let r = &self.layout.relation;
        let list = self.relations_of(person)?.ok_or(MoveError::RelationsFull)?;
        let held = list.entries.iter().enumerate().find_map(|(index, entry)| {
            let bond = self.bond_at(entry)?;
            (bond.kind == kind && bond.at == at).then_some((index, bond))
        });
        let entry = bond.map(|(strength, reason)| self.bond_entry(kind, at, strength, reason)).transpose()?;
        let change = match (&held, &entry) {
            (None, None) => return Err(MoveError::SameRelation),
            (Some((index, _)), None) => self.entry_removed(&list, *index),
            (None, Some(entry)) => self.entry_added(&list, entry)?,
            (Some((index, was)), Some(entry)) => {
                if Some((was.strength, was.reason)) == bond {
                    return Err(MoveError::SameRelation);
                }
                let from = r.count as usize;
                let mut patches = Patches::default();
                let address = list.begin() + *index as u64 * r.size + r.count;
                patches.push(address, &list.entries[*index][from..], &entry[from..]);
                ListChange::of(patches)
            }
        };
        let after = entry.as_deref().and_then(|entry| self.bond_at(entry));
        Ok((change, BondSet { person: *person, before: held.map(|(_, bond)| bond), after }))
    }

    /// The bytes of an entry that ties someone to what is at `at`.
    fn bond_entry(&self, kind: BondKind, at: u64, strength: i16, reason: u8) -> Result<Vec<u8>, MoveError> {
        let liked = strength > 0;
        let sound = strength != 0
            && (-MOST_STRENGTH..=MOST_STRENGTH).contains(&strength)
            && if liked { (1..=kind.reasons()).contains(&reason) } else { reason == 0 };
        if !sound {
            return Err(MoveError::UnknownBond);
        }
        let r = &self.layout.relation;
        let mut entry = vec![0u8; r.size as usize];
        entry[r.target as usize..r.target as usize + 8].copy_from_slice(&at.to_le_bytes());
        entry[r.count as usize] = reason;
        let (target, for_one, against_one) = kind.codes();
        entry[r.target_kind as usize] = target;
        entry[r.relation as usize] = if liked { for_one } else { against_one };
        entry[r.value as usize] = strength.unsigned_abs() as u8;
        entry[r.value as usize + 1] = LASTING;
        entry[r.size as usize - 1] = 0xFF;
        Ok(entry)
    }

    /// The club or person `entry` ties someone to, or None for a relation of another kind.
    fn bond_at(&self, entry: &[u8]) -> Option<Bond> {
        let r = &self.layout.relation;
        let (kind, liked) = BondKind::read(entry[r.target_kind as usize], entry[r.relation as usize])?;
        let at = u64::from_le_bytes(entry[r.target as usize..r.target as usize + 8].try_into().ok()?);
        if !is_user_pointer(at) {
            return None;
        }
        let (uid, name) = match kind {
            BondKind::Club => {
                let uid = self.process.read_u32(at + self.layout.club.uid).ok()?;
                let name = self.process.read_u64(at + self.layout.club.name).ok();
                (uid, name.and_then(|text| read_fm_string(&self.process, text)))
            }
            BondKind::Person => self.person_at(at)?,
        };
        let strength = i16::from(entry[r.value as usize]).min(MOST_STRENGTH);
        let reason = if liked { entry[r.count as usize] } else { 0 };
        Some(Bond { kind, at, uid, name, strength: if liked { strength } else { -strength }, reason })
    }

    /// The UID and name of the person whose block is at `block`: a player, a member of staff, or someone the editor lists
    /// nowhere.
    pub(crate) fn person_at(&self, block: u64) -> Option<(u32, Option<String>)> {
        let p = &self.layout.player;
        let at = |offset: u64| block + offset - p.person_block;
        let uid = self.process.read_u32(at(p.uid)).ok()?;
        let pointer = |at: u64| self.process.read_u64(at).ok().filter(|&pointer| is_user_pointer(pointer));
        let entry = |offset: u64| read_name_entry(&self.process, pointer(at(offset))?);
        let names = |common: Option<String>, first: Option<String>, last: Option<String>, full: Option<String>| {
            let named = first.is_some() || last.is_some() || common.is_some() || full.is_some();
            Some((uid, named.then(|| display_name(common, first, last, full.as_ref(), uid))))
        };
        // Someone who has left football: a short record in his place, which holds his names alone.
        let class = class_of(&self.process, &self.plugin, block).unwrap_or_default();
        if let Some(l) = &self.layout.person {
            let at = |offset: u64| pointer(block + offset);
            if class == mangled(LEFT_WITH_ENTRIES) {
                let entry = |offset: u64| read_name_entry(&self.process, at(offset)?);
                return names(None, entry(l.left_first_name), entry(l.left_last_name), None);
            }
            if class == mangled(LEFT_WITH_TEXTS) {
                let text = |offset: u64| read_fm_string(&self.process, at(offset)?);
                return names(None, text(l.left_first_name), text(l.left_last_name), None);
            }
        }
        let full = pointer(at(p.full_name)).and_then(|text| read_fm_string(&self.process, text));
        names(entry(p.common_name), entry(p.first_name), entry(p.last_name), full)
    }

    /// Where the entry is that says that he has retired from international football.
    fn retirement_in(&self, list: &RelationList) -> Option<usize> {
        let r = &self.layout.relation;
        list.entries.iter().position(|e| (e[r.target_kind as usize], e[r.relation as usize]) == RETIRED)
    }

    /// What `to` is and where, checked to be what the game has there, and not the person himself.
    fn bond_target(&self, person: &Target, to: BondTo) -> Result<(BondKind, u64), MoveError> {
        match to {
            BondTo::Club(club) => {
                if self.process.read_u32(club.address + self.layout.club.uid)? != club.uid {
                    return Err(MoveError::WrongTarget);
                }
                Ok((BondKind::Club, club.address))
            }
            BondTo::Person(other) => {
                let block = self.person_block(other)?;
                if block == self.person_block(person)? {
                    return Err(MoveError::WrongTarget);
                }
                Ok((BondKind::Person, block))
            }
        }
    }

    /// Where the person block of `person`, a player or a member of staff, starts: checked to be still theirs.
    pub(crate) fn person_block(&self, person: &Target) -> Result<u64, MoveError> {
        let block = match person.entity {
            Entity::Player => self.layout.player.person_block,
            Entity::Staff => self.layout.staff.person_block,
            _ => return Err(MoveError::WrongTarget),
        };
        let block = person.address + block + person.shift;
        let p = &self.layout.player;
        if self.process.read_u32(block + p.uid - p.person_block)? != person.uid {
            return Err(MoveError::Moved { uid: person.uid });
        }
        Ok(block)
    }

    /// The list of relations of `person`, or None for one without a record of them.
    fn relations_of(&self, person: &Target) -> Result<Option<RelationList>, MoveError> {
        let p = &self.layout.player;
        self.relation_list_at(self.person_block(person)? + p.relations - p.person_block)
    }
}

/// Ties written into people laid out in memory of the test's own as the game lays them out (see `Session::over`):
/// Windows only.
#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::session::Blocks;
    use fmlibre_mem::Process;

    /// Two players and a club, in blocks 0 to 2; the first player's list of relations is in block 3, its entries in
    /// block 4, with room for four.
    struct World {
        memory: Blocks,
        session: Session,
    }

    impl World {
        fn new() -> Self {
            let memory = Blocks::new(6);
            let process = Process::open_read_write(std::process::id()).expect("the test opens its own process");
            let session = Session::over(process, crate::layout_for(27).expect("FM27 layout"));
            let world = Self { memory, session };
            let (p, club) = (&world.session.layout.player, &world.session.layout.club);
            for player in [0, 1] {
                world.session.put(world.memory.at(player) + p.uid, &world.uid(player).to_le_bytes());
            }
            world.session.put(world.memory.at(2) + club.uid, &1736u32.to_le_bytes());
            let (list, entries) = (world.memory.at(3), world.memory.at(4));
            world.session.put_pointer(world.memory.at(0) + p.relations, list);
            for (at, value) in [(0, entries), (8, entries), (16, entries + 64)] {
                world.session.put_pointer(list + at, value);
            }
            world
        }

        fn uid(&self, player: u64) -> u32 {
            [7_458_500, 29_179_241][player as usize]
        }

        fn player(&self, player: u64) -> Target {
            Target { entity: Entity::Player, uid: self.uid(player), address: self.memory.at(player), shift: 0 }
        }

        /// Where the other player's person block is.
        fn other(&self) -> u64 {
            self.memory.at(1) + self.session.layout.player.person_block
        }

        fn set(&self, kind: BondKind, at: u64, bond: Option<(i16, u8)>) -> Result<BondSet, MoveError> {
            let (change, done) = self.session.bond_change(&self.player(0), kind, at, bond)?;
            self.session.write_patches(&change.patches)?;
            Ok(done)
        }

        /// Strength and reason of every tie, in the order of the list.
        fn bonds(&self) -> Vec<(BondKind, u32, i16, u8)> {
            let bonds = self.session.bonds(&self.player(0)).expect("the ties");
            bonds.iter().map(|bond| (bond.kind, bond.uid, bond.strength, bond.reason)).collect()
        }
    }

    #[test]
    fn a_tie_is_added_changed_and_taken_away() {
        let world = World::new();
        assert_eq!(world.bonds(), []);
        let done = world.set(BondKind::Club, world.memory.at(2), Some((80, 1))).expect("a tie");
        assert_eq!((done.before, done.after.map(|bond| bond.strength)), (None, Some(80)));
        world.set(BondKind::Person, world.other(), Some((75, 10))).expect("another");
        assert_eq!(world.bonds(), [(BondKind::Club, 1736, 80, 1), (BondKind::Person, 29_179_241, 75, 10)]);

        // One he comes to dislike: the same entry, with the game's other relation and no reason.
        let done = world.set(BondKind::Club, world.memory.at(2), Some((-60, 0))).expect("a change");
        assert_eq!(done.before.map(|bond| (bond.strength, bond.reason)), Some((80, 1)));
        assert_eq!(world.bonds()[0], (BondKind::Club, 1736, -60, 0));
        let entry = world.session.process.read_bytes(world.memory.at(4), 16).expect("the entry");
        assert_eq!(entry[8..], [0, 0, 1, 4, 60, LASTING, 0, 0xFF]);

        world.set(BondKind::Club, world.memory.at(2), None).expect("taken away");
        assert_eq!(world.bonds(), [(BondKind::Person, 29_179_241, 75, 10)]);
        assert!(matches!(world.set(BondKind::Club, world.memory.at(2), None), Err(MoveError::SameRelation)));
    }

    #[test]
    fn a_tie_out_of_range_is_refused() {
        let world = World::new();
        for bond in [(0, 1), (101, 1), (-101, 0), (50, 5), (50, 0)] {
            let refused = world.set(BondKind::Club, world.memory.at(2), Some(bond));
            assert!(matches!(refused, Err(MoveError::UnknownBond)), "{bond:?}");
        }
        // Nobody is tied to himself.
        let me = world.player(0);
        assert!(matches!(world.session.bond_target(&me, BondTo::Person(&me)), Err(MoveError::WrongTarget)));
        assert_eq!(world.bonds(), []);
    }

    #[test]
    fn retiring_from_international_football_is_an_entry_of_its_own() {
        let world = World::new();
        let me = world.player(0);
        let set = |retired: bool| {
            let change = world.session.international_change(&me, retired)?;
            world.session.write_patches(&change.patches)
        };
        world.set(BondKind::Club, world.memory.at(2), Some((80, 1))).expect("a tie");
        assert!(matches!(set(false), Err(MoveError::SameRelation)));
        set(true).expect("retired");
        assert!(world.session.retired_from_internationals(&me).expect("read"));
        // As the game writes it, and no tie to anyone.
        let entry = world.session.process.read_bytes(world.memory.at(4) + 16, 16).expect("the entry");
        assert_eq!(entry, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 10, 100, 0xFF, 0, 0xFF]);
        assert_eq!(world.bonds().len(), 1);
        set(false).expect("plays again");
        assert!(!world.session.retired_from_internationals(&me).expect("read"));
        assert_eq!(world.bonds(), [(BondKind::Club, 1736, 80, 1)]);
    }
}
