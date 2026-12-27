//! How well a scout, or anyone else on the staff, knows the football of each nation: 0 to 100, as the game's page words
//! it from "Complete" down.
//!
//! His object leads to a list `(begin, end, capacity)` of pointers to a record of 0x28 bytes for each nation he knows
//! something of: a pointer to the nation's national teams, the men's or the women's (see `national.rs`), as he knows the
//! football of the one or the other; one to himself in a fifth of them; the day it was last brought up to date; and the
//! level at +0x24. What the byte after the level says is not known; it is 0 in four of five. All 52,965 records of a save
//! of July 2027 were like that, and the lists in the order of the ids of the teams they point at
//! (docs/recon/fm27-staff.md). What a club knows of the world is what its staff know.
//!
//! A level is changed where it is. A nation he did not know gets a record in a block of the game's heap, put into the
//! list at its place, and one he is to know nothing of leaves the list; its record stays where it is, for the undo.

use fmlibre_mem::is_user_pointer;
use serde::Serialize;

use crate::date::FmDate;
use crate::edit::{Kind, Target};
use crate::own_memory::CAN_ALLOCATE;
use crate::players::{Nation, nation_name, nation_uid};
use crate::profile::{NationalLayout, StaffStyleLayout};
use crate::session::Session;
use crate::staff::StaffSummary;
use crate::transfer::{MoveError, Patches, PointerList, removal_patches};

/// The most someone can know of a nation.
pub const MOST_KNOWLEDGE: u8 = 100;

/// The record of a nation someone knows: its size, and where the day and the level are.
const RECORD: usize = 0x28;
const DAY: u64 = 0x20;
const LEVEL: u64 = 0x24;

/// The size of a `(begin, end, capacity)`.
const LIST: usize = 24;

/// The most nations one person is taken to know; the most on a save were 26.
const MOST_NATIONS: u64 = 300;

/// How well someone knows a nation's football.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NationKnowledge {
    /// The nation's id, for its flag.
    pub uid: u32,
    pub name: Option<String>,
    /// Its women's football rather than its men's.
    pub women: bool,
    /// Up to [`MOST_KNOWLEDGE`].
    pub level: u8,
}

/// How well someone knew a nation's football before and after a change; None for nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeSet {
    pub member: Target,
    pub nation: Nation,
    pub women: bool,
    pub before: Option<u8>,
    pub after: Option<u8>,
    /// Where the record of a nation he knows no more is, and what it holds.
    left: Option<(u64, Vec<u8>)>,
}

/// The record of a nation someone knows, as the game has it.
struct Known {
    at: u64,
    /// The nation's national teams, the men's or the women's.
    teams: u64,
    level: u8,
}

/// Where the layout has what someone knows, and a nation's national teams.
struct Places<'a> {
    style: &'a StaffStyleLayout,
    national: &'a NationalLayout,
}

impl Session {
    /// The nations `member` knows, the best known first; none where the layout does not place them.
    pub fn nation_knowledge(&self, member: &StaffSummary) -> Result<Vec<NationKnowledge>, MoveError> {
        let Ok(places) = self.knowledge_places() else {
            return Ok(Vec::new());
        };
        let (_, known) = self.known_nations(&places, &member.target())?;
        let mut nations: Vec<NationKnowledge> = known
            .iter()
            .filter_map(|known| {
                let (nation, women) = self.nation_of(&places, known.teams)?;
                let uid = nation_uid(&self.process, &self.layout, nation)?;
                let name = nation_name(&self.process, &self.layout, nation);
                Some(NationKnowledge { uid, name, women, level: known.level })
            })
            .collect();
        nations.sort_by(|a, b| b.level.cmp(&a.level).then_with(|| a.name.cmp(&b.name)));
        Ok(nations)
    }

    /// Has `member` know `nation` as well as `level` says, up to [`MOST_KNOWLEDGE`], or not at all for None: its women's
    /// football or its men's, or with None for `women` the one he knows of others, the men's unless that is the women's
    /// alone. Written at once.
    pub fn set_nation_knowledge(
        &self,
        member: &Target,
        nation: &Nation,
        women: Option<bool>,
        level: Option<u8>,
    ) -> Result<KnowledgeSet, MoveError> {
        // The game's own go down to nothing; one is taken away instead.
        if level == Some(0) {
            return Err(MoveError::UnknownKnowledge);
        }
        self.write_knowledge(member, nation, women, level, None)
    }

