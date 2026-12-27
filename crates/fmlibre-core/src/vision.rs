//! What a club's board and its supporters want of it: the objectives of its Club Vision page.
//!
//! The clubs of the biggest leagues, and the ones people manage, have a vision, which the record the game keeps of
//! their manager leads to: 205 of the 23,000 clubs of a save. It begins with a list of pointers to objectives (see
//! `club_records.rs`), objects of a class of their own that hold what is asked (a code), of what (a competition, a rival
//! club, a nation: a row of the game's tables), a number for some (an age, a contract's years, the worst place in the
//! table that still will do), how much it matters from 1 to 10, who asks it, and which part of the page it is in: the
//! club's culture, this season, one of the seasons after it, or what is past. The codes are told apart by the words the
//! game's own code picks for them (docs/recon/fm27-club-records.md).
//!
//! What the club should reach in its league or a cup this season is raised or lowered in place; a new objective is one
//! that needs no target, made after one the club has.

use std::cell::OnceCell;

use fmlibre_mem::is_user_pointer;
use serde::{Deserialize, Serialize};

use crate::club_records::{ClubList, ClubRecordSet, Held, date_bytes, i32_in, put, u16_in, u32_in};
use crate::clubs::ClubSummary;
use crate::date::FmDate;
use crate::edit::Target;
use crate::rtti::{class_of, mangled};
use crate::session::Session;
use crate::text::read_fm_string;
use crate::transfer::MoveError;

/// In a vision: the club it is of.
pub(crate) const CLUB: u64 = 0x30;

/// Where an objective has its values.
const TARGET: usize = 0x08;
const FROM: usize = 0x20;
const TO: usize = 0x24;
const VALUE: usize = 0x28;
const KIND: usize = 0x2C;
const IMPORTANCE: usize = 0x2D;
const COMPARED: usize = 0x34;
const WHOSE: usize = 0x38;
const JUDGED: usize = 0x39;
const SOURCE: usize = 0x3A;
const SECTION: usize = 0x3B;
const STATE: usize = 0x3C;

/// The class of the objectives with no competition for a target, which a new one is made after.
const PLAIN: &str = "db::CLUB_VISION_OBJECTIVE";

/// The target of an objective without one, and the sorts of those with one: the byte above the row.
const NO_TARGET: u32 = 0xFF7F_FFFF;
const COMPETITION: u8 = 0x19;
const RIVAL_CLUB: u8 = 0x03;
const NATION: u8 = 0x09;
const NATIONALITY: u8 = 0x0A;
const CONTINENT: u8 = 0x05;

/// Who asks for an objective.
const BOARD: u8 = 1;
const SUPPORTERS: u8 = 2;

/// The parts of the page: the club's culture, this season, and what is past, which no longer counts.
const CULTURE: u8 = 0;
const SEASON: u8 = 1;
const PAST: u8 = 6;

/// The codes from here up are news of the club in the same list, not something asked of it: a contract that runs out,
/// facilities that are done, a club for sale.
const NEWS: u8 = 0xFA;

/// How much an objective can matter; the page words it from "Favoured" to "Required".
pub const MOST_IMPORTANT: u8 = 10;

/// What a club can be asked for in its league, the best first: to win it, to challenge for the title, to finish in the
/// top half, in mid-table, and not to go down.
const WIN: u8 = 0x01;
const TITLE_CHALLENGE: u8 = 0x05;
const TOP_HALF: u8 = 0x07;
const MID_TABLE: u8 = 0x20;
const STAY_UP: u8 = 0x24;
const LEAGUE_GOALS: [u8; 5] = [WIN, TITLE_CHALLENGE, TOP_HALF, MID_TABLE, STAY_UP];

/// And in a cup: to win it, to challenge for it, to reach its latter stages, and to be competitive in it, each with the
/// number clubs have with it.
const CUP_GOALS: [(u8, i32); 4] = [(WIN, 0), (0x09, 2), (0x0A, 3), (0x21, 6)];
/// "At least the knockout stages", which only some cups have: it can be raised or lowered to one of the others.
const KNOCKOUT_STAGES: u8 = 0x0B;

