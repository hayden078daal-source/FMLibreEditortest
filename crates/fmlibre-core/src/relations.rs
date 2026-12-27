//! A player's ties to nations and clubs: his secondary nationalities, and the nations and clubs he was trained in,
//! which make him homegrown under a competition's rules.
//!
//! The game keeps a person's relations as one list, the first field of the record his `relations` pointer leads to
//! (see [`RelationLayout`]): 16-byte entries that each point at a nation, club, person or competition and say how he
//! is tied to it. A secondary nationality is a tie of kind 9 to a nation; a training is one of kind 70 to a nation or
//! 72 to a club, whose value is the homegrown rule it meets. His first nationality is not among them: it is the
//! player's `nation` field. A tie of kind 109 to a nation says he needs no work permit there: the game gives it to
//! players of the European Union who were in England or Scotland before Brexit, with a count of the days it has left.
//!
//! The editor reads those four kinds of tie. It points one at another nation or club, gives a training another
//! rule, takes one out, or adds one. The game makes each list as long as what it holds: after a save is loaded, none
//! has room past its length. A tie is added where the list's block has room (see [`HeapLayout`]); otherwise the list is
//! grown into memory of the editor's own (see `own_memory.rs`): its entries and the new one, with room for a few more,
//! and the list pointed at them. The old buffer stays as it was, for the undo, which points the list back at it while
//! nothing else has changed the list. Once something has, his registrations and the people he likes being entries of the
//! same list, an undo looks the tie up in the list as it is then, and takes back that one alone.
//!
//! [`HeapLayout`]: crate::profile::HeapLayout
//! [`RelationLayout`]: crate::profile::RelationLayout

use fmlibre_mem::is_user_pointer;
use serde::{Deserialize, Serialize};

use crate::clubs::ClubSummary;
use crate::edit::Target;
use crate::own_memory::{CAN_ALLOCATE, Growth};
use crate::players::{Nation, PlayerSummary, nation_name, nation_uid};
use crate::session::Session;
use crate::text::read_fm_string;
use crate::transfer::{MoveError, Patch, Patches};

/// The longest list of relations the editor reads; on the test save the longest held 42.
const MOST_RELATIONS: u64 = 256;

/// The game's codes for the kinds of target.
const CLUB: u8 = 1;
const NATION: u8 = 8;

/// The days a nation he needs no work permit in is given for, where no player of the save has one to take them from:
/// ten years.
const PERMIT_DAYS: u16 = 3650;

/// A nation the rules on where a player is from count for him as they do his nationalities: a relation a handful of
/// players have, which the editor only reads.
const COUNTED: u8 = 101;

/// The homegrown rules the editor writes, by the game's code: 15–21, 0–21, 15–21 excluding loans, and 0–19 for a
/// year. The game has others, which the editor shows but does not write.
pub const HOMEGROWN_RULES: [u8; 4] = [1, 2, 5, 10];

/// The ties the editor reads and writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tie {
    /// A secondary nationality.
    Nationality,
    /// A nation he was trained in.
    TrainedInNation,
    /// A club he was trained at.
    TrainedAtClub,
    /// A nation he needs no work permit in.
    WorkPermit,
}

impl Tie {
    const ALL: [Tie; 4] = [Tie::Nationality, Tie::TrainedInNation, Tie::TrainedAtClub, Tie::WorkPermit];

    /// The kind of target and the kind of relation the game codes it with.
    fn codes(self) -> (u8, u8) {
        match self {
            Tie::Nationality => (NATION, 9),
            Tie::TrainedInNation => (NATION, 70),
            Tie::TrainedAtClub => (CLUB, 72),
            Tie::WorkPermit => (NATION, 109),
        }
    }

    /// Whether its value is a homegrown rule.
    fn is_training(self) -> bool {
        matches!(self, Tie::TrainedInNation | Tie::TrainedAtClub)
    }
}

/// What a tie points at.
#[derive(Debug, Clone, Copy)]
pub enum TieTarget<'a> {
    Nation(&'a Nation),
    Club(&'a ClubSummary),
}

impl TieTarget<'_> {
    fn uid(&self) -> u32 {
        match self {
            TieTarget::Nation(nation) => nation.uid.unwrap_or(0),
            TieTarget::Club(club) => club.uid,
        }
    }

    fn name(&self) -> String {
        match self {
            TieTarget::Nation(nation) => nation.name.clone(),
            TieTarget::Club(club) => club.name.clone(),
        }
    }
}

