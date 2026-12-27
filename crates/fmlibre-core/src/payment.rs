//! What a transfer agreed for a later day pays besides its fee.
//!
//! The fee an offer holds is paid as the player moves. Whatever else the clubs agreed sits in a record of its own the
//! offer points at (`offer_payment` of [`TransfersLayout`]; null where there is nothing else): lists, each (begin, end,
//! capacity) of entries of its own kind, and a few amounts ([`PaymentLayout`]). Read on Steam 27314995 from the 1,333
//! records of the game's own offers:
//! - instalments: an amount paid in equal parts over the months after the move, on top of the fee (888 offers, one plan
//!   each: 36 months yearly, 24 yearly, 12 every half year, 24 every half year);
//! - bonuses for what the player does: after a number of league appearances, of caps or of league goals, or for each
//!   league appearance up to a number of them. A list may hold several (£400,000 after 10, 20, 30, 40 and 50 goals);
//! - bonuses for what the club he joins does in a competition: winning it, going up from it, or staying up in it;
//! - a buy-back price, for which the selling club may sign him again between two days, or on any day where they are
//!   unset;
//! - the pounds a week of his wage the selling club goes on paying;
//! - a share of the next sale, or of the profit on it.
//!
//! As the game makes the move it takes each into records of its own (`db::APPEARANCE_MONEY_INFO`,
//! `db::COMPETITION_BONUS_INFO`, `db::PLAYER_BUY_BACK_INFO`, its lists of what clubs owe each other), and pays them as
//! it pays its own. The record and its lists are blocks of the game's heap (see `heap.rs`).

use fmlibre_mem::is_user_pointer;

use crate::competitions::CompetitionRows;
use crate::date::FmDate;
use crate::edit::Kind;
use crate::profile::{PaymentLayout, TransfersLayout};
use crate::session::Session;
use crate::transfer::{MAX_FEE, MoveError};

/// A date the game has not set: day 1 of 1900.
const UNSET_DATE: [u8; 4] = [0x01, 0x00, 0x6C, 0x07];

/// Bytes per entry of each list but the instalments', which the layout gives.
const BONUS: usize = 8;
const BUY_BACK: usize = 16;
const COMPETITION_BONUS: usize = 32;

/// In an entry of the instalments: the months they run, after the pounds.
const INSTALMENT_MONTHS_AT: usize = 4;

/// In a competition's bonus: what it is paid for, the competition's place (see `competitions.rs`), and the pounds.
const BONUS_FEAT: usize = 0x10;
const BONUS_COMPETITION: usize = 0x14;
const BONUS_AMOUNT: usize = 0x18;

/// The most entries of one list the editor reads.
const MOST_ENTRIES: usize = 64;

/// How many months instalments run, as the game's own do.
pub const INSTALMENT_MONTHS: [u8; 3] = [12, 24, 36];

/// The most matches, caps or goals a bonus may wait for: a byte holds it, whose last value may be a mark.
pub const MOST_COUNT: i64 = 250;

/// The most bonuses the editor agrees in one transfer.
pub const MOST_BONUSES: usize = 20;

/// The most either share of the next sale may be, in percent.
pub const MOST_SHARE: u8 = 50;

/// An amount paid in equal parts over the months after the move, on top of the fee.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instalments {
    /// Pounds in all.
    pub amount: i64,
    pub months: u8,
}

impl Instalments {
    /// The months between two parts: a plan of a year is paid every half year, a longer one yearly.
    fn every(self) -> u8 {
        if self.months <= 12 { 6 } else { 12 }
    }
}

/// What a competition's bonus is paid for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feat {
    /// The club wins the competition.
    Winning,
    /// The club goes up from it.
    Promotion,
    /// The club stays up in it.
    Survival,
}

impl Feat {
    const ALL: [Feat; 3] = [Feat::Winning, Feat::Promotion, Feat::Survival];

    fn code(self) -> u8 {
        match self {
            Feat::Winning => 0,
            Feat::Promotion => 3,
            Feat::Survival => 6,
        }
    }

    fn from_code(code: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|feat| feat.code() == code)
    }
}

/// What a bonus waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BonusFor {
    /// So many league appearances for the club he joins.
    LeagueAppearances(u8),
    /// So many caps.
    Caps(u8),
    /// Each league appearance, up to so many.
    EachAppearance(u8),
    /// So many league goals.
    LeagueGoals(u8),
    /// What the club he joins does in the competition with this UID.
    Competition { competition: u32, feat: Feat },
}

