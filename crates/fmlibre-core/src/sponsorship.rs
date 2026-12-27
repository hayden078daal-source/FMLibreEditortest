//! A club's sponsorship deals, as its Sponsorship screen lists them (#114).
//!
//! A club points (`[sponsorship] club_list`) at a `(begin, end, capacity)` record whose list holds one pointer per
//! deal, and each pointer leads to an entry of 24 bytes: the start and end dates, the total value and the amount per
//! season in pounds, a percentage the deal changes by on relegation, the club's reputation when it was signed, and the
//! kind. The game pays the season's sponsorship money from these entries (a change of one was paid as written), and
//! its screen lists the deals that have not ended, without the kinds it has no name for.
//!
//! The kinds' names are the ones the game's screen shows, in English, as the reports in #114 matched them by amount and
//! date. Kinds 6 and 17 are in the entries of clubs without being on the screen, and 2 was seen without a name: they
//! are left unnamed rather than guessed.
//!
//! A deal is changed where it is, and one can be added or ended (see `club_records.rs`). The game pays a deal once, at
//! the start of each season, and its screen shows a change from the next day on. Of 15,244 deals of a save 13,227, all
//! of small clubs, keep no amount per season but only the whole; of the rest nearly all have a whole that is as many
//! times the amount as the deal has years, and that is what the editor writes.

use std::fmt;

use fmlibre_mem::is_user_pointer;
use serde::{Deserialize, Serialize};

use crate::club_records::{ClubList, ClubRecordSet, Held, date_bytes, date_in, put};
use crate::clubs::ClubSummary;
use crate::date::FmDate;
use crate::profile::SponsorshipLayout;
use crate::session::Session;
use crate::transfer::MoveError;

/// The most deals a club is taken to hold: a club had up to 14 on the saves seen.
pub(crate) const MOST_DEALS: u64 = 64;

/// The name the game's Sponsorship screen gives a kind, or none where it shows none.
pub fn kind_name(kind: u8) -> Option<&'static str> {
    Some(match kind {
        1 => "Main Kit",
        3 => "Stadium",
        4 => "General",
        5 => "Individual TV Deal",
        7 => "Club Membership",
        8 => "Away Kit",
        9 => "Additional Kit Sponsor",
        11 => "Back of Shirt",
        12 => "Shorts",
        13 => "Training Kit",
        14 => "Youth Team",
        15 => "Training Ground",
        16 => "Continental Competition",
        19 => "Shirt Sleeve",
        22 => "Kit Manufacturer",
        // A second kind the screen labels as the first.
        23 => "Stadium",
        _ => return None,
    })
}

/// The kind of a kit manufacturer's deal, whose percentage the game words as a rise on promotion.
const KIT_MANUFACTURER: u8 = 22;

/// The kinds a new deal can be of, in the order the window offers them: those with a name of their own.
pub const NEW_DEALS: [u8; 15] = [1, 22, 8, 9, 19, 11, 12, 13, 3, 15, 14, 7, 16, 5, 4];

/// The most a deal can pay each season, and in all, in pounds.
pub const MOST_PER_SEASON: u32 = 500_000_000;
const MOST_IN_ALL: u64 = 2_000_000_000;

/// What the entries of most deals hold after their kind, for a club that has none to take it from.
const AFTER_KIND: [u8; 3] = [1, 0, 0];

/// One deal a club holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sponsorship {
    /// Where the game has it, by which it is changed.
    pub id: u64,
    pub kind: u8,
    /// As the game's screen names the kind; none for a kind it has no name for here.
    pub name: Option<&'static str>,
    pub start: Option<FmDate>,
    pub end: Option<FmDate>,
    /// Whole years the deal runs, as the screen counts them: from the start to the day after the end, rounded.
    pub years: Option<u32>,
    /// Pounds, for the whole deal.
    pub total: u32,
    /// Pounds, each season.
    pub per_season: u32,
    /// The percentage the amount changes by: down on relegation, up on a promotion to the top division for a kit
    /// manufacturer (`rises`). Zero for none.
    pub percent: u16,
    pub rises: bool,
    /// The club's reputation when the deal was signed.
    pub reputation: u16,
    /// Whether the deal ended before the game's date, which the game's screen leaves out. None where the date is not
    /// known.
    pub ended: Option<bool>,
}

impl Sponsorship {
    /// Pounds each season: what the deal says, or its share of the whole for one that does not say.
    pub fn season_amount(&self) -> u32 {
        match (self.per_season, self.years) {
            (0, Some(years)) => self.total / years.max(1),
            (amount, _) => amount,
        }
    }
}