    /// Puts back how well someone knew the nation `done` changed.
    pub fn undo_nation_knowledge(&self, done: &KnowledgeSet) -> Result<(), MoveError> {
        match self.write_knowledge(&done.member, &done.nation, Some(done.women), done.before, done.left.as_ref()) {
            Ok(_) | Err(MoveError::SameRelation) => Ok(()),
            Err(err) => Err(err),
        }
    }

    fn write_knowledge(
        &self,
        member: &Target,
        nation: &Nation,
        women: Option<bool>,
        level: Option<u8>,
        left: Option<&(u64, Vec<u8>)>,
    ) -> Result<KnowledgeSet, MoveError> {
        let today = self.game_date().ok_or(MoveError::NoDate)?;
        let mut blocks = Vec::new();
        self.knowledge_change(member, nation, women, level, left, today, &mut blocks)
            .and_then(|(patches, done)| self.apply_patches(&patches.0).map(|()| done))
            .inspect_err(|_| self.give_back(&blocks))
    }

    fn knowledge_places(&self) -> Result<Places<'_>, MoveError> {
        let style = self.layout.staff.style.as_ref().ok_or(MoveError::NoPeople)?;
        let national = self.layout.national.as_ref().ok_or(MoveError::NoPeople)?;
        Ok(Places { style, national })
    }

    /// The nation whose national teams are at `teams`, which has to point back at them, and whether they are its
    /// women's.
    fn nation_of(&self, places: &Places, teams: u64) -> Option<(u64, bool)> {
        let national = places.national;
        let women = self.process.read_bytes(teams + national.container_women, 1).ok()? == [1];
        let nation = self.process.read_u64(teams + national.container_nation).ok()?;
        (self.teams_of(places, nation, women) == Some(teams)).then_some((nation, women))
    }

    /// The national teams of the nation at `nation`: the women's or the men's.
    fn teams_of(&self, places: &Places, nation: u64, women: bool) -> Option<u64> {
        let at = if women { places.national.nation_women } else { places.national.nation_men };
        is_user_pointer(nation).then(|| self.process.read_u64(nation + at).ok()).flatten()
    }

    /// The writes that have the member of staff know `nation` as well as `level` says, on the day `today`, and what they
    /// come to. A nation he does not know gets the record `left` when he knew it before, or a new one; that and a longer
    /// list go into `blocks` of the game's heap.
    #[expect(clippy::too_many_arguments)]
    fn knowledge_change(
        &self,
        member: &Target,
        nation: &Nation,
        women: Option<bool>,
        level: Option<u8>,
        left: Option<&(u64, Vec<u8>)>,
        today: FmDate,
        blocks: &mut Vec<u64>,
    ) -> Result<(Patches, KnowledgeSet), MoveError> {
        if level.is_some_and(|level| level > MOST_KNOWLEDGE) {
            return Err(MoveError::UnknownKnowledge);
        }
        let places = self.knowledge_places()?;
        let (list, known) = self.known_nations(&places, member)?;
        let women = women.unwrap_or_else(|| {
            let kinds = known.iter().filter_map(|known| self.nation_of(&places, known.teams)).map(|(_, women)| women);
            kinds.fold(None, |all, women| Some(all.unwrap_or(true) && women)).unwrap_or(false)
        });
        // The nation is as the editor last read it, with national teams that point back at it.
        let teams = nation_uid(&self.process, &self.layout, nation.address)
            .filter(|&uid| Some(uid) == nation.uid)
            .and_then(|_| self.teams_of(&places, nation.address, women))
            .filter(|&teams| self.nation_of(&places, teams) == Some((nation.address, women)))
            .ok_or(MoveError::WrongTarget)?;
        let place = known.iter().position(|known| known.teams == teams);
        let before = place.map(|place| known[place].level);
        if before == level {
            return Err(MoveError::SameRelation);
        }
        let (mut patches, mut leaves) = (Patches::default(), None);
        match (place, level) {
            (Some(place), Some(level)) => patches.push(known[place].at + LEVEL, [known[place].level], [level]),
            (Some(place), None) => {
                let list = list.ok_or(MoveError::NoPeople)?;
                removal_patches(&list, place, &list.elements(&self.process)?, &mut patches);
                leaves = Some((known[place].at, self.process.read_bytes(known[place].at, RECORD)?));
            }
            (None, Some(level)) => {
                if known.len() as u64 >= MOST_NATIONS || !CAN_ALLOCATE {
                    return Err(MoveError::RelationsFull);
                }
                let made = match left {
                    Some((at, held)) if self.process.read_bytes(*at, RECORD).is_ok_and(|now| now == *held) => *at,
                    _ => self.new_known(teams, level, today, blocks)?,
                };
                // Among the others by the id of the teams, as the game has them.
                let uid = |teams: u64| self.process.read_u32(teams + places.national.container_uid).ok();
                let place = known.iter().take_while(|known| uid(known.teams) < uid(teams)).count();
                self.add_known(&places, member, list, place, made, &mut patches, blocks)?;
            }
            (None, None) => {}
        }
        let nation = nation.clone();
        Ok((patches, KnowledgeSet { member: *member, nation, women, before, after: level, left: leaves }))
    }

    /// A record that says that someone knows the football of the nation of `teams` as well as `level` says since `today`,
    /// in a block of the game's heap.
    fn new_known(&self, teams: u64, level: u8, today: FmDate, blocks: &mut Vec<u64>) -> Result<u64, MoveError> {
        let made = self.heap_block(RECORD)?;
        blocks.push(made);
        let mut bytes = [0u8; RECORD];
        bytes[..8].copy_from_slice(&teams.to_le_bytes());
        let day = DAY as usize;
        bytes[day..day + 4].copy_from_slice(&Kind::Date.encode(today.to_number(), &[0; 4]));
        bytes[LEVEL as usize] = level;
        self.process.write_bytes(made, &bytes)?;
        Ok(made)
    }

    /// The writes that put the record at `made` at `place` of the member's list, or into a list of its own for someone
    /// who had none.
    #[expect(clippy::too_many_arguments)]
    fn add_known(
        &self,
        places: &Places,
        member: &Target,
        list: Option<PointerList>,
        place: usize,
        made: u64,
        patches: &mut Patches,
        blocks: &mut Vec<u64>,
    ) -> Result<(), MoveError> {
        let list = match list {
            Some(list) => list,
            None => {
                let header = self.heap_block(LIST)?;
                blocks.push(header);
                patches.push(member.address + places.style.knowledge, 0u64.to_le_bytes(), header.to_le_bytes());
                PointerList::read_or_empty(&self.process, header)?.ok_or(MoveError::NoPeople)?
            }
        };
        self.insert_in_list(&list, &list.elements(&self.process)?, place, made, patches, blocks)
    }

    /// The list of the nations a member of staff knows, None for one without, and its records in their order.
    fn known_nations(&self, places: &Places, member: &Target) -> Result<(Option<PointerList>, Vec<Known>), MoveError> {
        self.person_block(member)?;
        let header = self.process.read_u64(member.address + places.style.knowledge)?;
        if header == 0 {
            return Ok((None, Vec::new()));
        }
        if !is_user_pointer(header) {
            return Err(MoveError::NoPeople);
        }
        let list = PointerList::read_or_empty(&self.process, header)?.ok_or(MoveError::NoPeople)?;
        if list.len() > MOST_NATIONS {
            return Err(MoveError::NoPeople);
        }
        let mut known = Vec::new();
        for at in list.elements(&self.process)? {
            let bytes = self.process.read_bytes(at, RECORD)?;
            let teams = u64::from_le_bytes(bytes[..8].try_into().expect("8 bytes"));
            known.push(Known { at, teams, level: bytes[LEVEL as usize] });
        }
        Ok((Some(list), known))
    }
}

