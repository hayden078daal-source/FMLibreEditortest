//! The transfer windows a nation's clubs trade in (#313): the days each opens and closes on, and other days for them.
//!
//! The rules a nation's competitions are played under (see `rules.rs`) point at its windows, each with the days it opens
//! and closes on this season and in the seasons to come. The game keeps no state "open": it works out from those days
//! whether a club is in a window each time it asks, so a day changed there opens a window, or closes it, at once.
//!
//! The windows are made when a save is loaded, from the records of the nation's rules, which the save keeps: this
//! season's days from the record its rule files make together, those of the later seasons from the file itself. A change
//! writes the days in both places, and so lasts. A window may take its days from the dates of a competition instead (England's
//! summer window opens with the Premier League's), or open on a weekday near its day: a change takes that out, by
//! giving the entry that says so a key the game does not know (docs/recon/fm27-transfer-windows.md).

use fmlibre_mem::is_user_pointer;
use serde::Serialize;

use crate::date::FmDate;
use crate::profile::{RulesLayout, WindowsLayout};
use crate::records::{Records, Traits, key};
use crate::rules::{CompetitionRules, RuleError, SeasonTurn};
use crate::session::Session;
use crate::transfer::{Patch, Patches};

/// The most windows a nation is taken to have: Austria has 15.
const MOST_WINDOWS: u64 = 256;

/// The days a window holds, and which of them are what: this season's first and last day, and the first and the last
/// days of the seasons to come.
const DAYS: usize = 8;
const FIRST: usize = 0;
const LAST: usize = 3;
const LATER_FIRST: [usize; 3] = [1, 2, 7];
const LATER_LAST: [usize; 3] = [4, 5, 6];

/// The game's numbers for a window for transfers, and for one in which clubs may only take players without a club.
const TRANSFERS: u8 = 1;
const FREE_AGENTS: u8 = 9;

/// What a window the game made itself has for its place in the nation's list: one for a Club World Cup.
const NO_NUMBER: u8 = 255;

/// The first and the last year of a window that is good for every year.
const ANY_YEAR: u16 = 1900;

/// The year the records give a season's first year as; its second is the one after it.
const FIRST_YEAR: i32 = 2000;

// The keys of a window's record.
const WINDOWS: u32 = key(b"trwi");
const KIND: u32 = key(b"wnty");
const HIGHEST: u32 = key(b"hidl");
const LOWEST: u32 = key(b"lwdl");
const FIRST_DAY: u32 = key(b"stdt");
const LAST_DAY: u32 = key(b"endt");
const DAY: u32 = key(b"dyom");
const MONTH: u32 = key(b"mont");
const YEAR: u32 = key(b"year");

/// The keys of the entries that make the game take a day from elsewhere, each with the one a change gives it, which the
/// game does not know: a weekday, and the date of a competition for the first and for the last day.
const WEEKDAY: [&[u8; 4]; 2] = [b"dyow", b"dyox"];
const FIRST_FROM: [&[u8; 4]; 2] = [b"sdfd", b"sdfx"];
const LAST_FROM: [&[u8; 4]; 2] = [b"edfd", b"edfx"];

/// What clubs may do in a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowKind {
    /// Buy, sell and loan players.
    Transfers,
    /// Take players without a club.
    FreeAgents,
}

/// A transfer window of a competition's nation, as it is played this season.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferWindow {
    /// Its place in the nation's list of windows as played.
    pub index: usize,
    pub kind: WindowKind,
    /// The highest and the lowest level of the divisions it is for, 0 for the top one; none for any.
    pub highest_level: Option<u8>,
    pub lowest_level: Option<u8>,
    /// Its days this season; none where the game counts them another way.
    pub opens: Option<FmDate>,
    pub closes: Option<FmDate>,
    /// Its days in the season after this one.
    pub next_opens: Option<FmDate>,
    pub next_closes: Option<FmDate>,
    /// Whether it is open today.
    pub open: bool,
    /// Whether the nation's rules hold its days where a change of them has to be written: a window the game made itself
    /// is left alone, and so is one whose days they count.
    pub changeable: bool,
    /// The year this season began in.
    #[serde(skip)]
    season: u16,
    /// The last day of the season, by the day the nation's seasons turn on; none where that is not known.
    #[serde(skip)]
    season_ends: Option<FmDate>,
    /// Where it is, and what it held.
    #[serde(skip)]
    at: u64,
    #[serde(skip)]
    held: Vec<u8>,
    /// Its record in the one the files of the nation's rules make together, and in each of the files.
    #[serde(skip)]
    together: Option<u64>,
    #[serde(skip)]
    files: Vec<u64>,
}