/// What a deal is to be. The days are numbers like 20290630.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DealTerms {
    pub kind: u8,
    pub per_season: u32,
    pub start: i64,
    pub end: i64,
}

/// Why the app shows no sponsorship deals on this build of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SponsorshipUnavailable {
    /// Nobody has read the deals on this build and matched them to the game's screen yet.
    Build,
    /// The build was checked, but what the editor found does not read as the game's.
    Unreadable,
}

impl fmt::Display for SponsorshipUnavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SponsorshipUnavailable::Build => "the sponsorship deals have not been checked on this build of the game",
            SponsorshipUnavailable::Unreadable => "the sponsorship deals do not read as the game's on this build",
        })
    }
}

/// Why a club's deals were not read.
#[derive(Debug)]
pub enum SponsorshipReadError {
    Unavailable(SponsorshipUnavailable),
    Memory(fmlibre_mem::Error),
}

/// The whole years a deal runs: the months from its start to the day after its end, rounded to years, and at least one.
fn years_between(start: FmDate, end: FmDate) -> Option<u32> {
    let after = end.plus_days(1);
    let months = (i32::from(after.year) - i32::from(start.year)) * 12 + i32::from(after.month)
        - i32::from(start.month)
        - i32::from(after.day < start.day);
    u32::try_from(months).ok().map(|months| ((months + 6) / 12).max(1))
}

/// Reads one entry's bytes (from its start to [`SponsorshipLayout::end_of_entry`]). None where they do not read as a
/// deal: no kind, or an end before the start.
pub(crate) fn read_entry(bytes: &[u8], s: &SponsorshipLayout, today: Option<FmDate>) -> Option<Sponsorship> {
    let u16_at = |at: u64| u16::from_le_bytes(bytes[at as usize..at as usize + 2].try_into().expect("2 bytes"));
    let u32_at = |at: u64| u32::from_le_bytes(bytes[at as usize..at as usize + 4].try_into().expect("4 bytes"));
    let date = |at: u64| FmDate::from_raw(u16_at(at), u16_at(at + 2));
    let kind = bytes[s.kind as usize];
    let (start, end) = (date(s.start), date(s.end));
    if kind == 0 || start.zip(end).is_some_and(|(start, end)| end < start) {
        return None;
    }
    Some(Sponsorship {
        id: 0,
        kind,
        name: kind_name(kind),
        start,
        end,
        years: start.zip(end).and_then(|(start, end)| years_between(start, end)),
        total: u32_at(s.total),
        per_season: u32_at(s.per_season),
        percent: u16_at(s.percent),
        rises: kind == KIT_MANUFACTURER,
        reputation: u16_at(s.reputation),
        ended: today.zip(end).map(|(today, end)| end < today),
    })
}

/// Whether an entry that does not read as a deal is one the game's database has with its days the wrong way round, over
/// long ago: 82 of the 15,244 of a save, at 57 clubs. The game's screen leaves out what has ended, and so does the app
/// with these.
fn is_long_over(bytes: &[u8], s: &SponsorshipLayout, today: Option<FmDate>) -> bool {
    let date = |at: u64| date_in(bytes, at as usize);
    let days = today.zip(date(s.start)).zip(date(s.end));
    bytes[s.kind as usize] != 0 && days.is_some_and(|((today, start), end)| end < start && end < today)
}

/// The entry `terms` ask for: `held` turned into it, or a new one of a club of `reputation`, made with what `like`, another
/// deal of the club's, holds after its kind.
fn deal_bytes(
    held: Option<&Held>,
    terms: &DealTerms,
    s: &SponsorshipLayout,
    reputation: u16,
    like: Option<&Held>,
) -> Result<Vec<u8>, MoveError> {
    let day = |number: i64| FmDate::from_number(number).ok_or(MoveError::BadRecord);
    let (start, end) = (day(terms.start)?, day(terms.end)?);
    let years = years_between(start, end).filter(|_| start < end).ok_or(MoveError::BadRecord)?;
    let was = match held {
        Some(held) => Some(read_entry(&held.bytes, s, None).ok_or(MoveError::GoneRecord)?),
        None => None,
    };
    let kind_known = was.as_ref().is_some_and(|was| was.kind == terms.kind) || NEW_DEALS.contains(&terms.kind);
    let whole = u64::from(terms.per_season) * u64::from(years);
    if !kind_known || terms.per_season > MOST_PER_SEASON || whole > MOST_IN_ALL {
        return Err(MoveError::BadRecord);
    }
    let after = s.kind as usize + 1;
    let mut bytes = held.map_or_else(
        || {
            let mut new = vec![0; ClubList::Deals.size()];
            put(&mut new, s.reputation as usize, reputation.to_le_bytes());
            put(&mut new, after, like.map_or(AFTER_KIND, |like| like.bytes[after..after + 3].try_into().expect("3")));
            new
        },
        |held| held.bytes.clone(),
    );
    for (at, date, held) in [
        (s.start as usize, start, was.as_ref().and_then(|was| was.start)),
        (s.end as usize, end, was.as_ref().and_then(|was| was.end)),
    ] {
        if held != Some(date) {
            put(&mut bytes, at, date_bytes(Some(date)));
        }
    }
    bytes[s.kind as usize] = terms.kind;
    // A deal that keeps no amount per season goes on without one until its amount is changed.
    let same_amount = was.as_ref().is_some_and(|was| was.season_amount() == terms.per_season);
    if !same_amount {
        put(&mut bytes, s.per_season as usize, terms.per_season.to_le_bytes());
    }
    if !same_amount || was.as_ref().is_none_or(|was| was.years != Some(years)) {
        put(&mut bytes, s.total as usize, (whole as u32).to_le_bytes());
    }
    Ok(bytes)
}