/// Knowledge written in memory of the test's own, laid out as the game lays it out (see `Session::over`): Windows only.
#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::edit::Entity;
    use crate::session::Blocks;
    use fmlibre_mem::Process;

    #[test]
    fn a_nation_is_known_better_and_forgotten() {
        let memory = Blocks::new(12);
        let process = Process::open_read_write(std::process::id()).expect("the test opens its own process");
        let session = Session::over(process, crate::layout_for(27).expect("FM27 layout"));
        let places = session.knowledge_places().expect("placed");
        let (national, knowledge) = (places.national, places.style.knowledge);
        let uid = 103_738u32;
        session.put(memory.at(0) + session.layout.staff.uid, &uid.to_le_bytes());
        let member = Target { entity: Entity::Staff, uid, address: memory.at(0), shift: 0 };

        // Three nations, each with its men's teams, and the last with women's too.
        let teams = |place: u64, nation: u64, uid: u32, women: bool| {
            let at = memory.at(place);
            session.put(at + national.container_uid, &uid.to_le_bytes());
            session.put(at + national.container_women, &[u8::from(women)]);
            session.put_pointer(at + national.container_nation, nation);
            session.put_pointer(nation + if women { national.nation_women } else { national.nation_men }, at);
            at
        };
        let nations = [765u32, 769, 796].map(|uid| {
            let address = memory.at(1) + u64::from(uid % 7) * 0x200;
            session.put(address + session.layout.nation.uid, &uid.to_le_bytes());
            Nation { address, uid: Some(uid), name: uid.to_string() }
        });
        let men = [0, 1, 2].map(|n| teams(4 + n as u64, nations[n].address, nations[n].uid.unwrap_or(0), false));
        let women = teams(7, nations[2].address, 2_000_169_632, true);

        // He knows two; the list has room for one more.
        let (header, list, records) = (memory.at(2), memory.at(3), memory.at(8));
        for (place, (teams, level)) in [(men[0], 100u8), (men[1], 63)].into_iter().enumerate() {
            let at = records + (place * RECORD) as u64;
            session.put_pointer(at, teams);
            session.put(at + LEVEL, &[level]);
            session.put_pointer(list + 8 * place as u64, at);
        }
        for (at, value) in [(0, list), (8, list + 16), (16, list + 24)] {
            session.put_pointer(header + at, value);
        }
        session.put_pointer(member.address + knowledge, header);
        let known = || {
            let (_, known) = session.known_nations(&places, &member).expect("what he knows");
            known.iter().map(|known| (known.teams, known.level)).collect::<Vec<_>>()
        };
        assert_eq!(known(), [(men[0], 100), (men[1], 63)]);
        let today = FmDate::from_number(20_270_726).expect("a day");
        let put = |nation: &Nation, women: Option<bool>, level: Option<u8>, left: Option<&(u64, Vec<u8>)>| {
            let (patches, done) =
                session.knowledge_change(&member, nation, women, level, left, today, &mut Vec::new())?;
            session.write_patches(&patches.0)?;
            Ok::<_, MoveError>(done)
        };
        let set = |nation: &Nation, women: Option<bool>, level: Option<u8>| put(nation, women, level, None);
        let done = set(&nations[1], None, Some(90)).expect("better");
        assert_eq!((done.women, done.before, done.after), (false, Some(63), Some(90)));
        // One forgotten and remembered: the undo gives him the same record, with all the game had in it.
        session.put(records + LEVEL + 1, &[40]);
        let gone = set(&nations[0], Some(false), None).expect("forgotten");
        assert_eq!((gone.before, known()), (Some(100), vec![(men[1], 90)]));
        put(&nations[0], Some(false), gone.before, gone.left.as_ref()).expect("remembered");
        assert_eq!(known(), [(men[0], 100), (men[1], 90)]);
        assert_eq!(session.process.read_bytes(records + LEVEL, 2).expect("its levels"), [100, 40]);
        assert_eq!(set(&nations[0], Some(false), None).expect("forgotten").before, Some(100));
        assert_eq!(known(), [(men[1], 90)]);
        assert!(matches!(set(&nations[0], None, None), Err(MoveError::SameRelation)));
        assert!(matches!(set(&nations[1], None, Some(101)), Err(MoveError::UnknownKnowledge)));
        // One who is not as he was read, and one without women's teams.
        let elsewhere = Nation { uid: Some(1), ..nations[2].clone() };
        assert!(matches!(set(&elsewhere, None, Some(50)), Err(MoveError::WrongTarget)));
        assert!(matches!(set(&nations[1], Some(true), Some(50)), Err(MoveError::WrongTarget)));

        // A new one goes among the others by the id of its teams.
        let mut patches = Patches::default();
        let (held, _) = session.known_nations(&places, &member).expect("the list");
        let made = records + 0x400;
        session.put_pointer(made, women);
        session.add_known(&places, &member, held, 1, made, &mut patches, &mut Vec::new()).expect("added");
        session.write_patches(&patches.0).expect("written");
        assert_eq!(known().iter().map(|&(teams, _)| teams).collect::<Vec<_>>(), [men[1], women]);
        assert_eq!(session.nation_of(&places, women), Some((nations[2].address, true)));
    }
}