/// One of a player's ties.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Relation {
    /// Where it is in his list of relations.
    pub index: usize,
    pub tie: Tie,
    /// The nation or club.
    #[serde(skip)]
    pub target: u64,
    /// The UID of the nation or club.
    pub target_uid: u32,
    /// The name of the nation or club.
    pub name: Option<String>,
    /// For a training, the homegrown rule it meets.
    pub rule: Option<u8>,
    /// For a nation he needs no work permit in, the days that has left.
    pub days: Option<u16>,
}

/// The names of the secondary nationalities among `relations`, the ties of other kinds left out.
pub fn secondary_nation_names(relations: impl IntoIterator<Item = Relation>) -> Vec<String> {
    relations.into_iter().filter(|tie| tie.tie == Tie::Nationality).filter_map(|tie| tie.name).collect()
}

/// The names of the nations `relations` say he was trained in, and of the clubs he was trained at.
pub fn trained_names(relations: impl IntoIterator<Item = Relation>) -> (Vec<String>, Vec<String>) {
    let mut nations = Vec::new();
    let mut clubs = Vec::new();
    for tie in relations {
        match (tie.tie, tie.name) {
            (Tie::TrainedInNation, Some(name)) => nations.push(name),
            (Tie::TrainedAtClub, Some(name)) => clubs.push(name),
            _ => {}
        }
    }
    (nations, clubs)
}

/// A change to a player's list of relations, worked out: the writes it takes, or the list as it grows into memory of the
/// editor's own.
#[derive(Debug, Clone, Default)]
pub(crate) struct ListChange {
    pub(crate) patches: Vec<Patch>,
    grow: Option<Growth>,
}

impl ListChange {
    /// A change of entries the list holds, which `patches` write.
    pub(crate) fn of(patches: Patches) -> Self {
        Self { patches: patches.0, grow: None }
    }
}

/// A change to a player's ties, worked out from the game as it is now and ready to be written.
#[derive(Debug, Clone)]
pub struct RelationPlan {
    pub player: u32,
    person: Target,
    /// The tie before and after: none before for one added, none after for one taken out.
    pub before: Option<Relation>,
    pub after: Option<Relation>,
    /// Whether a tie added grows the list into memory of the editor's own, its block having no room.
    pub grows: bool,
    list: ListChange,
    /// The bytes of a tie changed or taken out, as they were.
    entry: Vec<u8>,
}

/// A change to a player's ties that was written: what undoing it takes.
#[derive(Debug, Clone)]
pub struct RelationSet {
    pub player: u32,
    pub before: Option<Relation>,
    pub after: Option<Relation>,
    /// Whether the list was grown into memory of the editor's own.
    pub grew: bool,
    person: Target,
    patches: Vec<Patch>,
    /// The bytes of a tie changed or taken out, as they were.
    entry: Vec<u8>,
    /// Where the list began and what it held once the change was written.
    left: (u64, Vec<Vec<u8>>),
}

/// A person's list of relations, as read.
pub(crate) struct RelationList {
    header: u64,
    begin: u64,
    end: u64,
    capacity: u64,
    /// The bytes of each entry.
    pub(crate) entries: Vec<Vec<u8>>,
}

impl RelationList {
    /// Where its first entry is.
    pub(crate) fn begin(&self) -> u64 {
        self.begin
    }
}

impl Session {
    /// The ties of `player`: his secondary nationalities, and the nations and clubs he was trained in.
    pub fn relations(&self, player: &PlayerSummary) -> Result<Vec<Relation>, MoveError> {
        let Some(list) = self.relation_list(player)? else {
            return Ok(Vec::new());
        };
        Ok(list.entries.iter().enumerate().filter_map(|(index, entry)| self.tie_at(index, entry)).collect())
    }