/// An amount the club he joins pays once what it waits for has come, in pounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bonus {
    pub amount: i64,
    pub paid_for: BonusFor,
}

/// A price for which the selling club may sign the player again, between two days (numbers like 20341015); on any day
/// where they are not set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuyBack {
    pub fee: i64,
    pub between: Option<(i64, i64)>,
}

/// What the clubs agreed besides the fee.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TransferClauses {
    /// The selling club's share of the next sale, in percent, or of the profit on it: the game pays one of the two.
    pub sell_on: Option<u8>,
    pub profit_share: Option<u8>,
    pub instalments: Option<Instalments>,
    pub bonuses: Vec<Bonus>,
    pub buy_back: Option<BuyBack>,
    /// Pounds a week of his wage the selling club goes on paying.
    pub wage_contribution: Option<i64>,
}

impl TransferClauses {
    /// Whether the clubs agreed nothing but the fee.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether `other` agrees the same, in whatever order its bonuses come.
    pub(crate) fn same_as(&self, other: &Self) -> bool {
        let rest = |clauses: &Self| Self { bonuses: Vec::new(), ..clauses.clone() };
        let mut left = other.bonuses.clone();
        let mut taken = |bonus: &Bonus| left.iter().position(|b| b == bonus).map(|at| left.swap_remove(at));
        rest(self) == rest(other)
            && self.bonuses.len() == other.bonuses.len()
            && self.bonuses.iter().all(|bonus| taken(bonus).is_some())
    }

    /// Whether they agreed something a layout without [`PaymentLayout`] has no place for.
    fn needs_places(&self) -> bool {
        let shares = Self { sell_on: self.sell_on, profit_share: self.profit_share, ..Self::default() };
        *self != shares
    }
}

/// The size of a payment record and the place of a share in it, where the layout has both.
pub(crate) fn share_place(t: &TransfersLayout, offset: Option<u64>) -> Option<(usize, u64)> {
    let (size, offset) = (t.payment_size?, offset?);
    (size >= 2 && offset < size).then_some((usize::try_from(size).ok()?, offset))
}

/// The place of the share of the profit, where it has one of its own.
pub(crate) fn profit_place(t: &TransfersLayout) -> Option<(usize, u64)> {
    if t.payment_profit == t.payment_next_sale {
        return None;
    }
    share_place(t, t.payment_profit)
}

/// Checks `clauses` for a move on `move_day` to a contract that pays `wage` pounds a week.
pub(crate) fn check_clauses(
    t: &TransfersLayout,
    clauses: &TransferClauses,
    move_day: FmDate,
    wage: i64,
) -> Result<(), MoveError> {
    // An offer with both makes the game keep, and pay, the share of the profit alone: on Game Pass 0.9.2667.0 a move
    // with 20% of the next sale and 30% of the profit left one obligation, of the profit, and the onward sale paid
    // nothing of the 20% (docs/recon/fm27-transfers.md).
    if clauses.sell_on.is_some() && clauses.profit_share.is_some() {
        return Err(MoveError::BothShares);
    }
    if let Some(percent) = clauses.sell_on {
        if !(1..=MOST_SHARE).contains(&percent) {
            return Err(MoveError::SellOn { percent });
        }
        share_place(t, t.payment_next_sale).ok_or(MoveError::SellOnLayout)?;
    }
    if let Some(percent) = clauses.profit_share {
        if !(1..=MOST_SHARE).contains(&percent) {
            return Err(MoveError::ProfitShare { percent });
        }
        profit_place(t).ok_or(MoveError::ProfitShareLayout)?;
    }
    if !clauses.needs_places() {
        return Ok(());
    }
    if t.payment.is_none() || t.payment_size.is_none() {
        return Err(MoveError::ClauseLayout);
    }
    let within = |field: &'static str, value: i64, min: i64, max: i64| {
        if (min..=max).contains(&value) { Ok(()) } else { Err(MoveError::OutOfRange { field, value, min, max }) }
    };
    if let Some(plan) = clauses.instalments {
        within("instalments", plan.amount, 1, MAX_FEE)?;
        if !INSTALMENT_MONTHS.contains(&plan.months) {
            let [min, .., max] = INSTALMENT_MONTHS.map(i64::from);
            return Err(MoveError::OutOfRange { field: "instalmentMonths", value: i64::from(plan.months), min, max });
        }
    }
    within("bonuses", clauses.bonuses.len() as i64, 0, MOST_BONUSES as i64)?;
    for bonus in &clauses.bonuses {
        within("bonus", bonus.amount, 1, MAX_FEE)?;
        match bonus.paid_for {
            BonusFor::LeagueAppearances(count)
            | BonusFor::Caps(count)
            | BonusFor::EachAppearance(count)
            | BonusFor::LeagueGoals(count) => within("bonusCount", i64::from(count), 1, MOST_COUNT)?,
            BonusFor::Competition { .. } => {}
        }
    }
    if let Some(back) = clauses.buy_back {
        within("buyBack", back.fee, 1, MAX_FEE)?;
    }
    clauses_fit(clauses, move_day, wage)
}

