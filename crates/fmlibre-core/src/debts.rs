//! What a club owes: its loans and other debts, as its Debts And Loans page lists them (#118).
//!
//! A club's info record keeps a list of pointers to a record of 0x1C bytes for each (see `club_records.rs`): the whole
//! amount, the monthly payment and the interest in it, an amount due at once on promotion, the day it ends and the day
//! it began, and its kind. The names of the kinds, and how much of a debt is left, are as the game's own code has them:
//! of a debt paid month by month, as many payments without their interest as there are months of 30 days to its end,
//! and never more than the whole; of one repaid at once, all of it (docs/recon/fm27-club-debts.md).

use serde::{Deserialize, Serialize};

use crate::club_records::{ClubList, ClubRecordSet, Held, date_bytes, date_in, i32_in, put};
use crate::date::FmDate;
use crate::edit::Target;
use crate::scouting::days_between;
use crate::session::Session;
use crate::transfer::MoveError;

/// Where a debt's record has its values.
const ORIGINAL: usize = 0x00;
const PAYMENT: usize = 0x04;
const INTEREST: usize = 0x08;
const END: usize = 0x10;
const START: usize = 0x14;
const KIND: usize = 0x18;
/// 1 in every record seen, and 1 for a debt of which only the interest is paid.
const HELD: usize = 0x19;
const INTEREST_ONLY: usize = 0x1A;

/// The kinds the game names; it takes any other for a bank loan.
const KINDS: u8 = 17;

/// The kinds that are repaid at once: a gift the club gives back when its chairperson leaves, loans due on promotion or
/// once the club is established, one whose interest is paid with it, and one repaid in part on promotion.
const REPAID_AT_ONCE: [u8; 5] = [8, 10, 11, 13, 14];

/// The kinds a new debt can be of: a loan, a bank's, the chairperson's, a director's, another debt and a mortgage. The
/// others say more than the editor asks for.
pub const NEW_DEBTS: [u8; 6] = [1, 16, 2, 12, 0, 15];

/// The most a debt can be, in pounds, and the most interest of a year, in hundredths of a percent.
pub const MOST_OWED: u32 = 2_000_000_000;
pub const MOST_INTEREST: u32 = 5_000;

/// The days the game takes a month for when it counts what is left.
const MONTH: i64 = 30;

/// A debt as the app shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Debt {
    pub id: u64,
    /// By the game's code: 1 a bank loan, 16 a mortgage.
    pub kind: u8,
    /// Pounds: the whole of it, and what is left today without the interest.
    pub original: u32,
    pub left: u32,
    /// Pounds a month, the interest among them; 0 for a debt repaid at once.
    pub payment: u32,
    /// The interest of a year, in hundredths of a percent of the whole.
    pub interest: u32,
    pub start: Option<FmDate>,
    pub end: Option<FmDate>,
    /// Whether it is paid month by month, rather than at once.
    pub monthly: bool,
}

/// What a debt is to be. `end` is a number like 20310630.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebtTerms {
    /// Of a new debt; one the club has keeps its own.
    pub kind: u8,
    /// Pounds; None for a debt the club has to go on with what is left of it.
    pub left: Option<u32>,
    pub interest: u32,
    pub end: i64,
}

/// The months the game counts from `today` to `end`: whole ones of 30 days, and one for less than that; none once it is
/// over.
fn months_left(today: FmDate, end: FmDate) -> i64 {
    let days = days_between(today, end);
    if days <= 0 { 0 } else { (days / MONTH).max(1) }
}

/// The debt a record holds on the day `today`; None where it does not read as one.
fn debt_of(held: &Held, today: FmDate) -> Option<Debt> {
    let bytes = &held.bytes;
    let original = u32::try_from(i32_in(bytes, ORIGINAL)).ok()?;
    // The database has -1 for no interest.
    let [payment, interest] = [PAYMENT, INTEREST].map(|at| i32_in(bytes, at).max(0) as u32);
    let (start, end) = (date_in(bytes, START), date_in(bytes, END));
    let kind = bytes[KIND];
    if kind >= KINDS || start.zip(end).is_some_and(|(start, end)| end < start) {
        return None;
    }
    let monthly = !REPAID_AT_ONCE.contains(&kind) && bytes[INTEREST_ONLY] == 0;
    let left = if monthly {
        let months = end.map_or(0, |end| months_left(today, end));
        (i64::from(payment.saturating_sub(interest)) * months).min(i64::from(original)) as u32
    } else {
        original
    };
    Some(Debt {
        id: held.at,
        kind,
        original,
        left,
        payment: if monthly { payment } else { 0 },
        interest: if monthly { yearly(interest, original) } else { 0 },
        start,
        end,
        monthly,
    })
}