/// An objective a club can be given: its code, the number it takes with the least and the most of it, and what the game
/// keeps beside the ones it makes itself.
struct New {
    kind: u8,
    number: Option<(i32, i32)>,
    culture: bool,
    source: u8,
    state: u32,
}

/// The ages a rule can be about, and the years a contract runs.
const AGES: Option<(i32, i32)> = Some((16, 45));
const YEARS: Option<(i32, i32)> = Some((1, 5));

/// The objectives a club can be given: how it plays (attacking, solid in defence, possession, direct, set pieces,
/// entertaining, counter-attacking, pressing); whom it signs (from the lower leagues, big names, under an age for the
/// first team or the future, from rivals, nobody over an age) and its own youth; how long contracts run (for those over
/// an age one, two or three years at most, some years at least for the first team); and how it deals.
const NEW: [New; 25] = [
    culture(0x96, None),
    culture(0x97, None),
    culture(0x98, None),
    culture(0x99, None),
    culture(0x9A, None),
    culture(0x9B, None),
    culture(0x9C, None),
    culture(0x9D, None),
    culture(0x78, None),
    culture(0x66, None),
    culture(0x67, None),
    culture(0x68, AGES),
    culture(0x69, AGES),
    culture(0x6A, None),
    culture(0x6B, AGES),
    rule(0x51, AGES, 0x01),
    rule(0x52, AGES, 0x01),
    rule(0x53, AGES, 0x01),
    rule(0x54, YEARS, 0x01),
    rule(0x55, None, 0x0C),
    rule(0x2E, None, 0x08),
    money(0x2B),
    money(0x2D),
    money(0x50),
    money(0x2F),
];

const fn culture(kind: u8, number: Option<(i32, i32)>) -> New {
    New { kind, number, culture: true, source: 0x15, state: 2 }
}

const fn rule(kind: u8, number: Option<(i32, i32)>, source: u8) -> New {
    New { kind, number, culture: false, source, state: 0 }
}

const fn money(kind: u8) -> New {
    New { kind, number: None, culture: false, source: 0x15, state: 2 }
}

/// What an objective is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectiveTarget {
    pub what: &'static str,
    pub uid: Option<u32>,
    pub name: Option<String>,
}

/// An objective as the app shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Objective {
    pub id: u64,
    /// The game's code for what is asked.
    pub kind: u8,
    pub target: Option<ObjectiveTarget>,
    /// The number that goes with it, for the kinds that have one worth showing: an age or years.
    pub number: Option<i32>,
    /// The least and the most of that number.
    pub range: Option<(i32, i32)>,
    /// 1 to 10.
    pub importance: u8,
    /// Whether the supporters ask for it, rather than the board.
    pub supporters: bool,
    /// Whether it is part of the club's culture, and for one of a later season the year it ends in.
    pub culture: bool,
    pub year: Option<u16>,
    /// The codes it can be raised or lowered to, its own among them; none for one that stays what it is.
    pub goals: Vec<u8>,
}

/// What an objective is to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectiveTerms {
    pub kind: u8,
    pub number: Option<i32>,
    pub importance: u8,
    /// Of a new one: whether the supporters ask for it.
    #[serde(default)]
    pub supporters: bool,
}

/// An objective a club can be given, for the window: its code, the least and the most of its number, and whether the
/// supporters can ask for it as well as the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewObjective {
    pub kind: u8,
    pub range: Option<(i32, i32)>,
    pub culture: bool,
}

/// The objectives a club can be given.
pub fn new_objectives() -> Vec<NewObjective> {
    NEW.iter().map(|new| NewObjective { kind: new.kind, range: new.number, culture: new.culture }).collect()
}

fn range_of(kind: u8) -> Option<(i32, i32)> {
    NEW.iter().find(|new| new.kind == kind).and_then(|new| new.number)
}

/// The number of a goal in a league of `teams` teams: the worst place, from 0, that is still good enough, as the clubs
/// of leagues of 18, 20 and 24 have it.
fn league_number(goal: u8, teams: usize) -> i32 {
    let teams = teams as i32;
    match goal {
        WIN => 0,
        TITLE_CHALLENGE => 1,
        TOP_HALF => (teams / 2 - 1).max(2),
        MID_TABLE => ((teams * 63 + 50) / 100).max(3),
        _ => (teams - 4).max(4),
    }
}