impl Session {
    /// Has the deal `id` of `club` be as `terms` say, or gives the club a new one, or with no terms ends it at once.
    pub fn set_club_deal(
        &self,
        club: &ClubSummary,
        id: Option<u64>,
        terms: Option<&DealTerms>,
    ) -> Result<ClubRecordSet, MoveError> {
        let s = self.layout.sponsorship.as_ref().ok_or(MoveError::NoPeople)?;
        // Only what reads as the game's own deals is written to, and only where the deals were matched to its screen.
        self.checked_sponsorships(club).map_err(|_| MoveError::NoPeople)?;
        let target = club.target();
        let held = self.held_records(ClubList::Deals, &target)?;
        match (id, terms) {
            (Some(id), Some(terms)) => {
                let held = held.iter().find(|held| held.at == id).ok_or(MoveError::GoneRecord)?;
                self.change_record(ClubList::Deals, &target, id, &deal_bytes(Some(held), terms, s, 0, None)?)
            }
            (None, Some(terms)) => {
                let bytes = deal_bytes(None, terms, s, club.reputation.unwrap_or(0), held.last())?;
                self.add_record(ClubList::Deals, &[target], &bytes)
            }
            (Some(id), None) => self.remove_record(ClubList::Deals, &[target], id),
            (None, None) => Err(MoveError::SameRecord),
        }
    }

    /// The sponsorship deals the club holds, as the app shows them: on the builds whose profile says the deals were
    /// checked there, and when what is found reads as the game's. See [`Session::sponsorships`].
    pub fn checked_sponsorships(&self, club: &ClubSummary) -> Result<Vec<Sponsorship>, SponsorshipReadError> {
        if !self.profile.as_ref().is_some_and(|profile| profile.sponsorships) {
            return Err(SponsorshipReadError::Unavailable(SponsorshipUnavailable::Build));
        }
        self.sponsorships(club)
    }

