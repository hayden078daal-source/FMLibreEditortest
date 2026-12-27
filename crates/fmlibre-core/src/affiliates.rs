//! The clubs a club is affiliated with, as its Affiliates page lists them: those it is the main club of, and those whose
//! affiliate it is.
//!
//! Both clubs list the same record of 0x38 bytes (see `club_records.rs`): the main club and the affiliate, what the main
//! club pays the other each year, what the two have agreed on and what comes with it, each a word of bits, the day it
//! began and the day it ends, and what sort of a tie the game's database has it for. The words for the bits are the
//! game's own, found where its code picks them (docs/recon/fm27-club-records.md).
//!
//! The game keeps every affiliation in one more list, which it writes a save from and pays the yearly fees by; the
//! clubs get theirs from it when a save is loaded. So one that is made or ended goes into that list or leaves it as
//! well.
//!
//! The game keeps a club's own B teams, youth teams, academies and women's side among them. Those are left out: they
//! are not the club's to give away.

use fmlibre_mem::is_user_pointer;
use serde::{Deserialize, Serialize};

use crate::club_records::{ClubList, ClubRecordSet, Held, date_bytes, date_in, put, u32_in, u64_in};
use crate::date::FmDate;
use crate::edit::{Entity, Target};
use crate::session::Session;
use crate::text::read_fm_string;
use crate::transfer::{MoveError, PointerList};

/// Where an affiliation's record has its values.
const MAIN: usize = 0x00;
const AFFILIATE: usize = 0x08;
const FEE: usize = 0x10;
const AGREED: usize = 0x14;
const COMES_WITH: usize = 0x1C;
const START: usize = 0x20;
const END: usize = 0x24;
const DAYS: [usize; 2] = [0x28, 0x2C];
const SORT: usize = 0x30;
/// What follows the sort in 2,148 of the 2,669 plain affiliations of a save.
const REST: [u8; 7] = [0x32, 0x32, 0xFF, 0xFF, 0xFF, 0, 0];

/// The sort of a plain affiliation, which a new one is.
const PLAIN: u8 = 1;

/// The sorts that tie a club to a side of its own: a B, C, second, third or II team, a youth team shared with others,
/// an academy (which only the main club lists), and its women's or reserve side.
const OWN_SIDES: [u8; 9] = [4, 5, 6, 7, 8, 0x12, 0x16, 0x18, 0x19];

/// The most affiliations the game is taken to keep: a save held 8,721.
const MOST_OF_ALL: u64 = 1 << 18;

/// Set in nearly every record, whatever else the two agreed on.
const ANY: u32 = 0x1;

/// What two clubs agree on, by the bit that says it, in the order the game looks for one: a shared youth team, loans
/// nearby, a training ground shared, loans in the country, money for both, the youth teams of both, the main club's
/// first option on the players, loans abroad, work permits, experience for the young, the shop window for reserves,
/// help on the way up and help against going down. With none of them it is good for both.
pub const AFFILIATIONS: [u32; 13] =
    [0x4_0000, 0x20, 0x10, 0x40, 0x200, 0x1000, 0x800, 0x400, 0x80, 0x4000, 0x8000, 0x1_0000, 0x2_0000];

/// The game takes this one for the main club's first option too.
const FIRST_OPTION_TOO: u32 = 0x100;

/// Money for both is always kept with this bit.
const MONEY: u32 = 0x200;
const WITH_MONEY: u32 = 0x8;

/// What can come with an affiliation, by the number of its bit: the main club lends players (2) and has the first
/// option on the other's (3), a yearly friendly whose gate the affiliate keeps (4), the affiliate's young train with the
/// main club (5), the main club's goods sold in the affiliate's country (13), scouting shared (14), the affiliate uses
/// the main club's training ground (16), the main club borrows players (17), and sends its young (19) and its fringe
/// players (20). The game knows others, which stay as they are.
pub const BENEFITS: [u8; 10] = [2, 3, 4, 5, 13, 14, 16, 17, 19, 20];

/// Set for an affiliation with a yearly fee.
const PAID: u32 = 1 << 9;

/// The most a yearly fee can be, in pounds.
pub const MOST_PAID: u32 = 500_000_000;