    /// What a rule on where players are from asks of `player`: his ties, and the nations that count for him with his
    /// nationalities, by UID.
    pub(crate) fn origins(&self, player: &PlayerSummary) -> Result<(Vec<Relation>, Vec<u32>), MoveError> {
        let r = &self.layout.relation;
        let entries = self.relation_list(player)?.map(|list| list.entries).unwrap_or_default();
        let counted = entries
            .iter()
            .filter(|entry| (entry[r.target_kind as usize], entry[r.relation as usize]) == (NATION, COUNTED));
        let nations = counted.filter_map(|entry| {
            let nation = u64::from_le_bytes(entry[r.target as usize..r.target as usize + 8].try_into().ok()?);
            nation_uid(&self.process, &self.layout, nation)
        });
        let nations = nations.collect();
        Ok((entries.iter().enumerate().filter_map(|(index, entry)| self.tie_at(index, entry)).collect(), nations))
    }

    /// Every entry of the list of relations of `player`, as stored, ties of the kinds the editor leaves alone
    /// included: their place in the list and their bytes.
    pub fn relation_entries(&self, player: &PlayerSummary) -> Result<Vec<(usize, Vec<u8>)>, MoveError> {
        Ok(self.relation_list(player)?.map(|list| list.entries.into_iter().enumerate().collect()).unwrap_or_default())
    }

    /// Where the buffer of the list of `player` begins, and its capacity in bytes; `None` for a player without a list
    /// or with an empty one, or one that does not check out.
    pub fn relation_buffer(&self, player: &PlayerSummary) -> Option<(u64, u64)> {
        let list = self.relation_list(player).ok()??;
        (list.begin != 0).then_some((list.begin, list.capacity - list.begin))
    }

    /// How many entries the list of `player` holds, and how many its capacity says it has room for; `None` for a
    /// player without a list, or one that does not check out.
    pub fn relation_capacity(&self, player: &PlayerSummary) -> Option<(u64, u64)> {
        let size = self.layout.relation.size;
        let list = self.relation_list(player).ok()??;
        Some(((list.end - list.begin) / size, (list.capacity - list.begin) / size))
    }

    /// How many more ties the list of `player` has room for.
    pub fn relation_room(&self, player: &PlayerSummary) -> Result<usize, MoveError> {
        match self.relation_list(player)? {
            Some(list) => self.room(&list),
            None => Ok(0),
        }
    }

    /// Whether a tie can be added to the list of `player` though its block has no room: the editor grows it (see
    /// `plan_relation_add`). Not where it cannot take memory in the game, or for a player without a record of ties.
    pub fn relations_grow(&self, player: &PlayerSummary) -> bool {
        CAN_ALLOCATE && matches!(self.relation_list(player), Ok(Some(_)))
    }

    /// Works out pointing the tie at `index` in the list of `player` at another nation or club, and giving a training
    /// another rule; what is left out stays. Nothing is written.
    pub fn plan_relation_change(
        &self,
        player: &PlayerSummary,
        index: usize,
        target: Option<TieTarget>,
        rule: Option<u8>,
    ) -> Result<RelationPlan, MoveError> {
        let r = &self.layout.relation;
        let list = self.relation_list(player)?.ok_or(MoveError::NoRelation { index })?;
        let before = list.entries.get(index).and_then(|entry| self.tie_at(index, entry));
        let before = before.ok_or(MoveError::NoRelation { index })?;
        let address = list.begin + index as u64 * r.size;
        let mut after = before.clone();
        let mut patches = Patches::default();
        if let Some(target) = target {
            after.target = self.tie_target(player, before.tie, target)?;
            after.target_uid = target.uid();
            after.name = Some(target.name());
            patches.push(address + r.target, before.target.to_le_bytes(), after.target.to_le_bytes());
        }
        if let Some(rule) = rule {
            let old = before.rule.ok_or(MoveError::UnknownRule { rule })?;
            if !HOMEGROWN_RULES.contains(&rule) {
                return Err(MoveError::UnknownRule { rule });
            }
            after.rule = Some(rule);
            patches.push(address + r.value, [old], [rule]);
        }
        if patches.0.is_empty() || self.relations(player)?.iter().any(|tie| tie.index != index && same(tie, &after)) {
            return Err(MoveError::SameRelation);
        }
        let entry = list.entries[index].clone();
        let list = ListChange { patches: patches.0, grow: None };
        Ok(RelationPlan { list, entry, ..plan_of(player, Some(before), Some(after)) })
    }