    /// The sponsorship deals the club holds, in the game's order, as read from its memory just now, on any build whose
    /// layout places them: the probe reads them on a build nobody has checked. Only reads. A list that fits its record
    /// and entries that read as deals; a club with no list, or an empty one, holds none.
    pub fn sponsorships(&self, club: &ClubSummary) -> Result<Vec<Sponsorship>, SponsorshipReadError> {
        let unavailable = |reason| Err(SponsorshipReadError::Unavailable(reason));
        let Some(s) = self.layout.sponsorship.as_ref() else {
            return unavailable(SponsorshipUnavailable::Build);
        };
        let process = &self.process;
        let memory = SponsorshipReadError::Memory;
        if process.read_u32(club.address + self.layout.club.uid).map_err(memory)? != club.uid {
            return Ok(Vec::new());
        }
        let record = process.read_u64(club.address + s.club_list).map_err(memory)?;
        if record == 0 {
            return Ok(Vec::new());
        }
        let unreadable = || unavailable(SponsorshipUnavailable::Unreadable);
        if !is_user_pointer(record) {
            return unreadable();
        }
        let words = process.read_bytes(record, 24).map_err(memory)?;
        let word = |at: usize| u64::from_le_bytes(words[at..at + 8].try_into().expect("8 bytes"));
        let (begin, end, capacity) = (word(0), word(8), word(16));
        if begin == end {
            return Ok(Vec::new());
        }
        let size = end.wrapping_sub(begin);
        if end < begin || size % 8 != 0 || size / 8 > MOST_DEALS || capacity < end || !is_user_pointer(begin) {
            return unreadable();
        }
        let pointers = process.read_bytes(begin, size as usize).map_err(memory)?;
        let today = self.game_date();
        let mut deals = Vec::new();
        for pointer in pointers.as_chunks::<8>().0 {
            let entry = u64::from_le_bytes(*pointer);
            if !is_user_pointer(entry) {
                return unreadable();
            }
            let bytes = process.read_bytes(entry, s.end_of_entry() as usize).map_err(memory)?;
            match read_entry(&bytes, s, today) {
                Some(deal) => deals.push(Sponsorship { id: entry, ..deal }),
                None if is_long_over(&bytes, s, today) => {}
                None => return unreadable(),
            }
        }
        Ok(deals)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> SponsorshipLayout {
        SponsorshipLayout {
            club_list: 0x130,
            entry_size: 24,
            start: 0,
            end: 4,
            total: 8,
            per_season: 0xC,
            percent: 0x10,
            reputation: 0x12,
            kind: 0x14,
        }
    }

    /// An entry as the game keeps it: dates as a day of the year and a year.
    fn entry(
        start: FmDate,
        end: FmDate,
        total: u32,
        per_season: u32,
        percent: u16,
        reputation: u16,
        kind: u8,
    ) -> Vec<u8> {
        let mut bytes = vec![0u8; 24];
        bytes[0..2].copy_from_slice(&start.day_of_year().to_le_bytes());
        bytes[2..4].copy_from_slice(&start.year.to_le_bytes());
        bytes[4..6].copy_from_slice(&end.day_of_year().to_le_bytes());
        bytes[6..8].copy_from_slice(&end.year.to_le_bytes());
        bytes[8..12].copy_from_slice(&total.to_le_bytes());
        bytes[12..16].copy_from_slice(&per_season.to_le_bytes());
        bytes[16..18].copy_from_slice(&percent.to_le_bytes());
        bytes[18..20].copy_from_slice(&reputation.to_le_bytes());
        bytes[20] = kind;
        bytes
    }

    fn date(year: u16, month: u8, day: u8) -> FmDate {
        FmDate { year, month, day }
    }

    #[test]
    fn the_layout_ends_with_its_last_field() {
        assert_eq!(layout().end_of_entry(), 24);
    }

    /// A kit manufacturer's deal of a club in the Serie BKT, as the screen showed it (#114): six years, a rise of 15%
    /// on promotion.
    #[test]
    fn reads_a_deal() {
        let bytes = entry(date(2021, 7, 1), date(2027, 6, 30), 859_031, 143_171, 15, 6_000, 22);
        let deal = read_entry(&bytes, &layout(), Some(date(2026, 9, 14))).expect("a deal");
        assert_eq!((deal.kind, deal.name), (22, Some("Kit Manufacturer")));
        assert_eq!((deal.total, deal.per_season, deal.percent, deal.rises), (859_031, 143_171, 15, true));
        assert_eq!((deal.start, deal.end), (Some(date(2021, 7, 1)), Some(date(2027, 6, 30))));
        assert_eq!((deal.years, deal.ended, deal.reputation), (Some(6), Some(false), 6_000));
    }

    #[test]
    fn a_deal_that_ended_is_marked() {
        let bytes = entry(date(2025, 7, 1), date(2026, 6, 30), 73_017, 73_017, 0, 6_000, 12);
        assert_eq!(read_entry(&bytes, &layout(), Some(date(2026, 9, 14))).unwrap().ended, Some(true));
        assert_eq!(read_entry(&bytes, &layout(), Some(date(2026, 6, 30))).unwrap().ended, Some(false));
        assert_eq!(read_entry(&bytes, &layout(), None).unwrap().ended, None);
    }

    /// Durations the game's screen showed: a deal of 1.6.2026 to 30.6.2027 is one year, 6.12.2026 to 5.12.2028 two.
    #[test]
    fn counts_years_as_the_screen_does() {
        assert_eq!(years_between(date(2026, 6, 1), date(2027, 6, 30)), Some(1));
        assert_eq!(years_between(date(2026, 12, 6), date(2028, 12, 5)), Some(2));
        assert_eq!(years_between(date(2025, 7, 1), date(2035, 6, 1)), Some(10));
        assert_eq!(years_between(date(2026, 7, 1), date(2026, 7, 31)), Some(1));
    }

    #[test]
    fn leaves_a_kind_without_a_name_unnamed() {
        for kind in [2, 6, 17, 200] {
            let bytes = entry(date(2025, 7, 1), date(2028, 6, 30), 15_462_574, 0, 0, 0, kind);
            assert_eq!(read_entry(&bytes, &layout(), None).unwrap().name, None, "{kind}");
        }
        assert_eq!([1, 23, 22].map(kind_name), [Some("Main Kit"), Some("Stadium"), Some("Kit Manufacturer")]);
    }

    #[test]
    fn a_deal_is_changed_as_the_game_keeps_it() {
        let s = layout();
        let entry = entry(date(2026, 7, 1), date(2029, 6, 30), 24_000_000, 8_000_000, 25, 6_800, 1);
        let held = Held { at: 0x1000, bytes: entry };
        let terms = DealTerms { kind: 1, per_season: 8_000_000, start: 20260701, end: 20290630 };
        assert_eq!(deal_bytes(Some(&held), &terms, &s, 0, None).unwrap(), held.bytes);
        let set = |terms: DealTerms| {
            let bytes = deal_bytes(Some(&held), &terms, &s, 0, None)?;
            Ok::<_, MoveError>(read_entry(&bytes, &s, None).expect("a deal"))
        };
        let dearer = set(DealTerms { per_season: 10_000_000, ..terms }).unwrap();
        assert_eq!(
            (dearer.per_season, dearer.total, dearer.percent, dearer.reputation),
            (10_000_000, 30_000_000, 25, 6_800)
        );
        let longer = set(DealTerms { end: 20310630, ..terms }).unwrap();
        assert_eq!((longer.per_season, longer.total, longer.years), (8_000_000, 40_000_000, Some(5)));
        for bad in [
            DealTerms { end: 20260701, ..terms },
            DealTerms { end: 20290631, ..terms },
            DealTerms { kind: 6, ..terms },
            DealTerms { per_season: 500_000_001, ..terms },
            DealTerms { per_season: 400_000_000, end: 20350630, ..terms },
        ] {
            assert!(matches!(set(bad), Err(MoveError::BadRecord)), "{bad:?}");
        }
    }

    /// Small clubs' deals keep their whole alone: it grows with the years, and the amount stays unsaid until it is set.
    #[test]
    fn a_deal_without_an_amount_per_season_keeps_to_its_whole() {
        let s = layout();
        let held = Held { at: 1, bytes: entry(date(2026, 7, 1), date(2028, 6, 30), 90_000, 0, 0, 3_000, 4) };
        let terms = DealTerms { kind: 4, per_season: 45_000, start: 20260701, end: 20300630 };
        let longer = read_entry(&deal_bytes(Some(&held), &terms, &s, 0, None).unwrap(), &s, None).unwrap();
        assert_eq!((longer.per_season, longer.total, longer.season_amount()), (0, 180_000, 45_000));
        let set = DealTerms { per_season: 60_000, end: 20280630, ..terms };
        let set = read_entry(&deal_bytes(Some(&held), &set, &s, 0, None).unwrap(), &s, None).unwrap();
        assert_eq!((set.per_season, set.total), (60_000, 120_000));
    }

    #[test]
    fn a_new_deal_is_made_after_the_club_s_others() {
        let s = layout();
        let mut like = entry(date(2026, 7, 1), date(2029, 6, 30), 1, 1, 0, 1, 1);
        like[21..].copy_from_slice(&[1, 0, 1]);
        let terms = DealTerms { kind: 19, per_season: 5_000_000, start: 20270728, end: 20300630 };
        let bytes = deal_bytes(None, &terms, &s, 7_100, Some(&Held { at: 1, bytes: like })).unwrap();
        let deal = read_entry(&bytes, &s, None).unwrap();
        assert_eq!((deal.kind, deal.total, deal.reputation, deal.percent), (19, 15_000_000, 7_100, 0));
        assert_eq!(bytes[21..], [1, 0, 1]);
        assert_eq!(deal_bytes(None, &terms, &s, 0, None).unwrap()[21..], AFTER_KIND);
    }

    #[test]
    fn rejects_what_is_not_a_deal() {
        let none = entry(date(2025, 7, 1), date(2028, 6, 30), 1, 1, 0, 0, 0);
        assert_eq!(read_entry(&none, &layout(), None), None);
        let backwards = entry(date(2028, 6, 30), date(2025, 7, 1), 1, 1, 0, 0, 1);
        assert_eq!(read_entry(&backwards, &layout(), None), None);
        // One like that is only left out once it is over; before, or without a kind, the list is not the game's.
        let over = |bytes: &[u8], today| is_long_over(bytes, &layout(), today);
        assert!(over(&backwards, Some(date(2027, 7, 1))) && !over(&backwards, Some(date(2025, 6, 1))));
        assert!(!over(&backwards, None) && !over(&none, Some(date(2030, 7, 1))));
    }
}