/// An affiliated club as the app shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Affiliation {
    pub id: u64,
    /// The other club.
    pub club: u32,
    pub name: Option<String>,
    /// Whether the other one is the main club of the two.
    pub main: bool,
    /// What the two agreed on: one of [`AFFILIATIONS`], 0 for none of them.
    pub kind: u32,
    /// Pounds the main club pays the other each year.
    pub fee: u32,
    /// Those of [`BENEFITS`] that come with it.
    pub benefits: Vec<u8>,
    pub start: Option<FmDate>,
    pub end: Option<FmDate>,
}

/// What an affiliation is to be.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AffiliationTerms {
    pub kind: u32,
    pub fee: u32,
    pub benefits: Vec<u8>,
}

/// What the two clubs agreed on, as the game picks it from the bits.
fn kind_of(bits: u32) -> u32 {
    let bits = if bits & FIRST_OPTION_TOO != 0 { bits | 0x800 } else { bits };
    AFFILIATIONS.into_iter().find(|&kind| bits & kind != 0).unwrap_or(0)
}

/// Whether the record is an affiliation of two clubs, rather than a club's tie to a side of its own or something the
/// game's page does not list.
fn is_shown(bytes: &[u8]) -> bool {
    !OWN_SIDES.contains(&bytes[SORT]) && u32_in(bytes, AGREED) != 0
}

/// The record `terms` ask for: `held` turned into it, or a new one from `today` of the club at `main` with the one at
/// `affiliate`.
fn affiliation_bytes(
    held: Option<&Held>,
    [main, affiliate]: [u64; 2],
    terms: &AffiliationTerms,
    today: FmDate,
) -> Result<Vec<u8>, MoveError> {
    let known = terms.kind == 0 || AFFILIATIONS.contains(&terms.kind);
    if !known || terms.fee > MOST_PAID || terms.benefits.iter().any(|benefit| !BENEFITS.contains(benefit)) {
        return Err(MoveError::BadRecord);
    }
    let mut bytes = held.map_or_else(
        || {
            let mut new = vec![0; ClubList::Affiliates.size()];
            put(&mut new, MAIN, main.to_le_bytes());
            put(&mut new, AFFILIATE, affiliate.to_le_bytes());
            put(&mut new, AGREED, ANY.to_le_bytes());
            put(&mut new, START, date_bytes(Some(today)));
            for at in [END, DAYS[0], DAYS[1]] {
                put(&mut new, at, date_bytes(None));
            }
            new[SORT] = PLAIN;
            put(&mut new, SORT + 1, REST);
            new
        },
        |held| held.bytes.clone(),
    );
    let agreed = u32_in(&bytes, AGREED);
    if held.is_none() || kind_of(agreed) != terms.kind {
        let all = AFFILIATIONS.iter().fold(FIRST_OPTION_TOO | WITH_MONEY, |all, kind| all | kind);
        let money = if terms.kind == MONEY { WITH_MONEY } else { 0 };
        put(&mut bytes, AGREED, (agreed & !all | ANY | terms.kind | money).to_le_bytes());
    }
    let mut comes_with = u32_in(&bytes, COMES_WITH);
    for benefit in BENEFITS {
        let bit = 1 << benefit;
        comes_with = if terms.benefits.contains(&benefit) { comes_with | bit } else { comes_with & !bit };
    }
    let fee = fee_of(&bytes);
    if fee != terms.fee {
        put(&mut bytes, FEE, terms.fee.to_le_bytes());
        comes_with = if terms.fee == 0 { comes_with & !PAID } else { comes_with | PAID };
    }
    put(&mut bytes, COMES_WITH, comes_with.to_le_bytes());
    Ok(bytes)
}

fn fee_of(bytes: &[u8]) -> u32 {
    match u32_in(bytes, FEE) {
        u32::MAX => 0,
        fee => fee,
    }
}

impl Session {
    /// Where every affiliation of the game is, as its list of them all has them.
    pub fn affiliations_listed(&self) -> Result<Vec<u64>, MoveError> {
        self.every_affiliation().map(|(_, elements)| elements)
    }

    /// The list of every affiliation, and what it holds.
    pub(crate) fn every_affiliation(&self) -> Result<(PointerList, Vec<u64>), MoveError> {
        let at = match self.affiliations_at.get() {
            Some(at) => *at,
            None => {
                let beside = self.layout.database.as_ref().ok_or(MoveError::NoPeople)?.affiliations;
                let mut places = self.beside_the_clubs_table(beside).into_iter();
                let at = places.find(|&at| self.holds_affiliations(at)).ok_or(MoveError::NoPeople)?;
                *self.affiliations_at.get_or_init(|| at)
            }
        };
        self.affiliations_from(at)
    }