/// Checks what of `clauses` goes by the day of the move and the wage he is to have: a buy-back price holds after that
/// day, and the selling club pays no more than his whole wage.
pub(crate) fn clauses_fit(clauses: &TransferClauses, move_day: FmDate, wage: i64) -> Result<(), MoveError> {
    if let Some((from, until)) = clauses.buy_back.and_then(|back| back.between) {
        let day = |number: i64| FmDate::from_number(number).map(FmDate::to_number);
        if day(from).is_none() || day(until).is_none() || from <= move_day.to_number() || until < from {
            return Err(MoveError::BuyBackDays { earliest: move_day.plus_days(1).to_number() });
        }
    }
    let most = wage.max(1);
    match clauses.wage_contribution {
        Some(value) if !(1..=most).contains(&value) => {
            Err(MoveError::OutOfRange { field: "wageContribution", value, min: 1, max: most })
        }
        _ => Ok(()),
    }
}

/// An amount as the record holds it; checked against [`MAX_FEE`] before.
fn pounds(amount: i64) -> [u8; 4] {
    u32::try_from(amount).expect("checked against MAX_FEE").to_le_bytes()
}

/// The entries of each list of a record that holds `clauses`: where the list is, and its bytes. Lists with nothing in
/// them are left out. Refused where a bonus is for a competition `rows` does not have.
fn lists(
    p: &PaymentLayout,
    clauses: &TransferClauses,
    rows: &CompetitionRows,
) -> Result<Vec<(u64, Vec<u8>)>, MoveError> {
    let mut lists: Vec<(u64, Vec<u8>)> = Vec::new();
    let mut add = |at: u64, entry: &[u8]| match lists.iter_mut().find(|(place, _)| *place == at) {
        Some((_, bytes)) => bytes.extend_from_slice(entry),
        None => lists.push((at, entry.to_vec())),
    };
    if let Some(plan) = clauses.instalments {
        let mut entry = vec![0u8; p.instalment_size as usize];
        entry[..4].copy_from_slice(&pounds(plan.amount));
        entry[INSTALMENT_MONTHS_AT] = plan.months;
        entry[p.instalment_every as usize] = plan.every();
        add(p.instalments, &entry);
    }
    for bonus in &clauses.bonuses {
        let (at, count) = match bonus.paid_for {
            BonusFor::LeagueAppearances(count) => (p.league_appearances, count),
            BonusFor::Caps(count) => (p.caps, count),
            BonusFor::EachAppearance(count) => (p.each_appearance, count),
            BonusFor::LeagueGoals(count) => (p.league_goals, count),
            BonusFor::Competition { competition, feat } => {
                let row = rows.row(competition).ok_or(MoveError::NoCompetition { uid: competition })?;
                // As the game's own: no date, and -1 where it has no stage, place or other competition to name.
                let mut entry = [0u8; COMPETITION_BONUS];
                entry[..4].copy_from_slice(&UNSET_DATE);
                entry[4..0x10].fill(0xFF);
                entry[BONUS_FEAT] = feat.code();
                entry[BONUS_COMPETITION..BONUS_COMPETITION + 4].copy_from_slice(&row.to_le_bytes());
                entry[BONUS_AMOUNT..BONUS_AMOUNT + 4].copy_from_slice(&pounds(bonus.amount));
                entry[0x1C..0x1E].fill(0xFF);
                add(p.competition_bonuses, &entry);
                continue;
            }
        };
        let mut entry = [0u8; BONUS];
        entry[..4].copy_from_slice(&pounds(bonus.amount));
        entry[4] = count;
        add(at, &entry);
    }
    if let Some(back) = clauses.buy_back {
        let mut entry = [0u8; BUY_BACK];
        entry[..4].copy_from_slice(&pounds(back.fee));
        entry[4] = 0xFF;
        let days = back.between.map_or([UNSET_DATE; 2], |(from, until)| {
            [from, until].map(|day| Kind::Date.encode(day, &[0; 4]).try_into().expect("a date takes 4 bytes"))
        });
        let at = p.buy_back_days as usize;
        entry[at..at + 4].copy_from_slice(&days[0]);
        entry[at + 4..at + 8].copy_from_slice(&days[1]);
        add(p.buy_back, &entry);
    }
    Ok(lists)
}

