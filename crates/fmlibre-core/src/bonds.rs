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

/// The byte after the strength, as the ties of the game's own database have it. Those the game makes in a career have 0
/// there, and fade. A tie the editor sets lasts.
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
    /// Which one it is, among those he has: where the game points at the club, or at the other person.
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
    /// The entry he had for it, as the game had it.
    was: Option<Vec<u8>>,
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

    /// Puts the tie `done` changed back as it was, whatever the game made of it since. Refused where the club or person
    /// it was to is there no more.
    pub fn undo_bond(&self, done: &BondSet) -> Result<(), MoveError> {
        match self.bond_back(done) {
            Ok(change) => self.write_relations(&change).map(|_| ()),
            // It is as it was already.
            Err(MoveError::SameRelation) => Ok(()),
            Err(err) => Err(err),
        }
    }

    /// The change of his list that puts the tie `done` changed back.
    fn bond_back(&self, done: &BondSet) -> Result<ListChange, MoveError> {
        let bond = done.before.as_ref().or(done.after.as_ref()).ok_or(MoveError::SameRelation)?;
        if done.before.is_some() && !self.still_there(bond) {
            return Err(MoveError::GoneBond);
        }
        self.bond_change(&done.person, bond.kind, bond.at, done.was.clone()).map(|(change, _)| change)
    }

    /// Whether the club or the person of `bond` is still where it was. Someone who left football since is, as a short
    /// record without a UID.
    fn still_there(&self, bond: &Bond) -> bool {
        match bond.kind {
            BondKind::Club => self.process.read_u32(bond.at + self.layout.club.uid).is_ok_and(|uid| uid == bond.uid),
            BondKind::Person => self.person_at(bond.at).is_some_and(|(uid, _)| uid == bond.uid || uid == u32::MAX),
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
        let entry = bond.map(|(strength, reason)| self.bond_entry(kind, at, strength, reason)).transpose()?;
        let (change, done) = self.bond_change(person, kind, at, entry)?;
        self.write_relations(&change)?;
        Ok(done)
    }

    /// The change of his list that gives `person` the tie of `entry` to what is at `at`, or none, and what it comes to.
    fn bond_change(
        &self,
        person: &Target,
        kind: BondKind,
        at: u64,
        entry: Option<Vec<u8>>,
    ) -> Result<(ListChange, BondSet), MoveError> {
        let r = &self.layout.relation;
        let list = self.relations_of(person)?.ok_or(MoveError::RelationsFull)?;
        let held = list.entries.iter().enumerate().find_map(|(index, entry)| {
            let bond = self.bond_at(entry)?;
            (bond.kind == kind && bond.at == at).then_some((index, bond))
        });
        let after = entry.as_deref().and_then(|entry| self.bond_at(entry));
        let change = match (&held, &entry) {
            (None, None) => return Err(MoveError::SameRelation),
            (Some((index, _)), None) => self.entry_removed(&list, *index),
            (None, Some(entry)) => self.entry_added(&list, entry)?,
            (Some((index, _)), Some(entry)) => {
                let from = r.count as usize;
                let mut patches = Patches::default();
                let address = list.begin() + *index as u64 * r.size + r.count;
                patches.push(address, &list.entries[*index][from..], &entry[from..]);
                if patches.0.is_empty() {
                    return Err(MoveError::SameRelation);
                }
                ListChange::of(patches)
            }
        };
        let was = held.as_ref().map(|(index, _)| list.entries[*index].clone());
        Ok((change, BondSet { person: *person, before: held.map(|(_, bond)| bond), after, was }))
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

    /// The UID and name of the person the game points at with `him` (see [`Session::person_pointer`]): a player, a member
    /// of staff, or someone the editor lists nowhere.
    pub(crate) fn person_at(&self, him: u64) -> Option<(u32, Option<String>)> {
        let p = &self.layout.player;
        let at = |offset: u64| him + offset - p.identity();
        let uid = self.process.read_u32(at(p.uid)).ok()?;
        let pointer = |at: u64| self.process.read_u64(at).ok().filter(|&pointer| is_user_pointer(pointer));
        let entry = |offset: u64| read_name_entry(&self.process, pointer(at(offset))?);
        let names = |common: Option<String>, first: Option<String>, last: Option<String>, full: Option<String>| {
            let named = first.is_some() || last.is_some() || common.is_some() || full.is_some();
            Some((uid, named.then(|| display_name(common, first, last, full.as_ref(), uid))))
        };
        if let (Some(l), Some(class)) = (&self.layout.person, self.left_football(him)) {
            let at = |offset: u64| pointer(him + offset);
            let name = |offset: u64| {
                if class == LEFT_WITH_ENTRIES {
                    read_name_entry(&self.process, at(offset)?)
                } else {
                    read_fm_string(&self.process, at(offset)?)
                }
            };
            return names(None, name(l.left_first_name), name(l.left_last_name), None);
        }
        let full = pointer(at(p.full_name)).and_then(|text| read_fm_string(&self.process, text));
        names(entry(p.common_name), entry(p.first_name), entry(p.last_name), full)
    }

    /// The class of the short record at `him` of someone who has left football, which holds his names alone; None for a
    /// person of whom the game keeps more.
    pub(crate) fn left_football(&self, him: u64) -> Option<&'static str> {
        let class = class_of(&self.process, &self.plugin, him)?;
        [LEFT_WITH_ENTRIES, LEFT_WITH_TEXTS].into_iter().find(|&left| class == mangled(left))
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
                let at = self.person_pointer(other)?;
                if at == self.person_pointer(person)? {
                    return Err(MoveError::WrongTarget);
                }
                Ok((BondKind::Person, at))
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

    /// Where the game points at `person` from others' ties and from promises, as contracts do: at the start of his person
    /// block on Windows, and at the block with his UID that ends it on the Mac (see [`crate::PlayerLayout::identity`]).
    pub(crate) fn person_pointer(&self, person: &Target) -> Result<u64, MoveError> {
        let p = &self.layout.player;
        Ok(self.person_block(person)? + p.identity() - p.person_block)
    }

    /// The list of relations of `person`, or None for one without a record of them.
    pub(crate) fn relations_of(&self, person: &Target) -> Result<Option<RelationList>, MoveError> {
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

        /// Where the game points at the other player.
        fn other(&self) -> u64 {
            self.memory.at(1) + self.session.layout.player.identity()
        }

        fn set(&self, kind: BondKind, at: u64, bond: Option<(i16, u8)>) -> Result<BondSet, MoveError> {
            let entry = bond.map(|(strength, reason)| self.session.bond_entry(kind, at, strength, reason));
            let (change, done) = self.session.bond_change(&self.player(0), kind, at, entry.transpose()?)?;
            self.session.write_patches(&change.patches)?;
            Ok(done)
        }

        fn undo(&self, done: &BondSet) -> Result<(), MoveError> {
            self.session.write_patches(&self.session.bond_back(done)?.patches)
        }

        /// The bytes of the entry at `index` in his list.
        fn entry(&self, index: u64) -> Vec<u8> {
            self.session.process.read_bytes(self.memory.at(4) + 16 * index, 16).expect("an entry")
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
        assert_eq!(world.entry(0)[8..], [0, 0, 1, 4, 60, LASTING, 0, 0xFF]);

        world.set(BondKind::Club, world.memory.at(2), None).expect("taken away");
        assert_eq!(world.bonds(), [(BondKind::Person, 29_179_241, 75, 10)]);
        assert!(matches!(world.set(BondKind::Club, world.memory.at(2), None), Err(MoveError::SameRelation)));
    }

    #[test]
    fn a_tie_goes_back_as_the_game_had_it() {
        let world = World::new();
        // One the game made in the career: it fades.
        world.set(BondKind::Person, world.other(), Some((40, 5))).expect("a tie");
        let fades = world.memory.at(4) + world.session.layout.relation.value + 1;
        world.session.put(fades, &[0]);
        let game_s = world.entry(0);
        let done = world.set(BondKind::Person, world.other(), Some((80, 6))).expect("a change");
        assert_eq!(world.entry(0)[13], LASTING);
        world.undo(&done).expect("put back");
        assert_eq!(world.entry(0), game_s);
        assert!(matches!(world.undo(&done), Err(MoveError::SameRelation)));

        // As strong as it was, but for good: that goes back too.
        let done = world.set(BondKind::Person, world.other(), Some((40, 5))).expect("a change");
        assert_eq!(world.entry(0)[13], LASTING);
        world.undo(&done).expect("put back");
        assert_eq!(world.entry(0), game_s);

        let done = world.set(BondKind::Person, world.other(), None).expect("taken away");
        assert_eq!(world.bonds(), []);
        world.undo(&done).expect("put back");
        assert_eq!(world.entry(0), game_s);

        // Someone else is where he was.
        let done = world.set(BondKind::Person, world.other(), None).expect("taken away");
        world.session.put(world.memory.at(1) + world.session.layout.player.uid, &1u32.to_le_bytes());
        assert!(matches!(world.undo(&done), Err(MoveError::GoneBond)));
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
        assert_eq!(world.entry(1), [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 10, 100, 0xFF, 0, 0xFF]);
        assert_eq!(world.bonds().len(), 1);
        set(false).expect("plays again");
        assert!(!world.session.retired_from_internationals(&me).expect("read"));
        assert_eq!(world.bonds(), [(BondKind::Club, 1736, 80, 1)]);
    }
}