/// The codes the objective of `kind` in a competition can be raised or lowered to: a league's goals in the club's own
/// league, a cup's elsewhere.
fn goals_of(kind: u8, in_league: bool) -> Vec<u8> {
    let goals: Vec<u8> = if in_league {
        LEAGUE_GOALS.to_vec()
    } else if kind == KNOCKOUT_STAGES {
        CUP_GOALS.iter().map(|goal| goal.0).chain([kind]).collect()
    } else {
        CUP_GOALS.iter().map(|goal| goal.0).collect()
    };
    if goals.contains(&kind) { goals } else { Vec::new() }
}

/// The league a club plays in, for what it can be asked for there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InLeague {
    pub uid: Option<u32>,
    pub teams: usize,
}

/// The game's tables an objective's target is a row of, each read when the first one asks for it.
#[derive(Default)]
struct Tables {
    competitions: OnceCell<Vec<u64>>,
    clubs: OnceCell<Vec<u64>>,
    nations: OnceCell<Vec<u64>>,
    continents: OnceCell<Vec<u64>>,
}

/// The record `held` turned into what `terms` say, for a club in `league`; `in_league` whether its target is that
/// league.
fn changed(held: &Held, terms: &ObjectiveTerms, in_league: bool, league: InLeague) -> Result<Vec<u8>, MoveError> {
    let mut bytes = held.bytes.clone();
    if !(1..=MOST_IMPORTANT).contains(&terms.importance) {
        return Err(MoveError::BadRecord);
    }
    bytes[IMPORTANCE] = terms.importance;
    let kind = bytes[KIND];
    if kind != terms.kind {
        if bytes[TARGET + 3] != COMPETITION || !goals_of(kind, in_league).contains(&terms.kind) {
            return Err(MoveError::BadRecord);
        }
        let number = match in_league {
            true => league_number(terms.kind, league.teams),
            false => CUP_GOALS.iter().find(|goal| goal.0 == terms.kind).map_or(0, |goal| goal.1),
        };
        bytes[KIND] = terms.kind;
        put(&mut bytes, VALUE, number.to_le_bytes());
    } else if let Some((least, most)) = range_of(kind) {
        let number = terms.number.filter(|number| (least..=most).contains(number)).ok_or(MoveError::BadRecord)?;
        put(&mut bytes, VALUE, number.to_le_bytes());
    }
    Ok(bytes)
}

/// A new objective of `terms` from `today`, made after `model`: what makes it an object of its class, and the record
/// without a target that all of them share. `made_on` is where the game keeps the day it made one, which the editor
/// leaves at none (see `objective_made` in the layout's `[club.records]`).
fn new_bytes(model: &[u8], terms: &ObjectiveTerms, today: FmDate, made_on: u64) -> Result<Vec<u8>, MoveError> {
    let new = NEW.iter().find(|new| new.kind == terms.kind).ok_or(MoveError::BadRecord)?;
    let number = match new.number {
        Some((least, most)) => {
            terms.number.filter(|number| (least..=most).contains(number)).ok_or(MoveError::BadRecord)?
        }
        None => -1,
    };
    let asked = (1..=MOST_IMPORTANT).contains(&terms.importance) && (new.culture || !terms.supporters);
    if !asked {
        return Err(MoveError::BadRecord);
    }
    let mut bytes = model.to_vec();
    put(&mut bytes, TARGET, NO_TARGET.to_le_bytes());
    put(&mut bytes, FROM, date_bytes(Some(today)));
    put(&mut bytes, TO, date_bytes(None));
    put(&mut bytes, VALUE, number.to_le_bytes());
    put(&mut bytes, KIND, [terms.kind, terms.importance, 0, 0, 0, 0, 0, 0]);
    put(&mut bytes, made_on as usize, date_bytes(None));
    put(&mut bytes, COMPARED, (-1i32).to_le_bytes());
    bytes[WHOSE] = if terms.supporters { SUPPORTERS } else { BOARD };
    bytes[JUDGED] = 0;
    bytes[SOURCE] = if terms.supporters { 0 } else { new.source };
    bytes[SECTION] = if new.culture { CULTURE } else { SEASON };
    put(&mut bytes, STATE, new.state.to_le_bytes());
    Ok(bytes)
}