/// The bonuses the entries of a list of `for_count` hold.
fn read_bonuses(entries: Vec<[u8; BONUS]>, for_count: impl Fn(u8) -> BonusFor) -> impl Iterator<Item = Bonus> {
    entries.into_iter().map(move |entry| Bonus {
        amount: i64::from(u32::from_le_bytes(entry[..4].try_into().expect("4 bytes"))),
        paid_for: for_count(entry[4]),
    })
}

/// The bonus an entry of the competitions' list holds; none for one paid for something the editor does not name, such
/// as reaching a stage of the competition, or for a competition `rows` does not have.
fn read_competition_bonus(entry: &[u8; COMPETITION_BONUS], rows: &CompetitionRows) -> Option<Bonus> {
    let word = |at: usize| u32::from_le_bytes(entry[at..at + 4].try_into().expect("4 bytes"));
    let feat = Feat::from_code(entry[BONUS_FEAT])?;
    let paid_for = BonusFor::Competition { competition: rows.uid(word(BONUS_COMPETITION))?, feat };
    Some(Bonus { amount: i64::from(word(BONUS_AMOUNT)), paid_for })
}

/// The buy-back price an entry of its list holds, whose two days begin at `days`.
fn read_buy_back(entry: &[u8; BUY_BACK], days: usize) -> BuyBack {
    let day = |at: usize| Kind::Date.decode(&entry[at..at + 4]);
    let (from, until) = (day(days), day(days + 4));
    let between = (from > 0 && until > 0).then_some((from, until));
    BuyBack { fee: i64::from(u32::from_le_bytes(entry[..4].try_into().expect("4 bytes"))), between }
}

/// Has the first of the instalment plans `made` paid as often as the first of `old`, where it runs as many months; the
/// others of `old`, which the editor does not show, come after it. A plan takes `size` bytes.
fn keep_interval(made: &mut Vec<u8>, old: &[u8], size: usize) {
    let Some((first, others)) = old.split_at_checked(size) else {
        return;
    };
    if first[INSTALMENT_MONTHS_AT] == made[INSTALMENT_MONTHS_AT] {
        made[INSTALMENT_MONTHS_AT..size].copy_from_slice(&first[INSTALMENT_MONTHS_AT..]);
    }
    made.extend_from_slice(others);
}

/// Gives each of the entries `made` that says what one of `old` says, by `read`, the bytes of that one.
fn keep_same<const SIZE: usize, T: PartialEq>(
    made: &mut [u8],
    old: &mut Vec<[u8; SIZE]>,
    read: impl Fn(&[u8; SIZE]) -> T,
) {
    for entry in made.as_chunks_mut::<SIZE>().0 {
        let says = read(entry);
        if let Some(same) = old.iter().position(|old| read(old) == says) {
            *entry = old.swap_remove(same);
        }
    }
}

impl Session {
    /// Whether an arranged transfer can hold the other clauses besides the shares of the next sale: instalments,
    /// bonuses, a buy-back price and a contribution to his wage.
    pub fn arranges_clauses(&self) -> bool {
        self.layout.transfers.as_ref().is_some_and(|t| t.payment.is_some() && t.payment_size.is_some())
            && self.takes_heap_blocks()
    }

    /// The game's competitions by their places, for the bonuses of `clauses` that name one; empty where none does.
    /// Refused where the game does not have one of them.
    pub(crate) fn competitions_of(&self, clauses: &TransferClauses) -> Result<CompetitionRows, MoveError> {
        let named = |bonus: &Bonus| match bonus.paid_for {
            BonusFor::Competition { competition, .. } => Some(competition),
            _ => None,
        };
        let mut named = clauses.bonuses.iter().filter_map(named).peekable();
        if named.peek().is_none() {
            return Ok(CompetitionRows::default());
        }
        let rows = self.competition_rows().ok_or(MoveError::ClauseLayout)?;
        match named.find(|&uid| rows.row(uid).is_none()) {
            Some(uid) => Err(MoveError::NoCompetition { uid }),
            None => Ok(rows),
        }
    }