    /// Works out taking the tie at `index` out of the list of `player`: the entries after it move up one. Nothing is
    /// written.
    pub fn plan_relation_removal(&self, player: &PlayerSummary, index: usize) -> Result<RelationPlan, MoveError> {
        let list = self.relation_list(player)?.ok_or(MoveError::NoRelation { index })?;
        let before = list.entries.get(index).and_then(|entry| self.tie_at(index, entry));
        let before = before.ok_or(MoveError::NoRelation { index })?;
        let entry = list.entries[index].clone();
        let list = self.entry_removed(&list, index);
        Ok(RelationPlan { list, entry, ..plan_of(player, Some(before), None) })
    }

    /// Works out taking the entry at `index` out of `list`, which holds it: the entries after it move up one.
    pub(crate) fn entry_removed(&self, list: &RelationList, index: usize) -> ListChange {
        let size = self.layout.relation.size;
        let entries = &list.entries;
        let last = entries.len() - 1;
        let mut patches = Patches::default();
        // As in a squad list: the list repeats its last entry for a moment, then ends one earlier and clears it.
        patches.push(list.begin + index as u64 * size, entries[index..last].concat(), entries[index + 1..].concat());
        patches.push(list.header + 8, list.end.to_le_bytes(), (list.end - size).to_le_bytes());
        patches.push(list.begin + last as u64 * size, entries[last].clone(), vec![0; size as usize]);
        ListChange { patches: patches.0, grow: None }
    }

    /// Works out adding a tie of `tie` to `target` to the list of `player`, with the homegrown rule `rule` for a
    /// training: after its entries where the list's block has room, or else in a grown list (see the module's notes).
    /// Nothing is written.
    pub fn plan_relation_add(
        &self,
        player: &PlayerSummary,
        tie: Tie,
        target: TieTarget,
        rule: Option<u8>,
    ) -> Result<RelationPlan, MoveError> {
        let list = self.relation_list(player)?.ok_or(MoveError::RelationsFull)?;
        let after = self.new_tie(player, list.entries.len(), tie, target, rule)?;
        let list = self.entry_added(&list, &self.entry_of(&after))?;
        Ok(RelationPlan { grows: list.grow.is_some(), list, ..plan_of(player, None, Some(after)) })
    }

    /// Works out adding `entry` after the entries of `list`: where its block has room, or else in a grown list (see the
    /// module's notes).
    pub(crate) fn entry_added(&self, list: &RelationList, entry: &[u8]) -> Result<ListChange, MoveError> {
        self.entry_inserted(list, list.entries.len(), entry)
    }

    /// Works out putting `entry` at `index` among the entries of `list`: the ones after it move down one.
    fn entry_inserted(&self, list: &RelationList, index: usize, entry: &[u8]) -> Result<ListChange, MoveError> {
        let size = self.layout.relation.size;
        if self.room(list)? == 0 {
            let mut entries = list.entries.clone();
            entries.insert(index, entry.to_vec());
            let was = [list.begin, list.end, list.capacity];
            let grow = self.growth(list.header, was, entries.concat(), size).ok_or(MoveError::RelationsFull)?;
            return Ok(ListChange { patches: Vec::new(), grow: Some(grow) });
        }
        let mut patches = Patches::default();
        let slot = self.process.read_bytes(list.end, size as usize)?;
        let after = list.entries[index..].concat();
        let from = list.begin + index as u64 * size;
        patches.push(from, [after.as_slice(), &slot].concat(), [entry, &after].concat());
        let end = list.end + size;
        let header = [list.end.to_le_bytes(), list.capacity.to_le_bytes()].concat();
        patches.push(list.header + 8, header, [end.to_le_bytes(), list.capacity.max(end).to_le_bytes()].concat());
        Ok(ListChange { patches: patches.0, grow: None })
    }

    /// Writes a planned change to a list of relations, each write over the bytes it expects, after checking them all,
    /// and returns the writes. A list to grow gets its buffer first: the entries are written into it, then the list is
    /// pointed at it.
    pub(crate) fn write_relations(&self, change: &ListChange) -> Result<Vec<Patch>, MoveError> {
        let patches = match &change.grow {
            None => change.patches.clone(),
            Some(grow) => vec![self.grown_list(grow)?],
        };
        self.apply_patches(&patches)?;
        Ok(patches)
    }