fn target_of(bytes: &[u8]) -> Option<(u8, usize)> {
    let target = u32_in(bytes, TARGET);
    (target != NO_TARGET && target != u32::MAX).then_some(((target >> 24) as u8, (target & 0xFF_FFFF) as usize))
}

impl Session {
    /// Where the vision of the club is, which begins with the list of its objectives: from its senior team by way of
    /// what the game keeps of the team's manager. None for a club without one, as most are.
    pub(crate) fn vision(&self, club: &Target) -> Result<Option<u64>, MoveError> {
        let r = self.records_layout()?;
        let teams = self.process.read_u64(club.address + self.layout.club.teams)?;
        let mut at = teams;
        for step in [0, r.team_record, r.team_manager, r.manager_vision] {
            if !is_user_pointer(at) {
                return Ok(None);
            }
            at = self.process.read_u64(at + step)?;
        }
        let of_the_club = is_user_pointer(at) && self.process.read_u64(at + CLUB)? == club.address;
        Ok(of_the_club.then_some(at))
    }

    /// What the board and the supporters of `club` want of it, as its page lists it: None for a club without a vision.
    /// `league` is the league it plays in.
    pub fn club_objectives(&self, club: &ClubSummary, league: InLeague) -> Result<Option<Vec<Objective>>, MoveError> {
        let target = club.target();
        if self.layout.club.records.is_none() || self.vision(&target)?.is_none() {
            return Ok(None);
        }
        let tables = Tables::default();
        let held = self.held_records(ClubList::Objectives, &target)?;
        let current = held.iter().filter(|held| held.bytes[SECTION] != PAST && held.bytes[KIND] < NEWS);
        Ok(Some(current.map(|held| self.objective(held, league, &tables)).collect()))
    }

    fn objective(&self, held: &Held, league: InLeague, tables: &Tables) -> Objective {
        let bytes = &held.bytes;
        let kind = bytes[KIND];
        let target = target_of(bytes).map(|(sort, row)| self.objective_target(sort, row, tables));
        let in_league = is_league(target.as_ref(), league);
        let range = range_of(kind);
        let year = u16_in(bytes, TO + 2);
        let section = bytes[SECTION];
        Objective {
            id: held.at,
            kind,
            goals: match target.as_ref().is_some_and(|target| target.what == "competition") {
                true => goals_of(kind, in_league),
                false => Vec::new(),
            },
            target,
            number: range.map(|_| i32_in(bytes, VALUE)),
            range,
            importance: bytes[IMPORTANCE],
            supporters: bytes[WHOSE] == SUPPORTERS,
            culture: section == CULTURE,
            year: (section > SEASON && year > 1900).then_some(year),
        }
    }