    /// Makes a payment record that holds `clauses`, in blocks of the game's heap which `blocks` gets, and gives back
    /// where it is; 0 for one with nothing in it. `over` is the record it takes the place of, if any: what the editor
    /// does not write of that one goes on in the new one (see `keep_unnamed`).
    pub(crate) fn make_payment(
        &self,
        t: &TransfersLayout,
        clauses: &TransferClauses,
        rows: &CompetitionRows,
        over: u64,
        blocks: &mut Vec<u64>,
    ) -> Result<u64, MoveError> {
        if clauses.is_empty() && over == 0 {
            return Ok(0);
        }
        let size = usize::try_from(t.payment_size.ok_or(MoveError::SellOnLayout)?).expect("a record's size");
        let mut record = if over == 0 { vec![0u8; size] } else { self.process.read_bytes(over, size)? };
        if let Some(p) = &t.payment {
            let mut made = lists(p, clauses, rows)?;
            if over != 0 {
                self.keep_unnamed(p, &record, rows, &mut made)?;
            }
            for at in [
                p.instalments,
                p.league_appearances,
                p.caps,
                p.each_appearance,
                p.league_goals,
                p.buy_back,
                p.competition_bonuses,
            ] {
                record[at as usize..at as usize + 24].fill(0);
            }
            for (at, bytes) in made {
                let block = self.heap_block(bytes.len())?;
                blocks.push(block);
                self.process.write_bytes(block, &bytes)?;
                let end = block + bytes.len() as u64;
                for (i, word) in [block, end, end].into_iter().enumerate() {
                    let at = at as usize + 8 * i;
                    record[at..at + 8].copy_from_slice(&word.to_le_bytes());
                }
            }
            let contribution = clauses.wage_contribution.map_or([0; 4], pounds);
            let at = p.wage_contribution as usize;
            record[at..at + 4].copy_from_slice(&contribution);
        }
        let shares = [
            (share_place(t, t.payment_next_sale), clauses.sell_on, MoveError::SellOnLayout),
            (profit_place(t), clauses.profit_share, MoveError::ProfitShareLayout),
        ];
        for (place, percent, missing) in shares {
            match (place, percent) {
                (Some((_, at)), percent) => record[at as usize] = percent.unwrap_or(0),
                (None, Some(_)) => return Err(missing),
                (None, None) => {}
            }
        }
        let payment = self.heap_block(size)?;
        blocks.push(payment);
        self.process.write_bytes(payment, &record)?;
        Ok(payment)
    }

    /// Puts what the old `record` holds and the editor does not name into `made`, the lists of the record that takes its
    /// place: how often instalments over as many months are paid, what else a buy-back price or a competition's bonus
    /// says, where it is the same one, and the bonuses for something the editor has no name for.
    fn keep_unnamed(
        &self,
        p: &PaymentLayout,
        record: &[u8],
        rows: &CompetitionRows,
        made: &mut Vec<(u64, Vec<u8>)>,
    ) -> Result<(), MoveError> {
        let plan = p.instalment_size as usize;
        let instalments = self.payment_bytes(record, p.instalments, plan)?;
        let buy_back: Vec<[u8; BUY_BACK]> = self.payment_list(record, p.buy_back)?;
        let read = |entry: &[u8; BUY_BACK]| read_buy_back(entry, p.buy_back_days as usize);
        let bonuses: Vec<[u8; COMPETITION_BONUS]> = self.payment_list(record, p.competition_bonuses)?;
        let (mut named, rest): (Vec<_>, Vec<_>) =
            bonuses.into_iter().partition(|entry| read_competition_bonus(entry, rows).is_some());
        for (at, bytes) in made.iter_mut() {
            match *at {
                at if at == p.instalments => keep_interval(bytes, &instalments, plan),
                at if at == p.buy_back => keep_same(bytes, &mut buy_back.clone(), read),
                at if at == p.competition_bonuses => {
                    keep_same(bytes, &mut named, |entry| read_competition_bonus(entry, rows));
                    bytes.extend_from_slice(rest.as_flattened());
                }
                _ => {}
            }
        }
        if !rest.is_empty() && !made.iter().any(|(at, _)| *at == p.competition_bonuses) {
            made.push((p.competition_bonuses, rest.concat()));
        }
        Ok(())
    }