/// The interest of a year in hundredths of a percent, for `interest` pounds a month on `original`: to a tenth of a
/// percent, as the pounds are whole.
fn yearly(interest: u32, original: u32) -> u32 {
    if original == 0 {
        return 0;
    }
    let tenths = (f64::from(interest) * 12.0 * 1_000.0 / f64::from(original)).round();
    (tenths * 10.0) as u32
}

/// The interest of a month, in pounds.
fn monthly(yearly: u32, original: u32) -> u32 {
    (f64::from(original) * f64::from(yearly) / 120_000.0).round() as u32
}

/// The record of a debt that is to be as `terms` say from `today`: `held` turned into it, which keeps what they do not
/// change, or a new one.
fn debt_bytes(held: Option<&Held>, terms: &DebtTerms, today: FmDate) -> Result<Vec<u8>, MoveError> {
    let end = FmDate::from_number(terms.end).ok_or(MoveError::BadRecord)?;
    let was = match held {
        Some(held) => Some(debt_of(held, today).ok_or(MoveError::GoneRecord)?),
        None => None,
    };
    let left = terms.left.or(was.as_ref().map(|was| was.left)).ok_or(MoveError::BadRecord)?;
    // A debt the club has can begin on a day still to come, and ends after it.
    let begins = was.as_ref().and_then(|was| was.start).map_or(today, |start| start.max(today));
    let new = was.is_some() || (NEW_DEBTS.contains(&terms.kind) && left > 0);
    if !new || left > MOST_OWED || terms.interest > MOST_INTEREST || end <= begins {
        return Err(MoveError::BadRecord);
    }
    let mut bytes = held.map_or_else(|| vec![0; ClubList::Debts.size()], |held| held.bytes.clone());
    let same_left = was.as_ref().is_some_and(|was| was.left == left);
    let same_end = was.as_ref().is_some_and(|was| was.end == Some(end));
    if !same_end {
        put(&mut bytes, END, date_bytes(Some(end)));
    }
    if was.as_ref().is_some_and(|was| !was.monthly) {
        // The whole of it is what is left. What is paid of it until then goes down or up with it.
        if !same_left {
            let original = i32_in(&bytes, ORIGINAL).max(1);
            for at in [PAYMENT, INTEREST] {
                let part = f64::from(i32_in(&bytes, at)) * f64::from(left) / f64::from(original);
                put(&mut bytes, at, (part.round() as i32).to_le_bytes());
            }
            put(&mut bytes, ORIGINAL, left.to_le_bytes());
        }
        return Ok(bytes);
    }
    let original = was.as_ref().map_or(left, |was| was.original.max(left));
    let held_interest = i32_in(&bytes, INTEREST).max(0) as u32;
    let interest = match &was {
        Some(was) if was.interest == terms.interest && was.original == original => held_interest,
        _ => monthly(terms.interest, original),
    };
    let back = if same_left && same_end {
        i32_in(&bytes, PAYMENT).max(0) as u32 - held_interest.min(i32_in(&bytes, PAYMENT).max(0) as u32)
    } else {
        // Rounded up, so that the last payment leaves nothing.
        u64::from(left).div_ceil(months_left(today, end) as u64) as u32
    };
    put(&mut bytes, ORIGINAL, original.to_le_bytes());
    put(&mut bytes, PAYMENT, back.saturating_add(interest).to_le_bytes());
    if interest != held_interest {
        put(&mut bytes, INTEREST, interest.to_le_bytes());
    }
    if was.is_none() {
        put(&mut bytes, START, date_bytes(Some(today)));
        bytes[KIND] = terms.kind;
        bytes[HELD] = 1;
    }
    Ok(bytes)
}

impl Session {
    /// What the club owes, in the game's order.
    pub fn club_debts(&self, club: &Target) -> Result<Vec<Debt>, MoveError> {
        let today = self.game_date().ok_or(MoveError::NoDate)?;
        let held = self.held_records(ClubList::Debts, club)?;
        held.iter().map(|held| debt_of(held, today).ok_or(MoveError::NoPeople)).collect()
    }