    /// What the row `row` of the table of a sort of target is.
    fn objective_target(&self, sort: u8, row: usize, tables: &Tables) -> ObjectiveTarget {
        let layout = &self.layout;
        let table = |cell: &OnceCell<Vec<u64>>, class: &'static str| -> Option<u64> {
            let rows = cell.get_or_init(|| self.table(class).unwrap_or_default());
            rows.get(row).copied().filter(|&at| is_user_pointer(at))
        };
        let nation = layout.nation.name;
        // A continent has its name where a nation has it.
        let (what, record, name, uid) = match sort {
            COMPETITION => {
                let places = layout.competition.as_ref().map(|c| (c.short_name, c.uid));
                let record = table(&tables.competitions, "COMP");
                ("competition", record, places.map(|places| places.0), places.map(|places| places.1))
            }
            RIVAL_CLUB => ("club", table(&tables.clubs, "CLUB"), Some(layout.club.short_name), Some(layout.club.uid)),
            NATION | NATIONALITY => {
                let what = if sort == NATION { "nation" } else { "nationality" };
                (what, table(&tables.nations, "NATION"), Some(nation), Some(layout.nation.uid))
            }
            CONTINENT => ("continent", table(&tables.continents, "CONTINENT"), Some(nation), None),
            _ => ("other", None, None, None),
        };
        let read = |at: u64| self.process.read_u64(at).ok();
        ObjectiveTarget {
            what,
            uid: record.zip(uid).and_then(|(record, at)| self.process.read_u32(record + at).ok()),
            name: record.zip(name).and_then(|(record, at)| read_fm_string(&self.process, read(record + at)?)),
        }
    }

    /// Has the objective `id` of `club` be as `terms` say, or gives the club a new one, or with no terms drops it.
    pub fn set_club_objective(
        &self,
        club: &ClubSummary,
        league: InLeague,
        id: Option<u64>,
        terms: Option<&ObjectiveTerms>,
    ) -> Result<ClubRecordSet, MoveError> {
        let target = club.target();
        let held = self.held_records(ClubList::Objectives, &target)?;
        match (id, terms) {
            (Some(id), Some(terms)) => {
                let held = held.iter().find(|held| held.at == id).ok_or(MoveError::GoneRecord)?;
                let of = target_of(&held.bytes).map(|(sort, row)| self.objective_target(sort, row, &Tables::default()));
                let bytes = changed(held, terms, is_league(of.as_ref(), league), league)?;
                self.change_record(ClubList::Objectives, &target, id, &bytes)
            }
            (None, Some(terms)) => {
                let today = self.game_date().ok_or(MoveError::NoDate)?;
                if !NEW.iter().any(|new| new.kind == terms.kind) {
                    return Err(MoveError::BadRecord);
                }
                let whose = if terms.supporters { SUPPORTERS } else { BOARD };
                let current = |held: &&Held| held.bytes[SECTION] != PAST;
                if held.iter().filter(current).any(|h| h.bytes[KIND] == terms.kind && h.bytes[WHOSE] == whose) {
                    return Err(MoveError::SameRecord);
                }
                let plain = mangled(PLAIN);
                let model = held
                    .iter()
                    .find(|held| class_of(&self.process, &self.plugin, held.at).as_deref() == Some(plain.as_str()))
                    .ok_or(MoveError::NoPeople)?;
                let bytes = new_bytes(&model.bytes, terms, today, self.records_layout()?.objective_made)?;
                self.add_record(ClubList::Objectives, &[target], &bytes)
            }
            (Some(id), None) => self.remove_record(ClubList::Objectives, &[target], id),
            (None, None) => Err(MoveError::SameRecord),
        }
    }
}