    fn affiliations_from(&self, at: u64) -> Result<(PointerList, Vec<u64>), MoveError> {
        let header = Some(self.process.read_u64(at)?).filter(|&header| is_user_pointer(header));
        let list = PointerList::read_up_to(&self.process, header.ok_or(MoveError::NoPeople)?, MOST_OF_ALL)?;
        let list = list.ok_or(MoveError::NoPeople)?;
        let elements = list.elements(&self.process)?;
        Ok((list, elements))
    }

    /// Whether the list the plugin points at from `at` is the one of every affiliation: one of the first there is in the
    /// list of the club it names as the main one.
    fn holds_affiliations(&self, at: u64) -> bool {
        let Ok((_, elements)) = self.affiliations_from(at) else {
            return false;
        };
        elements.into_iter().filter(|&at| is_user_pointer(at)).take(64).any(|at| {
            let main = self.process.read_u64(at + MAIN as u64).ok().filter(|&main| is_user_pointer(main));
            main.and_then(|main| self.club_at(main).ok())
                .and_then(|main| self.held_records(ClubList::Affiliates, &main).ok())
                .is_some_and(|held| held.iter().any(|held| held.at == at))
        })
    }

    /// The club whose object is at `address`.
    fn club_at(&self, address: u64) -> Result<Target, MoveError> {
        let uid = self.process.read_u32(address + self.layout.club.uid)?;
        Ok(Target { entity: Entity::Club, uid, address, shift: 0 })
    }

    /// The clubs `club` is affiliated with, in the game's order, without its own sides.
    pub fn club_affiliations(&self, club: &Target) -> Result<Vec<Affiliation>, MoveError> {
        let held = self.held_records(ClubList::Affiliates, club)?;
        held.iter().filter(|held| is_shown(&held.bytes)).map(|held| self.affiliation(club, held)).collect()
    }

    fn affiliation(&self, club: &Target, held: &Held) -> Result<Affiliation, MoveError> {
        let bytes = &held.bytes;
        let (main, affiliate) = (u64_in(bytes, MAIN), u64_in(bytes, AFFILIATE));
        let other = if main == club.address { affiliate } else { main };
        if (main != club.address && affiliate != club.address) || !is_user_pointer(other) {
            return Err(MoveError::NoPeople);
        }
        let comes_with = u32_in(bytes, COMES_WITH);
        Ok(Affiliation {
            id: held.at,
            club: self.process.read_u32(other + self.layout.club.uid)?,
            name: read_fm_string(&self.process, self.process.read_u64(other + self.layout.club.name)?),
            main: other == main,
            kind: kind_of(u32_in(bytes, AGREED)),
            fee: fee_of(bytes),
            benefits: BENEFITS.into_iter().filter(|benefit| comes_with & (1 << benefit) != 0).collect(),
            start: date_in(bytes, START),
            end: date_in(bytes, END),
        })
    }

    /// Has the affiliation `id` of `club` be as `terms` say, or with no terms ends it: in the lists of both clubs.
    pub fn change_affiliation(
        &self,
        club: &Target,
        id: u64,
        terms: Option<&AffiliationTerms>,
    ) -> Result<ClubRecordSet, MoveError> {
        let today = self.game_date().ok_or(MoveError::NoDate)?;
        let held = self.held_records(ClubList::Affiliates, club)?;
        let held = held.iter().find(|held| held.at == id && is_shown(&held.bytes)).ok_or(MoveError::GoneRecord)?;
        if let Some(terms) = terms {
            let bytes = affiliation_bytes(Some(held), [0; 2], terms, today)?;
            return self.change_record(ClubList::Affiliates, club, id, &bytes);
        }
        let [main, affiliate] = [MAIN, AFFILIATE].map(|at| self.club_at(u64_in(&held.bytes, at)));
        self.remove_record(ClubList::Affiliates, &[main?, affiliate?], id)
    }