    /// What the payment record at `payment` holds, as far as the editor names it; nothing for a null pointer.
    pub(crate) fn read_payment(
        &self,
        t: &TransfersLayout,
        payment: u64,
        rows: &CompetitionRows,
    ) -> Result<TransferClauses, MoveError> {
        let mut clauses = TransferClauses::default();
        let Some(size) = t.payment_size.filter(|_| payment != 0) else {
            return Ok(clauses);
        };
        if !is_user_pointer(payment) {
            return Err(MoveError::NoTransfers);
        }
        let record = self.process.read_bytes(payment, size as usize)?;
        let share =
            |place: Option<(usize, u64)>| place.map(|(_, at)| record[at as usize]).filter(|&percent| percent > 0);
        clauses.sell_on = share(share_place(t, t.payment_next_sale));
        clauses.profit_share = share(profit_place(t));
        let Some(p) = &t.payment else {
            return Ok(clauses);
        };
        let word = |entry: &[u8], at: usize| u32::from_le_bytes(entry[at..at + 4].try_into().expect("4 bytes"));
        clauses.instalments = self
            .payment_bytes(&record, p.instalments, p.instalment_size as usize)?
            .get(..p.instalment_size as usize)
            .map(|entry| Instalments { amount: i64::from(word(entry, 0)), months: entry[INSTALMENT_MONTHS_AT] });
        let mut add = |at: u64, for_count: fn(u8) -> BonusFor| -> Result<(), MoveError> {
            clauses.bonuses.extend(read_bonuses(self.payment_list(&record, at)?, for_count));
            Ok(())
        };
        add(p.league_appearances, BonusFor::LeagueAppearances)?;
        add(p.each_appearance, BonusFor::EachAppearance)?;
        add(p.league_goals, BonusFor::LeagueGoals)?;
        add(p.caps, BonusFor::Caps)?;
        let competitions = self.payment_list(&record, p.competition_bonuses)?;
        clauses.bonuses.extend(competitions.iter().filter_map(|entry| read_competition_bonus(entry, rows)));
        let read = |entry| read_buy_back(entry, p.buy_back_days as usize);
        clauses.buy_back = self.payment_list(&record, p.buy_back)?.first().map(read);
        let contribution = word(&record, p.wage_contribution as usize);
        clauses.wage_contribution = (contribution > 0).then_some(i64::from(contribution));
        Ok(clauses)
    }

    /// The entries, of `SIZE` bytes each, of the list a payment `record` keeps at `at`; none where the list does not
    /// check out.
    fn payment_list<const SIZE: usize>(&self, record: &[u8], at: u64) -> Result<Vec<[u8; SIZE]>, MoveError> {
        Ok(self.payment_bytes(record, at, SIZE)?.as_chunks().0.to_vec())
    }