/// Whether an objective is about the league the club plays in.
fn is_league(target: Option<&ObjectiveTarget>, league: InLeague) -> bool {
    target.is_some_and(|target| target.what == "competition" && target.uid.is_some() && target.uid == league.uid)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: FmDate = FmDate { year: 2027, month: 7, day: 28 };
    const LEAGUE: InLeague = InLeague { uid: Some(11), teams: 20 };
    /// Where Windows keeps the day an objective was made, and where the Mac does.
    const MADE_ON: u64 = 0x30;
    const MADE_ON_MAC: u64 = 0x2E;

    fn held(target: u32, kind: u8, importance: u8, value: i32, [whose, section]: [u8; 2]) -> Held {
        let mut bytes = vec![0; ClubList::Objectives.size()];
        put(&mut bytes, TARGET, target.to_le_bytes());
        put(&mut bytes, VALUE, value.to_le_bytes());
        put(&mut bytes, KIND, [kind, importance]);
        bytes[WHOSE] = whose;
        bytes[SECTION] = section;
        Held { at: 0x4000, bytes }
    }

    fn terms(kind: u8, number: Option<i32>, importance: u8) -> ObjectiveTerms {
        ObjectiveTerms { kind, number, importance, supporters: false }
    }

    /// The numbers clubs of leagues of 18, 20 and 24 teams have with each goal.
    #[test]
    fn a_goal_in_a_league_goes_by_its_size() {
        let of = |teams| LEAGUE_GOALS.map(|goal| league_number(goal, teams));
        assert_eq!(of(18), [0, 1, 8, 11, 14]);
        assert_eq!(of(20), [0, 1, 9, 13, 16]);
        assert_eq!(of(24), [0, 1, 11, 15, 20]);
    }

    #[test]
    fn a_goal_is_raised_in_place() {
        let mid_table = held(0x1900_0007, MID_TABLE, 10, 13, [1, 1]);
        let bytes = changed(&mid_table, &terms(WIN, None, 5), true, LEAGUE).unwrap();
        assert_eq!((bytes[KIND], bytes[IMPORTANCE], i32_in(&bytes, VALUE)), (WIN, 5, 0));
        let bytes = changed(&mid_table, &terms(STAY_UP, None, 10), true, LEAGUE).unwrap();
        assert_eq!(i32_in(&bytes, VALUE), 16);
        // Mid-table is no goal in a cup, nor the latter stages one in a league.
        assert!(matches!(changed(&mid_table, &terms(0x0A, None, 10), true, LEAGUE), Err(MoveError::BadRecord)));
        let cup = held(0x1900_0295, 0x21, 2, 7, [1, 1]);
        assert!(matches!(changed(&cup, &terms(MID_TABLE, None, 2), false, LEAGUE), Err(MoveError::BadRecord)));
        let bytes = changed(&cup, &terms(0x0A, None, 2), false, LEAGUE).unwrap();
        assert_eq!((bytes[KIND], i32_in(&bytes, VALUE)), (0x0A, 3));
        // The number of what stays as it is stays too.
        let bytes = changed(&cup, &terms(0x21, None, 9), false, LEAGUE).unwrap();
        assert_eq!((i32_in(&bytes, VALUE), bytes[IMPORTANCE]), (7, 9));
        assert!(matches!(changed(&cup, &terms(0x21, None, 11), false, LEAGUE), Err(MoveError::BadRecord)));
    }

    #[test]
    fn a_rule_takes_another_age() {
        let rule = held(NO_TARGET, 0x51, 2, 30, [1, 1]);
        let bytes = changed(&rule, &terms(0x51, Some(33), 1), false, LEAGUE).unwrap();
        assert_eq!((i32_in(&bytes, VALUE), bytes[IMPORTANCE]), (33, 1));
        for bad in [terms(0x51, Some(60), 1), terms(0x51, None, 1), terms(0x52, Some(30), 1)] {
            assert!(matches!(changed(&rule, &bad, false, LEAGUE), Err(MoveError::BadRecord)), "{bad:?}");
        }
    }

    #[test]
    fn a_new_objective_is_made_after_another() {
        let mut model = held(0x0300_019E, 0x2C, 1, -1, [1, 1]);
        put(&mut model.bytes, 0, [0xAA; 8]);
        put(&mut model.bytes, 0x10, [0xBB; 8]);
        put(&mut model.bytes, COMPARED, 1_180_823i32.to_le_bytes());
        let bytes = new_bytes(&model.bytes, &terms(0x69, Some(21), 8), TODAY, MADE_ON).unwrap();
        assert_eq!((&bytes[..8], &bytes[0x10..0x18]), (&[0xAA; 8][..], &[0xBB; 8][..]));
        assert_eq!((target_of(&bytes), i32_in(&bytes, VALUE), i32_in(&bytes, COMPARED)), (None, 21, -1));
        // As the board's own of the club's culture: bytes 0x38 to 0x3B 01 00 15 00, then 2.
        assert_eq!((&bytes[WHOSE..=SECTION], u32_in(&bytes, STATE)), (&[1, 0, 0x15, 0][..], 2));
        let supporters = ObjectiveTerms { supporters: true, ..terms(0x96, None, 6) };
        let bytes = new_bytes(&model.bytes, &supporters, TODAY, MADE_ON).unwrap();
        assert_eq!((&bytes[WHOSE..=SECTION], u32_in(&bytes, STATE)), (&[2, 0, 0, 0][..], 2));
        let bytes = new_bytes(&model.bytes, &terms(0x54, Some(3), 4), TODAY, MADE_ON).unwrap();
        assert_eq!((&bytes[WHOSE..=SECTION], u32_in(&bytes, STATE)), (&[1, 0, 1, 1][..], 0));
        let supporters = ObjectiveTerms { supporters: true, ..terms(0x54, Some(3), 4) };
        for bad in [supporters, terms(0x54, Some(9), 4), terms(0x01, None, 4), terms(0x96, None, 0)] {
            assert!(matches!(new_bytes(&model.bytes, &bad, TODAY, MADE_ON), Err(MoveError::BadRecord)), "{bad:?}");
        }
    }

    /// No day it was made on, where the game keeps it, and nothing left of the model's beside it.
    #[test]
    fn a_new_objective_has_no_day_it_was_made_on() {
        let mut model = held(NO_TARGET, 0x69, 1, 21, [1, 0]);
        put(&mut model.bytes, 0x2E, [0xCC; 6]);
        for (made_on, after) in [(MADE_ON, [0, 0, 1, 0, 0x6C, 7]), (MADE_ON_MAC, [1, 0, 0x6C, 7, 0, 0])] {
            let bytes = new_bytes(&model.bytes, &terms(0x96, None, 6), TODAY, made_on).unwrap();
            assert_eq!((&bytes[KIND..=IMPORTANCE], &bytes[0x2E..0x34]), (&[0x96, 6][..], &after[..]));
        }
    }

    #[test]
    fn what_is_asked_in_a_competition_can_be_raised() {
        assert_eq!(goals_of(MID_TABLE, true), LEAGUE_GOALS);
        assert_eq!(goals_of(0x21, false), [WIN, 0x09, 0x0A, 0x21]);
        assert_eq!(goals_of(KNOCKOUT_STAGES, false), [WIN, 0x09, 0x0A, 0x21, KNOCKOUT_STAGES]);
        // Qualifying for Europe, and winning promotion, stay what they are.
        for kind in [0x02, 0x03, 0x10] {
            assert_eq!(goals_of(kind, false), [] as [u8; 0], "{kind:#x}");
        }
    }
}