    /// Writes a planned change to a player's ties (see [`Session::write_relations`]).
    pub fn apply_relation(&self, plan: &RelationPlan) -> Result<RelationSet, MoveError> {
        let patches = self.write_relations(&plan.list)?;
        let left = self.relations_of(&plan.person).ok().flatten();
        let left = left.map(|list| (list.begin, list.entries)).unwrap_or_default();
        let RelationPlan { player, person, before, after, grows, entry, .. } = plan.clone();
        Ok(RelationSet { player, before, after, grew: grows, person, patches, entry, left })
    }

    /// A new tie of `tie` to `target` for `player`, at `index` in his list, with the homegrown rule `rule` for a
    /// training: checked to be one the editor writes, and one he does not have yet.
    fn new_tie(
        &self,
        player: &PlayerSummary,
        index: usize,
        tie: Tie,
        target: TieTarget,
        rule: Option<u8>,
    ) -> Result<Relation, MoveError> {
        let rule = match (tie.is_training(), rule) {
            (true, Some(rule)) if HOMEGROWN_RULES.contains(&rule) => Some(rule),
            (false, None) => None,
            (_, rule) => return Err(MoveError::UnknownRule { rule: rule.unwrap_or(0) }),
        };
        let days = (tie == Tie::WorkPermit).then(|| self.permit_days());
        let tie = Relation {
            index,
            tie,
            target: self.tie_target(player, tie, target)?,
            target_uid: target.uid(),
            name: Some(target.name()),
            rule,
            days,
        };
        if self.relations(player)?.iter().any(|known| same(known, &tie)) {
            return Err(MoveError::SameRelation);
        }
        Ok(tie)
    }

    /// The bytes of a new entry for `tie`, as the game writes one: a nationality's strength of 100 and 80, or a
    /// training's rule.
    fn entry_of(&self, tie: &Relation) -> Vec<u8> {
        let r = &self.layout.relation;
        let mut entry = vec![0u8; r.size as usize];
        entry[r.target as usize..r.target as usize + 8].copy_from_slice(&tie.target.to_le_bytes());
        let (kind, relation) = tie.tie.codes();
        entry[r.target_kind as usize] = kind;
        entry[r.relation as usize] = relation;
        let value = r.value as usize;
        (entry[value], entry[value + 1]) = match (tie.tie, tie.rule) {
            (_, Some(rule)) => (rule, 0xFF),
            (Tie::WorkPermit, None) => (0, 0xFF),
            (_, None) => (0x64, 0x50),
        };
        if let Some(days) = tie.days {
            entry[r.count as usize..r.count as usize + 2].copy_from_slice(&days.to_le_bytes());
        }
        entry[r.size as usize - 1] = 0xFF;
        entry
    }

    /// Puts the ties back as they were: the whole list while nothing else has changed it since, and otherwise the one tie
    /// in the list as it is now (see the module's notes). Refused where he no longer has the tie as the change left it.
    pub fn undo_relation(&self, done: &RelationSet) -> Result<(), MoveError> {
        let list = self.relations_of(&done.person)?.ok_or(MoveError::NotListed)?;
        if (list.begin, &list.entries) == (done.left.0, &done.left.1) {
            return self.undo_patches(&done.patches);
        }
        let change = self.tie_back(&list, done)?;
        self.write_relations(&change).map(|_| ())
    }