/// Other days for a window, worked out from the game as it is now or written.
#[derive(Debug, Clone)]
pub struct WindowChange {
    /// The competition whose nation's window it is, by UID.
    pub competition: u32,
    pub kind: WindowKind,
    pub opens: FmDate,
    pub closes: FmDate,
    /// The days it had this season.
    pub opened: Option<FmDate>,
    pub closed: Option<FmDate>,
    /// Whether the seasons to come have the days too.
    pub later: bool,
    patches: Vec<Patch>,
}

/// One of a window's days: a day of the year, or so many days counted from the start of the season's year.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Day {
    count: u16,
    day: u8,
    month: u8,
    /// 0 for the season's first year, 1 for its second, -1 for the one before (Chile's open in December for the year to
    /// come).
    year: i8,
}

impl Day {
    fn read(layout: &WindowsLayout, bytes: &[u8]) -> Self {
        let at = |offset: u64| bytes[offset as usize];
        Day {
            count: u16::from_le_bytes([at(layout.day_count_from), at(layout.day_count_from + 1)]),
            day: at(layout.day_of_month),
            month: at(layout.day_month),
            year: at(layout.day_year) as i8,
        }
    }

    /// The bytes it takes, over what is there.
    fn write(self, layout: &WindowsLayout, bytes: &mut [u8]) {
        let count = layout.day_count_from as usize;
        bytes[count..count + 2].copy_from_slice(&self.count.to_le_bytes());
        bytes[layout.day_of_month as usize] = self.day;
        bytes[layout.day_month as usize] = self.month;
        bytes[layout.day_year as usize] = self.year as u8;
    }

    /// The date it is in the season that began in `season`.
    fn in_season(self, season: u16) -> Option<FmDate> {
        if self.day == 0 {
            // Counted from 1 January, the first day.
            let january = FmDate::from_number(i64::from(season) * 10_000 + 101)?;
            return (self.count > 0).then(|| january.plus_days(i64::from(self.count) - 1));
        }
        let year = i64::from(season) + i64::from(self.year);
        FmDate::from_number(year * 10_000 + i64::from(self.month) * 100 + i64::from(self.day))
    }

    /// The day `date` is for a season that began in `season`; none for a date in neither of its two years nor in the
    /// one before.
    fn of(date: FmDate, season: u16) -> Option<Self> {
        let year =
            i8::try_from(i32::from(date.year) - i32::from(season)).ok().filter(|year| (-1..=1).contains(year))?;
        Some(Day { count: 0, day: date.day, month: date.month, year })
    }
}

impl TransferWindow {
    /// The days a window may be given: from the first of the year this season began in to the last day of the season, and
    /// as far beyond them as its own days are. The next season has the same days a year later: one after this season's
    /// end would come a year late from then on.
    pub fn bounds(&self) -> (FmDate, FmDate) {
        let first = FmDate { year: self.season, month: 1, day: 1 };
        let last = self.season_ends.unwrap_or(FmDate { year: self.season + 1, month: 12, day: 31 });
        (self.opens.map_or(first, |opens| first.min(opens)), self.closes.map_or(last, |closes| last.max(closes)))
    }
}

/// The last day of the season that is on `today` in a nation whose seasons turn on `turn`.
fn season_end(turn: SeasonTurn, today: FmDate) -> Option<FmDate> {
    let turns =
        |year: u16| FmDate::from_number(i64::from(year) * 10_000 + i64::from(turn.month) * 100 + i64::from(turn.day));
    let next = turns(today.year).filter(|&turns| today < turns).or_else(|| turns(today.year + 1))?;
    Some(next.plus_days(-1))
}

impl Session {
    /// Whether the editor can give transfer windows other days: the squad rules were checked on this build of the game,
    /// and its layout places the windows.
    pub fn changes_windows(&self) -> bool {
        self.squad_rules_checked() && self.layout.windows.is_some()
    }

    /// The windows the clubs of the division `rules` are those of trade in this season, in the game's order; empty for
    /// a competition that is no division of a nation's, and where the layout does not place them.
    pub fn transfer_windows(&self, rules: &CompetitionRules) -> Vec<TransferWindow> {
        let (Some(layout), Some(windows)) = (self.layout.rules.as_ref(), self.layout.windows.as_ref()) else {
            return Vec::new();
        };
        let Some(level) = rules.level.and_then(|level| i8::try_from(level).ok()) else {
            return Vec::new();
        };
        let mut found = self.nation_windows(layout, windows, rules).unwrap_or_default();
        found.retain(|(window, competition)| {
            window.highest_level.is_none_or(|highest| level >= highest as i8)
                && window.lowest_level.is_none_or(|lowest| level <= lowest as i8)
                && competition.is_none_or(|uid| uid == rules.competition.uid)
        });
        found.into_iter().map(|(window, _)| window).collect()
    }

