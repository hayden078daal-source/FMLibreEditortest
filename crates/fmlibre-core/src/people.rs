//! What the game keeps of every person beside his ratings, his job and his contract, whether he plays or works at a
//! club: whom he likes and dislikes (see `bonds.rs`), what he speaks (see `languages.rs`), whether he still plays for his
//! country, his coaching licence, and how much he would like each job in football once he plays no more.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::bonds::{Bond, BondKind};
use crate::edit::Target;
use crate::languages::Spoken;
use crate::promises::Promise;
use crate::session::Session;
use crate::transfer::MoveError;

/// The key of the coaching licence among the fields.
pub const COACHING_LICENCE: &str = "coaching_licence";

/// The lowest coaching licence: 1 is the highest, Continental Pro, then Continental A, B and C, and National A, B and C.
pub const LOWEST_LICENCE: i64 = 7;

/// The jobs in football a person is more or less interested in, in the order the game stores them.
pub const JOB_INTERESTS: [&str; 15] = [
    "manager",
    "assistant",
    "coach",
    "physio",
    "scout",
    "goalkeeping_coach",
    "fitness_coach",
    "set_piece_coach",
    "chairperson",
    "director_of_football",
    "youth_development",
    "loan_manager",
    "analyst",
    "sports_scientist",
    "technical_director",
];

/// What a profile shows of the person, whether he plays or works at a club.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonDetails {
    /// The clubs and people he likes and dislikes, the strongest ties first.
    pub bonds: Vec<Bond>,
    /// What he speaks, his own language first.
    pub languages: Vec<Spoken>,
    /// Whether he has retired from international football.
    pub international_retired: bool,
    /// His coaching licence: 1 the highest to 7, below 0 while he studies for it, 0 for none.
    pub coaching_licence: i8,
    /// How much he would like each of [`JOB_INTERESTS`], 1 to 20; None where the game has given him no plan yet.
    pub job_interests: Option<BTreeMap<&'static str, u8>>,
    /// The promises he gave or was given, those that end first first.
    pub promises: Vec<Promise>,
    /// How he feels about each human manager of the save; [`Session::person_details`] leaves it empty, as it does not
    /// know who they are.
    pub managers: Vec<ManagerBond>,
}

/// How someone feels about a human manager: the strength of his tie to them, 0 without one (see [`crate::Bond`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagerBond {
    pub uid: u32,
    pub name: String,
    pub strength: i16,
}

impl PersonDetails {
    /// How he feels about the person `uid`, 0 for neither good nor bad.
    pub fn feels_about(&self, uid: u32) -> i16 {
        let tie = self.bonds.iter().find(|bond| bond.kind == BondKind::Person && bond.uid == uid);
        tie.map_or(0, |bond| bond.strength)
    }
}

impl Session {
    /// What the game keeps of `person` beside his ratings, his job and his contract, or None where the layout does not
    /// place it.
    pub fn person_details(&self, person: &Target) -> Option<PersonDetails> {
        self.layout.person.as_ref()?;
        self.read_person(person).ok()
    }

    /// What does not check out of the lists is left out, and the rest shown.
    fn read_person(&self, person: &Target) -> Result<PersonDetails, MoveError> {
        let l = self.person_layout()?;
        let block = self.person_block(person)?;
        let mut bonds = self.bonds(person).unwrap_or_default();
        bonds.sort_by_key(|bond| std::cmp::Reverse(bond.strength.abs()));
        let licence = self.process.read_bytes(block + l.coaching_licence, 1)?[0].cast_signed();
        let job_interests = match self.job_interests_at(block)? {
            Some(at) => {
                let held = self.process.read_bytes(at, JOB_INTERESTS.len())?;
                Some(JOB_INTERESTS.into_iter().zip(held).collect())
            }
            None => None,
        };
        Ok(PersonDetails {
            bonds,
            languages: self.spoken_languages(person).unwrap_or_default(),
            international_retired: self.retired_from_internationals(person).unwrap_or_default(),
            // 8 is no qualifications, as 0 is.
            coaching_licence: if i64::from(licence.unsigned_abs()) > LOWEST_LICENCE { 0 } else { licence },
            job_interests,
            promises: self.promises(person).unwrap_or_default(),
            managers: Vec::new(),
        })
    }

    /// Where the record of how much a person would like each job is, whose block is at `block`; None for one without. The
    /// game packs these records, 15 bytes each, so one can start at any address.
    pub(crate) fn job_interests_at(&self, block: u64) -> fmlibre_mem::Result<Option<u64>> {
        let Some(person) = &self.layout.person else {
            return Ok(None);
        };
        let at = self.process.read_u64(block + person.job_interest)?;
        Ok((0x1_0000..0x7FFF_FFFF_0000).contains(&at).then_some(at))
    }
}