    /// Has the club's debt `id` be as `terms` say, or gives the club a new one, or with no terms wipes out the debt.
    pub fn set_club_debt(
        &self,
        club: &Target,
        id: Option<u64>,
        terms: Option<&DebtTerms>,
    ) -> Result<ClubRecordSet, MoveError> {
        let today = self.game_date().ok_or(MoveError::NoDate)?;
        // The debts the club has read as such, before anything is added to them.
        self.club_debts(club)?;
        match (id, terms) {
            (Some(id), Some(terms)) => {
                let held = self.held_records(ClubList::Debts, club)?;
                let held = held.iter().find(|held| held.at == id).ok_or(MoveError::GoneRecord)?;
                self.change_record(ClubList::Debts, club, id, &debt_bytes(Some(held), terms, today)?)
            }
            (None, Some(terms)) => self.add_record(ClubList::Debts, &[*club], &debt_bytes(None, terms, today)?),
            (Some(id), None) => self.remove_record(ClubList::Debts, &[*club], id),
            (None, None) => Err(MoveError::SameRecord),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: u16, month: u8, day: u8) -> FmDate {
        FmDate { year, month, day }
    }

    fn held(original: i32, payment: i32, interest: i32, end: FmDate, start: FmDate, kind: u8) -> Held {
        let mut bytes = vec![0; ClubList::Debts.size()];
        for (at, value) in [(ORIGINAL, original), (PAYMENT, payment), (INTEREST, interest)] {
            put(&mut bytes, at, value.to_le_bytes());
        }
        put(&mut bytes, END, date_bytes(Some(end)));
        put(&mut bytes, START, date_bytes(Some(start)));
        bytes[KIND] = kind;
        bytes[HELD] = 1;
        Held { at: 0x1000, bytes }
    }

    /// A bank loan of 60 months, of which 47 of 30 days are left.
    #[test]
    fn what_is_left_is_counted_as_the_game_does() {
        let today = date(2027, 7, 28);
        let loan = held(6_000_000, 113_000, 13_000, date(2031, 6, 30), date(2026, 7, 1), 1);
        let debt = debt_of(&loan, today).expect("a debt");
        assert_eq!((debt.left, debt.payment, debt.interest), (4_700_000, 113_000, 260));
        assert!(debt.monthly);
        // Never more than the whole, and nothing once it is over.
        let short = held(1_000_000, 113_000, 13_000, date(2031, 6, 30), date(2026, 7, 1), 1);
        assert_eq!(debt_of(&short, today).unwrap().left, 1_000_000);
        assert_eq!(debt_of(&loan, date(2031, 6, 30)).unwrap().left, 0);
        assert_eq!(debt_of(&loan, date(2031, 6, 20)).unwrap().left, 100_000);
        // A gift given back when the chairperson leaves is all there, whatever its payments say.
        let gift = held(20_000_000, 0, 0, date(2057, 6, 30), date(2026, 7, 1), 8);
        let debt = debt_of(&gift, today).unwrap();
        assert_eq!((debt.left, debt.payment, debt.monthly), (20_000_000, 0, false));
        // No interest is -1 in the database, and stays so.
        let plain = held(6_000_000, 100_000, -1, date(2031, 6, 30), date(2026, 7, 1), 1);
        let debt = debt_of(&plain, today).unwrap();
        assert_eq!((debt.left, debt.interest), (4_700_000, 0));
        let half = DebtTerms { kind: 1, left: Some(2_350_000), interest: 0, end: 20310630 };
        let bytes = debt_bytes(Some(&plain), &half, today).unwrap();
        assert_eq!([PAYMENT, INTEREST].map(|at| i32_in(&bytes, at)), [50_000, -1]);
        // What does not read as a debt.
        assert_eq!(debt_of(&held(1, 1, 0, date(2026, 1, 1), date(2027, 1, 1), 1), today), None);
        assert_eq!(debt_of(&held(-5, 1, 0, date(2028, 1, 1), date(2027, 1, 1), 1), today), None);
        assert_eq!(debt_of(&held(1, 1, 0, date(2028, 1, 1), date(2027, 1, 1), 17), today), None);
    }

    #[test]
    fn a_debt_is_made_smaller_longer_and_dearer() {
        let today = date(2027, 7, 28);
        let loan = held(6_000_000, 113_000, 13_000, date(2031, 6, 30), date(2026, 7, 1), 1);
        let was = debt_of(&loan, today).unwrap();
        let terms = DebtTerms { kind: 1, left: None, interest: was.interest, end: 20310630 };
        let set = |terms: DebtTerms| {
            let bytes = debt_bytes(Some(&loan), &terms, today)?;
            Ok::<_, MoveError>(debt_of(&Held { at: 0x1000, bytes }, today).expect("a debt"))
        };
        // The same terms change nothing, whether what is left is named or not.
        assert_eq!(debt_bytes(Some(&loan), &terms, today).unwrap(), loan.bytes);
        let named = DebtTerms { left: Some(was.left), ..terms };
        assert_eq!(debt_bytes(Some(&loan), &named, today).unwrap(), loan.bytes);
        let half = set(DebtTerms { left: Some(2_350_000), ..terms }).unwrap();
        assert_eq!((half.original, half.left, half.payment, half.interest), (6_000_000, 2_350_000, 63_000, 260));
        // Twice the time, half the payments; the interest stays.
        let longer = set(DebtTerms { end: 20350512, ..terms }).unwrap();
        assert_eq!((longer.payment, longer.left, longer.end), (63_000, 4_700_000, Some(date(2035, 5, 12))));
        // More than the whole raises that, and with it the interest.
        let more = set(DebtTerms { left: Some(9_400_000), ..terms }).unwrap();
        assert_eq!((more.original, more.left, more.payment), (9_400_000, 9_400_000, 200_000 + 20_367));
        let dearer = set(DebtTerms { interest: 1_000, ..terms }).unwrap();
        assert_eq!((dearer.payment, dearer.interest, dearer.left), (150_000, 1_000, 4_700_000));
        assert!(matches!(set(DebtTerms { end: 20270728, ..terms }), Err(MoveError::BadRecord)));
        assert!(matches!(set(DebtTerms { interest: 5_001, ..terms }), Err(MoveError::BadRecord)));
        let paid = set(DebtTerms { left: Some(0), ..terms }).unwrap();
        assert_eq!((paid.left, paid.payment), (0, 13_000));
        // One that begins in a year does not end before that.
        let agreed = held(6_000_000, 113_000, 13_000, date(2031, 6, 30), date(2028, 7, 1), 1);
        let set = |end| debt_bytes(Some(&agreed), &DebtTerms { end, ..terms }, today);
        assert!(set(20280702).is_ok());
        assert!(matches!(set(20280630), Err(MoveError::BadRecord)));
    }

    #[test]
    fn a_debt_repaid_at_once_stays_one() {
        let today = date(2027, 7, 28);
        let pik = held(10_000_000, 12_000_000, 2_000_000, date(2030, 6, 30), date(2026, 7, 1), 13);
        let terms = DebtTerms { kind: 13, left: Some(5_000_000), interest: 0, end: 20300630 };
        let bytes = debt_bytes(Some(&pik), &terms, today).unwrap();
        assert_eq!([ORIGINAL, PAYMENT, INTEREST].map(|at| i32_in(&bytes, at)), [5_000_000, 6_000_000, 1_000_000]);
        assert_eq!(bytes[KIND], 13);
    }

    #[test]
    fn a_new_loan_starts_today() {
        let today = date(2027, 7, 28);
        let terms = DebtTerms { kind: 1, left: Some(3_600_000), interest: 200, end: 20300712 };
        let bytes = debt_bytes(None, &terms, today).unwrap();
        let debt = debt_of(&Held { at: 1, bytes: bytes.clone() }, today).unwrap();
        assert_eq!((debt.original, debt.left, debt.payment), (3_600_000, 3_600_000, 106_000));
        assert_eq!((debt.interest, debt.start, debt.end), (200, Some(today), Some(date(2030, 7, 12))));
        assert_eq!((bytes[HELD], bytes[INTEREST_ONLY]), (1, 0));
        for bad in [
            DebtTerms { kind: 13, ..terms },
            DebtTerms { left: Some(0), ..terms },
            DebtTerms { left: None, ..terms },
            DebtTerms { left: Some(MOST_OWED + 1), ..terms },
            DebtTerms { end: 20270728, ..terms },
        ] {
            assert!(matches!(debt_bytes(None, &bad, today), Err(MoveError::BadRecord)), "{bad:?}");
        }
    }
}