    /// The windows of the nation of `rules` for transfers and for players without a club that are good this season,
    /// each with the one competition it is for, if it is for one alone.
    fn nation_windows(
        &self,
        layout: &RulesLayout,
        windows: &WindowsLayout,
        rules: &CompetitionRules,
    ) -> Option<Vec<(TransferWindow, Option<u32>)>> {
        let pointer = |at: u64| self.process.read_u64(at).ok().filter(|&pointer| is_user_pointer(pointer));
        let nation = pointer(rules.places().group + layout.group_nation_rules)?;
        let held_by = pointer(nation + windows.nation_windows)?;
        let season = u16::from_le_bytes(self.process.read_bytes(held_by + windows.season, 2).ok()?.try_into().ok()?);
        let records = Records::of_game(&self.process, &self.plugin);
        let of = |record: u64| records.list(record, WINDOWS).map(|list| records.records_of(&list));
        let together = rules.container().and_then(|container| of(container + layout.container_rules));
        let files = rules.container().and_then(|container| records.elements(container + layout.container_files));
        let files: Vec<Vec<u64>> =
            files.map(|files| records.records_of(&files).into_iter().filter_map(of).collect()).unwrap_or_default();
        let today = self.game_date();
        let season_ends = rules.season_turn.zip(today).and_then(|(turn, today)| season_end(turn, today));
        let mut found = Vec::new();
        for (index, at) in self.pointers_at(held_by + windows.list, MOST_WINDOWS)?.into_iter().enumerate() {
            let Some(held) =
                is_user_pointer(at).then(|| self.process.read_bytes(at, windows.size as usize).ok()).flatten()
            else {
                continue;
            };
            let byte = |offset: u64| held[offset as usize];
            let kind = match byte(windows.kind) {
                TRANSFERS => WindowKind::Transfers,
                FREE_AGENTS => WindowKind::FreeAgents,
                _ => continue,
            };
            let year = |offset: u64| u16::from_le_bytes([byte(offset), byte(offset + 1)]);
            let good =
                |first: u16, last: u16| (first <= ANY_YEAR || first <= season) && (last <= ANY_YEAR || season <= last);
            if !good(year(windows.first_year), year(windows.last_year)) {
                continue;
            }
            let days: Vec<Day> = held[windows.days as usize..]
                .chunks(windows.day_size as usize)
                .take(DAYS)
                .map(|bytes| Day::read(windows, bytes))
                .collect();
            let (opens, closes) = (days[FIRST].in_season(season), days[LAST].in_season(season));
            let level = |offset: u64| u8::try_from(byte(offset) as i8).ok();
            let (highest_level, lowest_level) = (level(windows.highest_level), level(windows.lowest_level));
            // Its record is the one at its place, as long as that says it is for the same.
            let number = byte(windows.number);
            let record = |list: &Vec<u64>| {
                let record = *list.get(usize::from(number)).filter(|_| number != NO_NUMBER)?;
                let says = |key: u32, none: i64| records.number(record, key).unwrap_or(none);
                let level = |level: Option<u8>| level.map_or(-1, i64::from);
                let same = says(KIND, i64::from(TRANSFERS)) == i64::from(byte(windows.kind))
                    && says(HIGHEST, -1) == level(highest_level)
                    && says(LOWEST, -1) == level(lowest_level);
                same.then_some(record)
            };
            let together = together.as_ref().and_then(record);
            let files: Vec<u64> = files.iter().filter_map(record).collect();
            // Tried with a day like any other: nothing is written.
            let any = Day { count: 0, day: 1, month: 1, year: 0 };
            let takes_days = |&record: &u64| {
                let mut tried = Patches::default();
                [(FIRST_DAY, FIRST_FROM), (LAST_DAY, LAST_FROM)]
                    .into_iter()
                    .all(|(key, from)| recorded_day(&records, record, key, from, any, &mut tried).is_some())
            };
            let changeable = together.is_some() && !files.is_empty() && together.iter().chain(&files).all(takes_days);
            let uid = i32::from_le_bytes(held[windows.competition as usize..][..4].try_into().expect("4 bytes"));
            let window = TransferWindow {
                index,
                kind,
                highest_level,
                lowest_level,
                opens,
                closes,
                next_opens: days[LATER_FIRST[0]].in_season(season + 1),
                next_closes: days[LATER_LAST[0]].in_season(season + 1),
                open: today.is_some_and(|today| {
                    opens.is_some_and(|opens| opens <= today) && closes.is_some_and(|closes| today <= closes)
                }),
                changeable,
                season,
                season_ends,
                at,
                held,
                together,
                files,
            };
            found.push((window, u32::try_from(uid).ok()));
        }
        Some(found)
    }