    /// Works out taking the change `done` back in `list`, which has changed since.
    fn tie_back(&self, list: &RelationList, done: &RelationSet) -> Result<ListChange, MoveError> {
        let r = &self.layout.relation;
        let held = |tie: &Relation| {
            let mut entries = list.entries.iter().enumerate();
            entries.position(|(index, entry)| self.tie_at(index, entry).is_some_and(|held| same(&held, tie)))
        };
        // What it put there, and that what it took is not there again.
        let left = done.after.as_ref().map(|tie| held(tie).ok_or(MoveError::Changed { address: list.begin }));
        let left = left.transpose()?;
        if done.before.as_ref().is_some_and(|tie| held(tie).is_some()) {
            return Err(MoveError::SameRelation);
        }
        match (&done.before, left) {
            (Some(before), None) => self.entry_inserted(list, before.index.min(list.entries.len()), &done.entry),
            (Some(_), Some(index)) => {
                let mut patches = Patches::default();
                let address = list.begin + index as u64 * r.size;
                for (offset, size) in [(r.target, 8), (r.value, 1)] {
                    let at = offset as usize..offset as usize + size;
                    patches.push(address + offset, &list.entries[index][at.clone()], &done.entry[at]);
                }
                Ok(ListChange::of(patches))
            }
            (None, Some(index)) => Ok(self.entry_removed(list, index)),
            (None, None) => Err(MoveError::SameRelation),
        }
    }

    /// The list of relations of `player`, or `None` for a player without a record of them.
    pub(crate) fn relation_list(&self, player: &PlayerSummary) -> Result<Option<RelationList>, MoveError> {
        let p = &self.layout.player;
        if self.process.read_u32(player.address + p.at(p.uid, player.shift))? != player.uid {
            return Err(MoveError::Moved { uid: player.uid });
        }
        self.relation_list_at(player.address + p.at(p.relations, player.shift))
    }

    /// The list of relations a person's pointer at `field` leads to, or `None` for one without a record of them.
    pub(crate) fn relation_list_at(&self, field: u64) -> Result<Option<RelationList>, MoveError> {
        let size = self.layout.relation.size;
        let header = self.process.read_u64(field)?;
        if !is_user_pointer(header) {
            return Ok(None);
        }
        let words = self.process.read_bytes(header, 24)?;
        let word = |i: usize| u64::from_le_bytes(words[i * 8..i * 8 + 8].try_into().expect("8 bytes"));
        let (begin, end, capacity) = (word(0), word(1), word(2));
        if begin == 0 && end == 0 && capacity == 0 {
            return Ok(Some(RelationList { header, begin, end, capacity, entries: Vec::new() }));
        }
        let sane = is_user_pointer(begin)
            && begin <= end
            && end <= capacity
            && (end - begin).is_multiple_of(size)
            && (capacity - begin).is_multiple_of(size)
            && capacity - begin <= size * MOST_RELATIONS;
        if !sane {
            return Err(MoveError::NotListed);
        }
        let bytes = self.process.read_bytes(begin, (end - begin) as usize)?;
        let entries = bytes.chunks(size as usize).map(<[u8]>::to_vec).collect();
        Ok(Some(RelationList { header, begin, end, capacity, entries }))
    }

    /// The tie `entry` at `index` is, or `None` for a relation of another kind.
    fn tie_at(&self, index: usize, entry: &[u8]) -> Option<Relation> {
        let r = &self.layout.relation;
        let codes = (entry[r.target_kind as usize], entry[r.relation as usize]);
        let tie = Tie::ALL.into_iter().find(|tie| tie.codes() == codes)?;
        let target = u64::from_le_bytes(entry[r.target as usize..r.target as usize + 8].try_into().ok()?);
        if !is_user_pointer(target) {
            return None;
        }
        let (target_uid, name) = if tie == Tie::TrainedAtClub {
            let name = self.process.read_u64(target + self.layout.club.name).ok();
            (self.layout.club.uid, name.and_then(|text| read_fm_string(&self.process, text)))
        } else {
            (self.layout.nation.uid, nation_name(&self.process, &self.layout, target))
        };
        let target_uid = self.process.read_u32(target + target_uid).ok()?;
        let rule = tie.is_training().then_some(entry[r.value as usize]);
        let count = r.count as usize;
        let days = (tie == Tie::WorkPermit).then(|| u16::from_le_bytes([entry[count], entry[count + 1]]));
        Some(Relation { index, tie, target, target_uid, name, rule, days })
    }