    /// Makes `affiliate` an affiliated club of `main` from the game's day on.
    pub fn add_affiliation(
        &self,
        main: &Target,
        affiliate: &Target,
        terms: &AffiliationTerms,
    ) -> Result<ClubRecordSet, MoveError> {
        let today = self.game_date().ok_or(MoveError::NoDate)?;
        let pair = [main.address, affiliate.address];
        let between = |held: &Held| {
            let two = [MAIN, AFFILIATE].map(|at| u64_in(&held.bytes, at));
            two == pair || two == [pair[1], pair[0]]
        };
        if pair[0] == pair[1] || self.held_records(ClubList::Affiliates, main)?.iter().any(between) {
            return Err(MoveError::SameRecord);
        }
        let bytes = affiliation_bytes(None, pair, terms, today)?;
        self.add_record(ClubList::Affiliates, &[*main, *affiliate], &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: FmDate = FmDate { year: 2027, month: 7, day: 28 };

    fn terms(kind: u32, fee: u32, benefits: &[u8]) -> AffiliationTerms {
        AffiliationTerms { kind, fee, benefits: benefits.to_vec() }
    }

    /// The words the game picks for the bits of a record: Troyes and Manchester City have 0x801, a local partnership
    /// with loans 0x21.
    #[test]
    fn the_kind_is_the_one_the_game_picks() {
        for (bits, kind) in
            [(0x801, 0x800), (0x101, 0x800), (0x21, 0x20), (0x821, 0x20), (0x209, 0x200), (0x1, 0), (0x40001, 0x40000)]
        {
            assert_eq!(kind_of(bits), kind, "{bits:#x}");
        }
    }

    #[test]
    fn a_new_affiliation_is_a_plain_one_from_today() {
        let bytes = affiliation_bytes(None, [0x1000, 0x2000], &terms(0x800, 0, &[3, 14]), TODAY).unwrap();
        assert_eq!((u64_in(&bytes, MAIN), u64_in(&bytes, AFFILIATE)), (0x1000, 0x2000));
        assert_eq!((u32_in(&bytes, AGREED), u32_in(&bytes, COMES_WITH), u32_in(&bytes, FEE)), (0x801, 0x4008, 0));
        assert_eq!((date_in(&bytes, START), date_in(&bytes, END)), (Some(TODAY), None));
        assert_eq!(bytes[SORT..], [1, 0x32, 0x32, 0xFF, 0xFF, 0xFF, 0, 0]);
        assert!(is_shown(&bytes));
        // Money for both comes with its other bit.
        let bytes = affiliation_bytes(None, [1, 2], &terms(0x200, 50_000, &[]), TODAY).unwrap();
        assert_eq!((u32_in(&bytes, AGREED), u32_in(&bytes, COMES_WITH), fee_of(&bytes)), (0x209, PAID, 50_000));
    }

    #[test]
    fn only_what_the_terms_name_is_changed() {
        let mut bytes = affiliation_bytes(None, [1, 2], &terms(0x20, 0, &[2]), TODAY).unwrap();
        // A bit of the game's own, and a fee that stands for none.
        put(&mut bytes, COMES_WITH, 0x104u32.to_le_bytes());
        put(&mut bytes, FEE, u32::MAX.to_le_bytes());
        put(&mut bytes, AGREED, 0x121u32.to_le_bytes());
        let held = Held { at: 0x5000, bytes: bytes.clone() };
        let set = |terms: AffiliationTerms| affiliation_bytes(Some(&held), [0; 2], &terms, TODAY).unwrap();
        assert_eq!(set(terms(0x20, 0, &[2])), bytes);
        let paid = set(terms(0x40, 90_000, &[2, 17]));
        assert_eq!((u32_in(&paid, AGREED), fee_of(&paid)), (0x41, 90_000));
        assert_eq!(u32_in(&paid, COMES_WITH), 0x104 | PAID | 1 << 17);
        let back = affiliation_bytes(Some(&Held { at: 1, bytes: paid }), [0; 2], &terms(0, 0, &[]), TODAY).unwrap();
        assert_eq!((u32_in(&back, AGREED), u32_in(&back, COMES_WITH), fee_of(&back)), (1, 0x100, 0));
        for bad in [terms(0x3, 0, &[]), terms(0, MOST_PAID + 1, &[]), terms(0, 0, &[9])] {
            assert!(matches!(affiliation_bytes(Some(&held), [0; 2], &bad, TODAY), Err(MoveError::BadRecord)));
        }
    }

    #[test]
    fn a_club_s_own_sides_are_left_out() {
        let mut bytes = affiliation_bytes(None, [1, 2], &terms(0, 0, &[]), TODAY).unwrap();
        for (sort, shown) in [(1, true), (3, true), (4, false), (0x10, true), (0x12, false), (0x16, false)] {
            bytes[SORT] = sort;
            assert_eq!(is_shown(&bytes), shown, "{sort:#x}");
        }
        bytes[SORT] = 0x11;
        put(&mut bytes, AGREED, 0u32.to_le_bytes());
        assert!(!is_shown(&bytes));
    }
}

/// Affiliations of clubs in memory of the test's own (see `Session::over`): Windows only.
#[cfg(all(test, windows))]
mod memory_tests {
    use super::*;
    use crate::club_records::testing::Clubs;

    #[test]
    fn both_clubs_list_the_same_affiliation() {
        let clubs = Clubs::new(2);
        let [main, other] = [clubs.club(0), clubs.club(1)];
        let today = FmDate { year: 2027, month: 7, day: 28 };
        let terms = AffiliationTerms { kind: 0x800, fee: 25_000, benefits: vec![3] };
        let bytes = affiliation_bytes(None, [main.address, other.address], &terms, today).unwrap();
        clubs.fill(ClubList::Affiliates, 0, &[], 1);
        clubs.fill(ClubList::Affiliates, 1, &[], 1);
        let done = clubs.add(ClubList::Affiliates, &[main, other], &bytes).expect("added");
        let seen = |club: &Target| clubs.session.club_affiliations(club).expect("affiliations");
        // The game's list of them all has it too, and is known by it.
        let every = || clubs.session.every_affiliation().expect("the list of all").1;
        assert_eq!(every(), [done.id]);
        assert!(clubs.session.holds_affiliations(clubs.every()));
        assert_eq!((seen(&main)[0].club, seen(&main)[0].main), (other.uid, false));
        assert_eq!((seen(&other)[0].club, seen(&other)[0].main), (main.uid, true));
        assert_eq!(
            (seen(&main)[0].kind, seen(&main)[0].fee, seen(&main)[0].benefits.clone()),
            (0x800, 25_000, vec![3])
        );
        // One that ends leaves all three, and comes back to them.
        let ended = clubs.remove(ClubList::Affiliates, &[main, other], done.id).expect("ended");
        assert_eq!((seen(&main).len(), seen(&other).len(), every().len()), (0, 0, 0));
        assert!(!clubs.session.holds_affiliations(clubs.every()));
        clubs.session.undo_club_record(&ended).expect("undone");
        assert_eq!((seen(&main).len(), seen(&other).len(), every()), (1, 1, vec![done.id]));
        clubs.session.undo_club_record(&done).expect("undone");
        assert_eq!((seen(&main).len(), seen(&other).len(), every().len()), (0, 0, 0));
    }

    #[test]
    fn a_new_affiliation_takes_a_slot_of_the_game_s_pool() {
        let clubs = Clubs::new(2);
        let both = [clubs.club(0), clubs.club(1)];
        let today = FmDate { year: 2027, month: 7, day: 28 };
        let terms = AffiliationTerms { kind: 0x20, fee: 0, benefits: vec![] };
        let bytes = affiliation_bytes(None, [both[0].address, both[1].address], &terms, today).unwrap();
        for club in 0..2 {
            clubs.fill(ClubList::Affiliates, club, &[], 1);
        }
        let first = clubs.pool(3);
        let done = clubs.make(&both, &bytes).expect("added");
        assert_eq!(done.id, first + 0x38);
        assert_eq!(clubs.session.every_affiliation().expect("the list of all").1, [first, done.id]);
        assert_eq!(clubs.held(ClubList::Affiliates, 1), [Held { at: done.id, bytes }]);
        let pool = clubs.session.pool_holding(first, 0x38).expect("the pool");
        assert_eq!((pool.free, pool.used, pool.first_free), (1, 2, first + 0x70));
        // Out again it stays where it was: an undo can bring the same one back.
        clubs.session.undo_club_record(&done).expect("undone");
        assert_eq!(clubs.session.every_affiliation().expect("the list of all").1, [first]);
        assert_eq!(clubs.held(ClubList::Affiliates, 0), []);
    }
}