    /// Works out giving the window `window` of the nation of `rules`, as [`Session::transfer_windows`] read it just
    /// now, the days `opens` and `closes` this season, and with `later` in every season after it. Nothing is written.
    pub fn plan_window_change(
        &self,
        rules: &CompetitionRules,
        window: &TransferWindow,
        opens: FmDate,
        closes: FmDate,
        later: bool,
    ) -> Result<WindowChange, RuleError> {
        let layout = self.layout.windows.as_ref().ok_or(RuleError::NotInLayout)?;
        let (first, last) = window.bounds();
        let days = (Day::of(opens, window.season), Day::of(closes, window.season));
        let (true, (Some(first_day), Some(last_day))) = (first <= opens && opens <= closes && closes <= last, days)
        else {
            return Err(RuleError::WindowDays { first, last });
        };
        let (Some(together), false) = (window.together, window.files.is_empty()) else {
            return Err(RuleError::WindowFixed);
        };
        let mut patches = Patches::default();
        // As it is played: the days in one write, over the ones it was read with.
        let from = layout.days as usize;
        let size = layout.day_size as usize;
        let before = window.held[from..from + DAYS * size].to_vec();
        let mut after = before.clone();
        let mut give = |days: &[usize], day: Day| {
            for &at in days {
                day.write(layout, &mut after[at * size..(at + 1) * size]);
            }
        };
        give(&[FIRST], first_day);
        give(&[LAST], last_day);
        if later {
            give(&LATER_FIRST, first_day);
            give(&LATER_LAST, last_day);
        }
        patches.push(window.at + layout.days, before, after);
        // In the records: this season's in the one made of the files, the later seasons' in the files.
        let records = Records::of_game(&self.process, &self.plugin);
        for &record in [together].iter().chain(window.files.iter().filter(|_| later)) {
            for (key, from, day) in [(FIRST_DAY, FIRST_FROM, first_day), (LAST_DAY, LAST_FROM, last_day)] {
                recorded_day(&records, record, key, from, day, &mut patches).ok_or(RuleError::WindowFixed)?;
            }
        }
        Ok(WindowChange {
            competition: rules.competition.uid,
            kind: window.kind,
            opens,
            closes,
            opened: window.opens,
            closed: window.closes,
            later,
            patches: patches.0,
        })
    }

    /// Writes a planned change of a window's days, each write over the bytes it expects.
    pub fn apply_window_change(&self, plan: &WindowChange) -> Result<(), RuleError> {
        Ok(self.apply_patches(&plan.patches)?)
    }

    /// Gives a window back the days it had, provided the game still holds what the change wrote.
    pub fn undo_window_change(&self, done: &WindowChange) -> Result<(), RuleError> {
        Ok(self.undo_patches(&done.patches)?)
    }
}

/// Writes `day` as the first or the last day (`key`) of the window's record at `record`: its day, month and year; the
/// weekday it is moved to, and the date of a competition the window takes it from instead (`from`), are taken out. None
/// where the record does not read as expected.
fn recorded_day(
    records: &Records,
    record: u64,
    key: u32,
    from: [&[u8; 4]; 2],
    day: Day,
    patches: &mut Patches,
) -> Option<()> {
    let date = records.record(record, key)?;
    let year = FIRST_YEAR + i32::from(day.year);
    for (key, value) in [(DAY, i32::from(day.day)), (MONTH, i32::from(day.month)), (YEAR, year)] {
        let held = records.get(date, key).filter(|held| matches!(held.kind, Traits::Int | Traits::Unsigned))?;
        if held.number()? != i64::from(value) {
            patches.push(held.at, held.bytes(), held.bytes_with(value));
        }
    }
    if records.number(date, crate::records::key(WEEKDAY[0])).is_some() {
        rename(records, date, WEEKDAY, patches)?;
    }
    if records.get(record, crate::records::key(from[0])).is_some() {
        rename(records, record, from, patches)?;
    }
    Some(())
}