    /// The days a nation he needs no work permit in is given for: those of the first player of the save who has one,
    /// so that it ends with theirs; ten years where no one has one.
    fn permit_days(&self) -> u16 {
        let r = &self.layout.relation;
        let (permit, count) = (Tie::WorkPermit.codes(), r.count as usize);
        let players = self.players().unwrap_or_default();
        let days = players.iter().find_map(|player| {
            let list = self.relation_list(player).ok()??;
            let entry = list.entries.iter().find(|e| (e[r.target_kind as usize], e[r.relation as usize]) == permit)?;
            Some(u16::from_le_bytes([entry[count], entry[count + 1]]))
        });
        days.filter(|&days| days > 0).unwrap_or(PERMIT_DAYS)
    }

    /// How many more entries the block of `list` holds: up to its capacity, or to the end of the allocator's block
    /// when its size is known and nothing has been written past the capacity.
    fn room(&self, list: &RelationList) -> Result<usize, MoveError> {
        if list.begin == 0 {
            return Ok(0);
        }
        let mut free = list.capacity - list.end;
        if let Some(block) = self.layout.heap.block_size(list.capacity - list.begin) {
            let spare = self.process.read_bytes(list.capacity, (list.begin + block - list.capacity) as usize)?;
            if spare.iter().all(|&b| b == 0) {
                free = list.begin + block - list.end;
            }
        }
        Ok((free / self.layout.relation.size) as usize)
    }

    /// The address of `target`, checked: one of the game's nations or clubs, as `tie` takes. A secondary nationality
    /// cannot be the player's first one.
    fn tie_target(&self, player: &PlayerSummary, tie: Tie, target: TieTarget) -> Result<u64, MoveError> {
        let p = &self.layout.player;
        match (tie, target) {
            (Tie::Nationality | Tie::TrainedInNation | Tie::WorkPermit, TieTarget::Nation(nation)) => {
                let first = self.process.read_u64(player.address + p.at(p.nation, player.shift))?;
                let same_class = is_user_pointer(first)
                    && is_user_pointer(nation.address)
                    && self.process.read_u64(first)? == self.process.read_u64(nation.address)?;
                let uid = self.process.read_u32(nation.address + self.layout.nation.uid)?;
                if !same_class || Some(uid) != nation.uid {
                    return Err(MoveError::WrongTarget);
                }
                // His own nation he neither takes again nor needs a permit for.
                if matches!(tie, Tie::Nationality | Tie::WorkPermit) && nation.address == first {
                    return Err(MoveError::SameRelation);
                }
                Ok(nation.address)
            }
            (Tie::TrainedAtClub, TieTarget::Club(club)) => {
                if self.process.read_u32(club.address + self.layout.club.uid)? != club.uid {
                    return Err(MoveError::WrongTarget);
                }
                Ok(club.address)
            }
            _ => Err(MoveError::WrongTarget),
        }
    }
}

/// The plan of a change to a tie of `player` from `before` to `after`, without its writes.
fn plan_of(player: &PlayerSummary, before: Option<Relation>, after: Option<Relation>) -> RelationPlan {
    let (person, list, entry) = (player.target(), ListChange::default(), Vec::new());
    RelationPlan { player: player.uid, person, before, after, grows: false, list, entry }
}