    /// The bytes of the entries, of `size` each, of the list a payment `record` keeps at `at`; none where the list does
    /// not check out.
    fn payment_bytes(&self, record: &[u8], at: u64, size: usize) -> Result<Vec<u8>, MoveError> {
        let word =
            |i: usize| u64::from_le_bytes(record[at as usize + 8 * i..at as usize + 8 * i + 8].try_into().expect("8"));
        let (begin, end) = (word(0), word(1));
        let bytes = end.wrapping_sub(begin);
        let sound =
            is_user_pointer(begin) && bytes <= (MOST_ENTRIES * size) as u64 && bytes.is_multiple_of(size as u64);
        if !sound || bytes == 0 {
            return Ok(Vec::new());
        }
        Ok(self.process.read_bytes(begin, bytes as usize)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> TransfersLayout {
        crate::profile::windows_layout().transfers.expect("the Windows layout places the transfers")
    }

    fn day(number: i64) -> FmDate {
        FmDate::from_number(number).expect("a date")
    }

    fn checked(clauses: &TransferClauses) -> Result<(), MoveError> {
        check_clauses(&layout(), clauses, day(20331015), 100_000)
    }

    #[test]
    fn each_clause_goes_into_its_own_list() {
        let t = layout();
        let p = t.payment.as_ref().expect("the Windows layout places the clauses");
        let clauses = TransferClauses {
            sell_on: Some(20),
            instalments: Some(Instalments { amount: 30_000_000, months: 36 }),
            bonuses: vec![
                Bonus { amount: 400_000, paid_for: BonusFor::LeagueGoals(10) },
                Bonus { amount: 250_000, paid_for: BonusFor::LeagueAppearances(20) },
                Bonus { amount: 400_000, paid_for: BonusFor::LeagueGoals(20) },
                Bonus { amount: 5_000_000, paid_for: BonusFor::Competition { competition: 11, feat: Feat::Winning } },
            ],
            buy_back: Some(BuyBack { fee: 15_102_368, between: Some((20340620, 20360620)) }),
            ..TransferClauses::default()
        };
        assert!(checked(&clauses).is_ok());
        // The Premier League is the third of these, the Championship the fourth.
        let rows = CompetitionRows::of(&[7, 8, 11, 12]);
        let made = lists(p, &clauses, &rows).expect("the competition is known");
        let at = |place: u64| &made.iter().find(|(at, _)| *at == place).expect("the list").1;
        // As the game's own plan of £30M over three years holds them (its padding aside).
        assert_eq!(at(p.instalments)[..], [0x80, 0xc3, 0xc9, 0x01, 0x24, 0, 0, 0, 0x0c, 0, 0, 0]);
        // The Mac's entries leave no room before the months between two parts (£30M for a move of 2027), nor before the
        // days of a buy-back price.
        let mac = PaymentLayout { instalment_size: 8, instalment_every: 5, buy_back_days: 6, ..p.clone() };
        let on_mac = lists(&mac, &clauses, &rows).expect("the competition is known");
        let plan = &on_mac.iter().find(|(at, _)| *at == p.instalments).expect("the plan").1;
        assert_eq!(plan[..], [0x80, 0xc3, 0xc9, 0x01, 0x24, 0x0c, 0, 0]);
        let price = &on_mac.iter().find(|(at, _)| *at == p.buy_back).expect("the price").1;
        assert_eq!(price[..6], [0xa0, 0x71, 0xe6, 0x00, 0xff, 0]);
        assert_eq!((Kind::Date.decode(&price[6..10]), Kind::Date.decode(&price[10..14])), (20340620, 20360620));
        assert_eq!(price[14..], [0, 0]);
        assert_eq!(Some(read_buy_back(price.first_chunk().expect("one entry"), 6)), clauses.buy_back);
        assert_eq!(at(p.league_goals)[..], [0x80, 0x1a, 0x06, 0, 0x0a, 0, 0, 0, 0x80, 0x1a, 0x06, 0, 0x14, 0, 0, 0]);
        assert_eq!(at(p.league_appearances)[..], [0x90, 0xd0, 0x03, 0, 0x14, 0, 0, 0]);
        // The game's buy-back price of £15,102,368 from 20 June 2034 to 20 June 2036, but for the flags of its days.
        assert_eq!(at(p.buy_back)[..8], [0xa0, 0x71, 0xe6, 0x00, 0xff, 0, 0, 0]);
        let back = Kind::Date.decode(&at(p.buy_back)[8..12]);
        assert_eq!((back, Kind::Date.decode(&at(p.buy_back)[12..])), (20340620, 20360620));
        let win = at(p.competition_bonuses);
        assert_eq!(win.len(), COMPETITION_BONUS);
        assert_eq!(win[BONUS_COMPETITION..BONUS_COMPETITION + 4], 2u32.to_le_bytes());
        assert_eq!(read_competition_bonus(win.first_chunk().expect("one entry"), &rows), Some(clauses.bonuses[3]));
        assert_eq!(win[..4], UNSET_DATE);
        let elsewhere = lists(p, &clauses, &CompetitionRows::of(&[7, 8]));
        assert!(matches!(elsewhere, Err(MoveError::NoCompetition { uid: 11 })));
        assert!(!made.iter().any(|(at, _)| *at == p.caps || *at == p.each_appearance));
    }

    #[test]
    fn a_bonus_for_something_else_is_not_named() {
        // Reaching a stage of the Champions League, and qualifying for it through a league: kinds 1 and 10.
        for code in [1, 10] {
            let mut entry = [0u8; COMPETITION_BONUS];
            entry[BONUS_FEAT] = code;
            assert_eq!(read_competition_bonus(&entry, &CompetitionRows::of(&[11])), None);
        }
    }

    #[test]
    fn what_the_editor_does_not_name_of_a_clause_goes_on() {
        // One of the game's own: £30M over 24 months, paid every half year. Another amount is paid as often; another
        // length as the editor pays it.
        let old = [0x80, 0xc3, 0xc9, 0x01, 24, 0, 0, 0, 6, 0, 0, 0];
        let paid = |amount, months| {
            let clauses = TransferClauses { instalments: Some(Instalments { amount, months }), ..Default::default() };
            let p = layout().payment.expect("the Windows layout places the clauses");
            let mut made = lists(&p, &clauses, &CompetitionRows::default()).expect("no competition").remove(0).1;
            keep_interval(&mut made, &old, old.len());
            (made[..4].to_vec(), made[8], made.len())
        };
        assert_eq!(paid(1, 24), (vec![1, 0, 0, 0], 6, old.len()));
        assert_eq!(paid(1, 36).1, 12);

        // The same on the Mac, whose entries are shorter; the second plan of a record stays behind the first.
        let old = [0x80, 0xc3, 0xc9, 0x01, 24, 6, 7, 7, 1, 0, 0, 0, 12, 6, 0, 0];
        let mut made = vec![1, 0, 0, 0, 24, 12, 0, 0];
        keep_interval(&mut made, &old, 8);
        assert_eq!(made, [&[1, 0, 0, 0, 24, 6, 7, 7], &old[8..]].concat());
        let mut made = vec![1, 0, 0, 0, 36, 12, 0, 0];
        keep_interval(&mut made, &old[..8], 8);
        assert_eq!(made, [1, 0, 0, 0, 36, 12, 0, 0]);
        keep_interval(&mut made, &[], 8);
        assert_eq!(made.len(), 8);

        // A bonus for the same thing keeps the day the game gave it; for more pounds it is another one.
        let rows = CompetitionRows::of(&[11]);
        let entry = |amount: u8, day: u8| {
            let mut entry = [0u8; COMPETITION_BONUS];
            (entry[0], entry[BONUS_AMOUNT]) = (day, amount);
            entry
        };
        let mut made = [entry(5, 1), entry(6, 1), entry(5, 1)].concat();
        keep_same(&mut made, &mut vec![entry(5, 9)], |entry| read_competition_bonus(entry, &rows));
        assert_eq!(made, [entry(5, 9), entry(6, 1), entry(5, 1)].concat());
    }

    #[test]
    fn a_plan_of_a_year_is_paid_every_half_year() {
        assert_eq!(Instalments { amount: 1, months: 12 }.every(), 6);
        assert_eq!(Instalments { amount: 1, months: 24 }.every(), 12);
    }

    #[test]
    fn clauses_out_of_range_are_refused() {
        let with = |change: fn(&mut TransferClauses)| {
            let mut clauses = TransferClauses::default();
            change(&mut clauses);
            checked(&clauses)
        };
        let field = |result: Result<(), MoveError>| match result {
            Err(MoveError::OutOfRange { field, .. }) => field,
            other => panic!("{other:?}"),
        };
        assert!(with(|_| ()).is_ok());
        assert!(matches!(with(|c| (c.sell_on, c.profit_share) = (Some(10), Some(10))), Err(MoveError::BothShares)));
        assert!(matches!(with(|c| c.sell_on = Some(51)), Err(MoveError::SellOn { percent: 51 })));
        assert_eq!(field(with(|c| c.instalments = Some(Instalments { amount: 0, months: 12 }))), "instalments");
        assert_eq!(field(with(|c| c.instalments = Some(Instalments { amount: 1, months: 18 }))), "instalmentMonths");
        let bonus = |amount, paid_for| vec![Bonus { amount, paid_for }];
        let mut clauses = TransferClauses { bonuses: bonus(0, BonusFor::Caps(1)), ..Default::default() };
        assert_eq!(field(checked(&clauses)), "bonus");
        clauses.bonuses = bonus(1, BonusFor::Caps(0));
        assert_eq!(field(checked(&clauses)), "bonusCount");
        clauses.bonuses = bonus(1, BonusFor::Caps(1)).repeat(MOST_BONUSES + 1);
        assert_eq!(field(checked(&clauses)), "bonuses");
        assert_eq!(field(with(|c| c.wage_contribution = Some(100_001))), "wageContribution");
        // He may be bought back from the day after the move, to a later day.
        for between in [(20331015, 20340101), (20340101, 20331231), (20340231, 20350101)] {
            let back = BuyBack { fee: 1, between: Some(between) };
            let refused = checked(&TransferClauses { buy_back: Some(back), ..Default::default() });
            assert!(matches!(refused, Err(MoveError::BuyBackDays { earliest: 20331016 })), "{between:?}");
        }
        let any_day = BuyBack { fee: 1, between: None };
        assert!(checked(&TransferClauses { buy_back: Some(any_day), ..Default::default() }).is_ok());
    }

    #[test]
    fn a_layout_without_the_places_takes_the_shares_alone() {
        let t = TransfersLayout { payment: None, ..layout() };
        let check = |clauses: &TransferClauses| check_clauses(&t, clauses, day(20331015), 1);
        assert!(check(&TransferClauses { sell_on: Some(10), ..Default::default() }).is_ok());
        let refused = check(&TransferClauses { wage_contribution: Some(1), ..Default::default() });
        assert!(matches!(refused, Err(MoveError::ClauseLayout)));
    }
}