/// Gives the entry of the record at `record` that has the first of `keys` the second.
fn rename(records: &Records, record: u64, keys: [&[u8; 4]; 2], patches: &mut Patches) -> Option<()> {
    let [from, to] = keys.map(crate::records::key);
    let at = records.entry_at(record, from)?;
    patches.push(at, from.to_le_bytes(), to.to_le_bytes());
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As on Windows.
    fn layout() -> WindowsLayout {
        WindowsLayout {
            nation_windows: 0x78,
            list: 0x90,
            season: 0x1C8,
            days: 0x20,
            day_size: 6,
            day_count_from: 0,
            day_of_month: 2,
            day_month: 4,
            day_year: 5,
            competition: 0x70,
            first_year: 0x7A,
            last_year: 0x7C,
            number: 0x80,
            kind: 0x82,
            highest_level: 0x83,
            lowest_level: 0x84,
            size: 0x86,
        }
    }

    fn date(number: i64) -> FmDate {
        FmDate::from_number(number).expect("a date")
    }

    #[test]
    fn a_day_reads_as_a_date_of_its_season() {
        let layout = layout();
        // Italy's: 29 June to 1 September, and 28 December to 1 February of the season's second year.
        let read = |bytes: [u8; 6]| Day::read(&layout, &bytes);
        assert_eq!(read([0, 0, 0x1d, 0, 6, 0]).in_season(2033), Some(date(20330629)));
        assert_eq!(read([0, 0, 1, 0, 2, 1]).in_season(2033), Some(date(20340201)));
        // Counted from 1 January: Finland's 6 September, and a 29 January of the year after.
        assert_eq!(read([0xf9, 0, 0, 0, 0, 0]).in_season(2033), Some(date(20330906)));
        assert_eq!(read([0x8a, 1, 0, 0, 0, 0]).in_season(2033), Some(date(20340129)));
        // Chile's summer: from 5 December of the year before.
        assert_eq!(read([0, 0, 5, 0, 12, 0xff]).in_season(2027), Some(date(20261205)));
        // Neither: no day.
        assert_eq!(read([0; 6]).in_season(2033), None);
    }

    #[test]
    fn a_date_is_a_day_of_the_season_s_two_years() {
        let layout = layout();
        let mut bytes = [0xf9, 0, 0, 0, 0, 0];
        Day::of(date(20331101), 2033).expect("in the season").write(&layout, &mut bytes);
        assert_eq!(bytes, [0, 0, 1, 0, 11, 0]);
        Day::of(date(20340630), 2033).expect("in the season").write(&layout, &mut bytes);
        assert_eq!(bytes, [0, 0, 30, 0, 6, 1]);
        Day::of(date(20321205), 2033).expect("in the year before").write(&layout, &mut bytes);
        assert_eq!(bytes, [0, 0, 5, 0, 12, 0xff]);
        assert_eq!(Day::of(date(20311231), 2033), None);
        assert_eq!(Day::of(date(20350101), 2033), None);
    }

    #[test]
    fn a_window_s_days_lie_in_its_season() {
        let turn = |month, day| SeasonTurn { month, day };
        let ends = |turn, today| season_end(turn, date(today)).map(FmDate::to_number);
        // England's seasons turn on 25 June, Norway's on 13 January, Finland's on 25 December.
        assert_eq!(ends(turn(6, 25), 20270813), Some(20280624));
        assert_eq!(ends(turn(6, 25), 20280610), Some(20280624));
        assert_eq!(ends(turn(6, 25), 20280625), Some(20290624));
        assert_eq!(ends(turn(1, 13), 20270813), Some(20280112));
        assert_eq!(ends(turn(12, 25), 20270813), Some(20271224));

        let bounds = |season_ends, opens, closes| {
            let window = TransferWindow {
                index: 0,
                kind: WindowKind::Transfers,
                highest_level: None,
                lowest_level: None,
                opens: Some(date(opens)),
                closes: Some(date(closes)),
                next_opens: None,
                next_closes: None,
                open: false,
                changeable: true,
                season: 2027,
                season_ends: Some(date(season_ends)),
                at: 0,
                held: Vec::new(),
                together: None,
                files: Vec::new(),
            };
            let (first, last) = window.bounds();
            (first.to_number(), last.to_number())
        };
        assert_eq!(bounds(20280624, 20270615, 20270901), (20270101, 20280624));
        // The Republic of Ireland's winter window goes on past the turn, and Chile's summer one opens before its year.
        assert_eq!(bounds(20280101, 20271201, 20280222), (20270101, 20280222));
        assert_eq!(bounds(20271231, 20261205, 20270218), (20261205, 20271231));
    }
}