/// Whether two ties say the same: the same kind, to the same nation or club, under the same rule.
fn same(a: &Relation, b: &Relation) -> bool {
    a.tie == b.tie && a.target == b.target && a.rule == b.rule
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tie(tie: Tie, name: Option<&str>) -> Relation {
        Relation { index: 0, tie, target: 0, target_uid: 0, name: name.map(str::to_owned), rule: None, days: None }
    }

    #[test]
    fn secondary_nation_names_keep_only_nationalities() {
        let relations = vec![
            tie(Tie::Nationality, Some("Nederland")),
            tie(Tie::TrainedInNation, Some("Türkiye")),
            tie(Tie::TrainedAtClub, Some("Fenerbahçe")),
            tie(Tie::WorkPermit, Some("England")),
            tie(Tie::Nationality, None),
            tie(Tie::Nationality, Some("Côte d'Ivoire")),
        ];
        assert_eq!(secondary_nation_names(relations), vec!["Nederland".to_owned(), "Côte d'Ivoire".to_owned()]);
    }

    /// Ties changed, taken out and added in a list laid out in memory of the test's own as the game lays it out (see
    /// `Session::over`), with an entry of another kind put in between: Windows only.
    #[cfg(windows)]
    #[test]
    fn a_tie_goes_back_in_a_list_something_else_has_changed() {
        use crate::edit::Entity;
        use crate::session::Blocks;
        use fmlibre_mem::Process;

        let memory = Blocks::new(9);
        let process = Process::open_read_write(std::process::id()).expect("the test opens its own process");
        let session = Session::over(process, crate::layout_for(27).expect("FM27 layout"));
        let (p, club, size) = (&session.layout.player, &session.layout.club, session.layout.relation.size);
        let (object, header, entries) = (memory.at(0), memory.at(1), memory.at(2));
        session.put(object + p.uid, &7u32.to_le_bytes());
        session.put_pointer(object + p.relations, header);
        for (at, uid) in [(3, 30u32), (4, 40), (5, 50)] {
            session.put(memory.at(at) + club.uid, &uid.to_le_bytes());
        }
        let trained = |at: u64, index: usize| Relation {
            target: memory.at(at),
            target_uid: at as u32 * 10,
            rule: Some(1),
            index,
            ..tie(Tie::TrainedAtClub, None)
        };
        // Something else he is tied to, of a kind the editor's ties leave alone.
        let other = vec![0x55; size as usize];
        let put = |begin: u64, room: u64, held: &[&Vec<u8>]| {
            session.put(begin, &held.iter().copied().flatten().copied().collect::<Vec<u8>>());
            for (at, value) in [(0, begin), (8, begin + held.len() as u64 * size), (16, begin + room * size)] {
                session.put_pointer(header + at, value);
            }
        };
        let person = Target { entity: Entity::Player, uid: 7, address: object, shift: 0 };
        let list = || session.relations_of(&person).expect("read").expect("his list");
        let clubs = || -> Vec<u32> {
            list()
                .entries
                .iter()
                .enumerate()
                .map(|(i, e)| session.tie_at(i, e).map_or(0, |tie| tie.target_uid))
                .collect()
        };
        let done = |before: Option<Relation>, after: Option<Relation>| RelationSet {
            player: 7,
            entry: before.as_ref().map(|tie| session.entry_of(tie)).unwrap_or_default(),
            before,
            after,
            grew: false,
            person,
            patches: Vec::new(),
            left: (0, Vec::new()),
        };
        let back = |done: &RelationSet| -> Result<(), MoveError> {
            session.write_patches(&session.tie_back(&list(), done)?.patches)
        };
        let (a, b, c) = (trained(3, 0), trained(4, 1), trained(5, 1));
        let [entry_a, entry_b, entry_c] = [&a, &b, &c].map(|tie| session.entry_of(tie));

        // Taken out, and then the list was made anew elsewhere, with something put before the others.
        put(memory.at(6), 6, &[&other, &entry_a]);
        back(&done(Some(b.clone()), None)).expect("put back");
        assert_eq!(clubs(), [0, 40, 30]);
        assert!(matches!(back(&done(Some(b.clone()), None)), Err(MoveError::SameRelation)));
        // Pointed at another club, and moved up a place since.
        put(entries, 6, &[&entry_c, &other]);
        back(&done(Some(b.clone()), Some(c.clone()))).expect("pointed back");
        assert_eq!(clubs(), [40, 0]);
        assert!(matches!(back(&done(Some(b.clone()), Some(c.clone()))), Err(MoveError::Changed { .. })));
        // Added, with something after it since.
        put(entries, 6, &[&entry_b, &entry_a, &other]);
        back(&done(None, Some(a.clone()))).expect("taken away");
        assert_eq!(clubs(), [40, 0]);
        assert_eq!(list().entries[1], other);
        std::hint::black_box(&memory);
    }

    #[test]
    fn trained_names_keep_the_trainings_apart() {
        let relations = vec![
            tie(Tie::Nationality, Some("Nederland")),
            tie(Tie::TrainedInNation, Some("Türkiye")),
            tie(Tie::TrainedAtClub, Some("Fenerbahçe")),
            tie(Tie::TrainedInNation, Some("England")),
            tie(Tie::TrainedAtClub, None),
        ];
        assert_eq!(
            trained_names(relations),
            (vec!["Türkiye".to_owned(), "England".to_owned()], vec!["Fenerbahçe".to_owned()])
        );
    }
}