/// A vision laid out in memory of the test's own (see `Session::over`): Windows only.
#[cfg(all(test, windows))]
mod memory_tests {
    use super::*;
    use crate::club_records::testing::Clubs;

    #[test]
    fn a_club_s_objectives_are_read_but_the_past_and_the_news() {
        let clubs = Clubs::new(1);
        let club = ClubSummary { address: clubs.club(0).address, ..ClubSummary::test(clubs.club(0).uid, "West Ham") };
        let league = InLeague { uid: Some(11), teams: 20 };
        let mut records = Vec::new();
        for (kind, value, whose, section, year) in [
            (0x51u8, 30i32, 1u8, 1u8, 0u16),
            (0x96, -1, 2, 0, 0),
            (0x28, -1, 1, 4, 2031),
            (0x2C, -1, 1, 6, 2027),
            (0xFC, -1, 1, 1, 0),
        ] {
            let mut bytes = vec![0; ClubList::Objectives.size()];
            put(&mut bytes, TARGET, NO_TARGET.to_le_bytes());
            put(&mut bytes, VALUE, value.to_le_bytes());
            put(&mut bytes, KIND, [kind, 7]);
            put(&mut bytes, TO, [5, 0]);
            put(&mut bytes, TO + 2, year.to_le_bytes());
            bytes[WHOSE] = whose;
            bytes[SECTION] = section;
            records.push(bytes);
        }
        clubs.fill(ClubList::Objectives, 0, &records, 1);
        let seen = || clubs.session.club_objectives(&club, league).expect("read").expect("a vision");
        let of = |o: &Objective| (o.kind, o.number, o.supporters, o.culture, o.year);
        assert_eq!(
            seen().iter().map(of).collect::<Vec<_>>(),
            [
                (0x51, Some(30), false, false, None),
                (0x96, None, true, true, None),
                (0x28, None, false, false, Some(2031))
            ]
        );
        // One leaves, and comes back between the others.
        let done = clubs.remove(ClubList::Objectives, &[club.target()], seen()[1].id).expect("dropped");
        assert_eq!(seen().iter().map(|o| o.kind).collect::<Vec<_>>(), [0x51, 0x28]);
        clubs.session.undo_club_record(&done).expect("undone");
        assert_eq!(seen().iter().map(|o| o.kind).collect::<Vec<_>>(), [0x51, 0x96, 0x28]);
        // A vision that is another club's is not this one's.
        let vision = clubs.session.vision(&club.target()).unwrap().expect("a vision");
        clubs.session.put_pointer(vision + CLUB, 0x1234_5678);
        assert_eq!(clubs.session.club_objectives(&club, league).unwrap(), None);
    }
}
