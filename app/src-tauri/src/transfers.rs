//! Moves of players that the game makes on a later day (see `fmlibre_core`'s `arranged.rs` and `pending.rs`): what the
//! window sends and shows of them, arranging a transfer or a loan, the moves the game has agreed itself, changing one or
//! calling it off, and several players moved at once.

use std::collections::{BTreeMap, BTreeSet};

use fmlibre_core::{
    Arranged, ArrangedPlan, Bonus, BonusFor, BuyBack, Change, Entity, Feat, FmDate, Instalments, LoanDeal, MoveChange,
    MoveError, MoveTerms, NOT_FOR_SALE, NewContract, PendingChange, PendingChanged, PendingKind, PendingMove,
    TransferClauses, TransferDeal,
};
use serde::{Deserialize, Serialize};
use tauri::{Manager, State};

use crate::{
    AppState, ClubName, Connection, Failure, LoggedChange, MassFailure, MassReport, MovedClubs, Undo, no_game_date,
    not_connected, not_found,
};

/// The most players one call moves.
const MOST_MOVED: usize = 50;

/// What the clubs agree besides the fee.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Clauses {
    /// The selling club's share of the next sale, in percent, or of the profit on it.
    #[serde(skip_serializing_if = "Option::is_none")]
    sell_on: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    profit_share: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    instalments: Option<InstalmentTerms>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    bonuses: Vec<BonusTerms>,
    #[serde(skip_serializing_if = "Option::is_none")]
    buy_back: Option<BuyBackTerms>,
    /// Pounds a week of his wage the selling club goes on paying.
    #[serde(skip_serializing_if = "Option::is_none")]
    wage_contribution: Option<i64>,
}

/// An amount paid in equal parts over so many months, on top of the fee.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct InstalmentTerms {
    amount: i64,
    months: u8,
}

/// An amount paid once: after a count of something, or for what the club does in a competition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BonusTerms {
    amount: i64,
    #[serde(rename = "for")]
    paid_for: BonusKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    count: Option<i64>,
    /// The competition's UID, and its name as the game has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    competition: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    competition_name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum BonusKind {
    LeagueAppearances,
    Caps,
    EachAppearance,
    LeagueGoals,
    Winning,
    Promotion,
    Survival,
}

/// A price to sign him again for, between two days (numbers like 20281015) or on any.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct BuyBackTerms {
    fee: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    until: Option<i64>,
}

impl BonusTerms {
    fn read(self) -> Bonus {
        // A count out of a byte's range goes on as one the checks refuse.
        let count = self.count.and_then(|count| u8::try_from(count).ok()).unwrap_or(u8::MAX);
        let feat = |feat| BonusFor::Competition { competition: self.competition.unwrap_or_default(), feat };
        let paid_for = match self.paid_for {
            BonusKind::LeagueAppearances => BonusFor::LeagueAppearances(count),
            BonusKind::Caps => BonusFor::Caps(count),
            BonusKind::EachAppearance => BonusFor::EachAppearance(count),
            BonusKind::LeagueGoals => BonusFor::LeagueGoals(count),
            BonusKind::Winning => feat(Feat::Winning),
            BonusKind::Promotion => feat(Feat::Promotion),
            BonusKind::Survival => feat(Feat::Survival),
        };
        Bonus { amount: self.amount, paid_for }
    }

    fn shown(bonus: &Bonus, names: &BTreeMap<u32, String>) -> Self {
        let (paid_for, count, competition) = match bonus.paid_for {
            BonusFor::LeagueAppearances(count) => (BonusKind::LeagueAppearances, Some(count), None),
            BonusFor::Caps(count) => (BonusKind::Caps, Some(count), None),
            BonusFor::EachAppearance(count) => (BonusKind::EachAppearance, Some(count), None),
            BonusFor::LeagueGoals(count) => (BonusKind::LeagueGoals, Some(count), None),
            BonusFor::Competition { competition, feat } => {
                let kind = match feat {
                    Feat::Winning => BonusKind::Winning,
                    Feat::Promotion => BonusKind::Promotion,
                    Feat::Survival => BonusKind::Survival,
                };
                (kind, None, Some(competition))
            }
        };
        BonusTerms {
            amount: bonus.amount,
            paid_for,
            count: count.map(i64::from),
            competition,
            competition_name: competition.and_then(|uid| names.get(&uid).cloned()),
        }
    }
}

impl From<Clauses> for TransferClauses {
    fn from(clauses: Clauses) -> Self {
        TransferClauses {
            sell_on: clauses.sell_on,
            profit_share: clauses.profit_share,
            instalments: clauses.instalments.map(|plan| Instalments { amount: plan.amount, months: plan.months }),
            bonuses: clauses.bonuses.into_iter().map(BonusTerms::read).collect(),
            buy_back: clauses.buy_back.map(|back| BuyBack { fee: back.fee, between: back.from.zip(back.until) }),
            wage_contribution: clauses.wage_contribution,
        }
    }
}

impl Clauses {
    /// `clauses` as the window shows them, the competitions named by `names`.
    fn shown(clauses: &TransferClauses, names: &BTreeMap<u32, String>) -> Self {
        Clauses {
            sell_on: clauses.sell_on,
            profit_share: clauses.profit_share,
            instalments: clauses.instalments.map(|plan| InstalmentTerms { amount: plan.amount, months: plan.months }),
            bonuses: clauses.bonuses.iter().map(|bonus| BonusTerms::shown(bonus, names)).collect(),
            buy_back: clauses.buy_back.map(|back| BuyBackTerms {
                fee: back.fee,
                from: back.between.map(|(from, _)| from),
                until: back.between.map(|(_, until)| until),
            }),
            wage_contribution: clauses.wage_contribution,
        }
    }
}

/// The competitions the bonuses of `clauses` name.
fn named_in<'a>(clauses: impl IntoIterator<Item = &'a TransferClauses>) -> BTreeSet<u32> {
    clauses
        .into_iter()
        .flat_map(|clauses| &clauses.bonuses)
        .filter_map(|bonus| match bonus.paid_for {
            BonusFor::Competition { competition, .. } => Some(competition),
            _ => None,
        })
        .collect()
}

/// A transfer's terms as the dialog sends them.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct TransferRequest {
    wage: Option<i64>,
    expires: Option<i64>,
    /// Pounds, paid as he moves.
    fee: i64,
    /// The day of the move, as a number like 20270701; the next day when none is given.
    day: Option<i64>,
    clauses: Clauses,
}

/// A loan's terms as the dialog sends them.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoanRequest {
    until: i64,
    wage_share: u8,
    #[serde(default)]
    monthly_fee: i64,
    /// Pounds to sign him for good when the loan ends, and whether the club must.
    #[serde(default)]
    option_fee: Option<i64>,
    #[serde(default)]
    mandatory: bool,
    /// The playing time agreed: his squad status at the club he joins; the one he has when none is given.
    #[serde(default)]
    squad_status: Option<u8>,
    #[serde(default)]
    day: Option<i64>,
}

/// What to change of a move agreed: what is left out stays.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ChangeRequest {
    day: Option<i64>,
    fee: Option<i64>,
    wage: Option<i64>,
    expires: Option<i64>,
    clauses: Option<Clauses>,
}

/// A transfer the game is to make on the day of the move: the clubs, the money and the contract he is to have.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArrangedPreview {
    from: ClubName,
    to: ClubName,
    /// Pounds; the game pays it on the day.
    fee: i64,
    clauses: Clauses,
    /// The day the game makes the move, as a number like 20261019.
    move_day: i64,
    contract: NewContract,
}

/// A loan the game is to make, as the plan has it: the clubs, the day, and the loan's terms.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoanPreview {
    from: ClubName,
    to: ClubName,
    /// The day the game makes the loan, and its last day, as numbers like 20261019.
    move_day: i64,
    until: i64,
    /// Pounds a week of his wage the club he joins pays, and the part of his wage that is, in percent.
    wage: i64,
    wage_share: u8,
    /// Pounds a month the club he joins pays his own.
    monthly_fee: i64,
    /// Pounds for which the club he joins signs him for good when the loan ends: if it wants to, or whatever comes where
    /// the fee is mandatory. None for neither.
    #[serde(skip_serializing_if = "Option::is_none")]
    option_fee: Option<i64>,
    mandatory: bool,
    /// His squad status at the club he joins.
    squad_status: u8,
    /// The club he left this season, when the loan would take him to a third (see `Session::moved_this_season`):
    /// in a transfer window the game calls such a loan off.
    #[serde(skip_serializing_if = "Option::is_none")]
    moved_from: Option<MovedFrom>,
}

/// The club a player left this season, and the day he left it as a number like 20270901.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MovedFrom {
    uid: u32,
    name: String,
    left: i64,
}

/// A move the game is to make on a later day, for the list of them.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PendingRow {
    /// The offer's number, which names the move with the player's UID.
    number: u32,
    uid: u32,
    name: String,
    from: Option<ClubName>,
    to: Option<ClubName>,
    /// As a number like 20270701.
    day: i64,
    kind: MoveKind,
    /// Pounds; for a loan, pounds a month.
    fee: i64,
    clauses: Clauses,
    /// The contract he is to have: pounds a week, and its last day, for a loan the loan's.
    wage: Option<i64>,
    expires: Option<i64>,
    loan: Option<PendingLoanTerms>,
    /// Whether the editor arranged it, as far as this connection knows.
    by_editor: bool,
    /// Whether one of the two clubs is a human manager's.
    of_human_club: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum MoveKind {
    Transfer,
    EndOfContract,
    Loan,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PendingLoanTerms {
    wage_share: u8,
    option_fee: Option<i64>,
    mandatory: bool,
}

/// What became of a move agreed, as the log keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Revised {
    CalledOff,
    /// What was changed, each with its values before and after.
    Changed(Vec<Revision>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Revision {
    term: Term,
    /// Pounds, or a day as a number like 20270701; none for the clauses, which are in `MovedClubs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    old: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    new: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Term {
    Day,
    Fee,
    Wage,
    Expires,
    Clauses,
}

/// What `after` has that `before` had not.
fn revisions(before: &PendingMove, after: &PendingMove) -> Vec<Revision> {
    let day = |pending: &PendingMove| Some(pending.day.to_number());
    [
        (Term::Day, day(before), day(after)),
        (Term::Fee, Some(before.fee), Some(after.fee)),
        (Term::Wage, before.wage, after.wage),
        (Term::Expires, before.expires, after.expires),
    ]
    .into_iter()
    .filter(|(_, old, new)| old != new)
    .map(|(term, old, new)| Revision { term, old, new })
    .chain((before.clauses != after.clauses).then_some(Revision { term: Term::Clauses, old: None, new: None }))
    .collect()
}

/// How several players move at once.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ManyRequest {
    /// Whether the game makes the moves on `day` (the next one when none is given), or the editor now.
    arranged: bool,
    #[serde(default)]
    day: Option<i64>,
    fee: ManyFee,
}

/// What each of several players costs.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum ManyFee {
    None,
    /// The same pounds for each.
    Same {
        amount: i64,
    },
    /// So many percent of each one's transfer value.
    Value {
        percent: u32,
    },
}

impl ManyFee {
    /// What a player of the value `value` costs; none for a share of a value the game does not say, or that is no
    /// amount, as for one who is not for sale.
    fn of(self, value: Option<i32>) -> Option<i64> {
        match self {
            ManyFee::None => Some(0),
            ManyFee::Same { amount } => Some(amount),
            ManyFee::Value { percent } => {
                let known = value.filter(|&value| value >= 0 && value != NOT_FOR_SALE)?;
                Some(i64::from(known) * i64::from(percent) / 100)
            }
        }
    }
}

/// What moving several players at once would do.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ManyPreview {
    to: ClubName,
    /// The day of the moves; none for moves made now.
    move_day: Option<i64>,
    rows: Vec<ManyRow>,
    /// What those that can be made cost together, in pounds.
    total: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ManyRow {
    uid: u32,
    name: String,
    from: Option<ClubName>,
    fee: i64,
    /// Why he cannot move; none where he can.
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Failure>,
}

impl Connection {
    /// The day `number` names, for a move; a number that names none is refused as a day out of reach is.
    fn move_day(&self, number: Option<i64>) -> Result<Option<FmDate>, Failure> {
        let Some(number) = number else {
            return Ok(None);
        };
        let today = self.session.game_date().ok_or_else(no_game_date)?;
        let refused = MoveError::MoveDay { earliest: today.plus_days(1).to_number(), latest: 0 };
        FmDate::from_number(number).map(Some).ok_or_else(|| refused.into())
    }

    fn named_club(&self, uid: u32) -> ClubName {
        ClubName { uid, name: self.club_name(uid) }
    }

    /// The names of the competitions the bonuses of `clauses` are for.
    fn bonus_names<'a>(&self, clauses: impl IntoIterator<Item = &'a TransferClauses>) -> BTreeMap<u32, String> {
        let found = self.session.competitions_named(&named_in(clauses));
        found.into_iter().map(|competition| (competition.uid, competition.name)).collect()
    }

    fn show_clauses(&self, clauses: &TransferClauses) -> Clauses {
        Clauses::shown(clauses, &self.bonus_names([clauses]))
    }

    /// Works out arranging the transfer of the player `uid` to the club `club`, for the game to make.
    pub(crate) fn plan_arranged(&self, uid: u32, club: u32, deal: TransferRequest) -> Result<ArrangedPlan, Failure> {
        let player = self.players.get(uid).ok_or_else(|| not_found(Entity::Player, uid))?;
        let to = self.clubs.get(club).ok_or_else(|| not_found(Entity::Club, club))?;
        let deal = TransferDeal {
            terms: MoveTerms { wage: deal.wage, expires: deal.expires },
            fee: deal.fee,
            clauses: deal.clauses.into(),
            day: self.move_day(deal.day)?,
        };
        Ok(self.session.plan_arranged_transfer(player, to, deal, &self.human_clubs)?)
    }

    /// Works out arranging the loan of the player `uid` to the club `club`, for the game to make.
    fn plan_loan(&self, uid: u32, club: u32, loan: &LoanRequest) -> Result<ArrangedPlan, Failure> {
        let player = self.players.get(uid).ok_or_else(|| not_found(Entity::Player, uid))?;
        let to = self.clubs.get(club).ok_or_else(|| not_found(Entity::Club, club))?;
        let deal = LoanDeal {
            until: loan.until,
            wage_share: loan.wage_share,
            monthly_fee: loan.monthly_fee,
            option_fee: loan.option_fee,
            mandatory: loan.mandatory,
            status: loan.squad_status,
            day: self.move_day(loan.day)?,
        };
        Ok(self.session.plan_arranged_loan(player, to, deal, &self.human_clubs)?)
    }

    /// Refuses moving any of the players `uids` while a move agreed for him waits for its day, the game's own or one
    /// the editor arranged: the game makes it on that day from the club he is at, so he stays there until then, or
    /// until it is undone or called off. Where the game's list of them cannot be read, those this connection arranged
    /// count.
    pub(crate) fn refuse_while_arranged(&self, uids: &[u32]) -> Result<(), Failure> {
        let today = self.session.game_date().map(FmDate::to_number);
        let arranged_here = |uid: u32| {
            let standing = self.log.iter().rev().filter(|logged| {
                !logged.earlier
                    && logged.undone_at.is_none()
                    && logged.change.entity == Entity::Player
                    && logged.change.uid == uid
            });
            // The last word on his move: arranged, changed, or called off.
            let last = standing.filter_map(|logged| logged.moved.as_ref()).find(|moved| moved.arranged.is_some());
            last.filter(|moved| moved.revised != Some(Revised::CalledOff))
                .and_then(|moved| moved.arranged)
                .is_some_and(|day| today.is_none_or(|today| today < day))
        };
        let waits = |uid: u32| {
            let due = self.players.get(uid).map(|player| self.session.has_move_due(player));
            due.and_then(Result::ok).unwrap_or_else(|| arranged_here(uid))
        };
        if uids.iter().any(|&uid| waits(uid)) { Err(MoveError::DealUnderWay.into()) } else { Ok(()) }
    }

    /// Logs a transfer or a loan just arranged for the game to make, as a change of the player's `club` from one club UID
    /// to the other on the day of the move. His list row stays as it is: he is still at his club until then.
    fn log_arranged(&mut self, done: Arranged, plan: &ArrangedPlan, batch: Option<u32>) -> LoggedChange {
        let moved = MovedClubs {
            from: Some(self.club_name(plan.from_club)),
            to: Some(self.club_name(plan.to_club)),
            fee: (plan.fee > 0).then_some(plan.fee),
            arranged: Some(plan.move_day.to_number()),
            loan_until: plan.loan.map(|loan| loan.until),
            offer: Some(plan.offer_number),
            clauses: self.show_clauses(&done.clauses),
            ..MovedClubs::default()
        };
        let clubs = (plan.from_club, plan.to_club);
        self.log_agreed(plan.player, clubs, moved, Undo::Arranged(done), batch)
    }

    /// Logs a move agreed that was just changed or called off.
    fn log_revised(&mut self, done: PendingChanged, plan: &PendingChange) -> LoggedChange {
        let shown = plan.after.as_ref().unwrap_or(&plan.before);
        let revised = match &plan.after {
            Some(after) => Revised::Changed(revisions(&plan.before, after)),
            None => Revised::CalledOff,
        };
        let clauses = plan.after.as_ref().filter(|after| after.clauses != plan.before.clauses);
        let clauses = clauses.map(|after| self.show_clauses(&after.clauses)).unwrap_or_default();
        let name = |uid: Option<u32>| uid.map(|uid| self.club_name(uid));
        let moved = MovedClubs {
            from: name(shown.from_club),
            to: name(shown.to_club),
            arranged: Some(shown.day.to_number()),
            loan_until: shown.expires.filter(|_| shown.kind == PendingKind::Loan),
            offer: Some(shown.number),
            clauses,
            revised: Some(revised),
            ..MovedClubs::default()
        };
        let clubs = (shown.from_club.unwrap_or(0), shown.to_club.unwrap_or(0));
        self.log_agreed(plan.before.player, clubs, moved, Undo::Pending(done), None)
    }

    fn log_agreed(
        &mut self,
        player: u32,
        (from, to): (u32, u32),
        moved: MovedClubs,
        undo: Undo,
        batch: Option<u32>,
    ) -> LoggedChange {
        let change = Change {
            entity: Entity::Player,
            uid: player,
            field: "club".to_owned(),
            old: i64::from(from),
            new: i64::from(to),
        };
        let entry = self.entry(change, self.player_name(player), batch);
        self.push_log(LoggedChange { moved: Some(moved), undo: Some(undo), ..entry })
    }

    /// The offers' numbers of the moves this connection arranged, and did not undo.
    fn own_offers(&self) -> BTreeSet<(u32, u32)> {
        let standing = self.log.iter().filter(|logged| !logged.earlier && logged.undone_at.is_none());
        standing
            .filter_map(|logged| {
                let moved = logged.moved.as_ref().filter(|moved| moved.revised.is_none())?;
                Some((logged.change.uid, moved.offer?))
            })
            .collect()
    }

    /// The moves the game is to make on a later day, the soonest first.
    fn pending_rows(&self) -> Result<Vec<PendingRow>, Failure> {
        let moves = self.session.pending_moves()?;
        let names = self.bonus_names(moves.iter().map(|pending| &pending.clauses));
        let own = self.own_offers();
        let human = |club: Option<u32>| club.is_some_and(|uid| self.human_clubs.contains(&uid));
        Ok(moves
            .into_iter()
            .map(|pending| PendingRow {
                number: pending.number,
                uid: pending.player,
                name: self.player_name(pending.player),
                from: pending.from_club.map(|uid| self.named_club(uid)),
                to: pending.to_club.map(|uid| self.named_club(uid)),
                day: pending.day.to_number(),
                kind: match pending.kind {
                    PendingKind::Transfer => MoveKind::Transfer,
                    PendingKind::EndOfContract => MoveKind::EndOfContract,
                    PendingKind::Loan => MoveKind::Loan,
                },
                fee: pending.fee,
                clauses: Clauses::shown(&pending.clauses, &names),
                wage: pending.wage,
                expires: pending.expires,
                loan: pending.loan.map(|loan| PendingLoanTerms {
                    wage_share: loan.wage_share,
                    option_fee: loan.option_fee,
                    mandatory: loan.mandatory,
                }),
                by_editor: own.contains(&(pending.player, pending.number)),
                of_human_club: human(pending.from_club) || human(pending.to_club),
            })
            .collect())
    }

    /// Writes `plan`, worked out just now, and logs it.
    fn revise(&mut self, plan: &PendingChange) -> Result<LoggedChange, Failure> {
        let done = self.session.apply_pending_change(plan)?;
        Ok(self.log_revised(done, plan))
    }

    /// What moving the player `uid` to `club` as `how` asks costs, and whether it can be done.
    fn plan_one(&self, uid: u32, club: u32, how: &ManyRequest) -> (i64, Result<Option<ArrangedPlan>, Failure>) {
        let Some(player) = self.players.get(uid) else {
            return (0, Err(not_found(Entity::Player, uid)));
        };
        // A free agent signed costs nothing.
        let fee = if player.club_uid.is_some() { how.fee.of(player.transfer_value) } else { Some(0) };
        let Some(fee) = fee else {
            return (0, Err(Failure::new("move.noValue", "The game gives this player no transfer value.")));
        };
        let planned = if how.arranged {
            self.plan_arranged(uid, club, TransferRequest { fee, day: how.day, ..TransferRequest::default() }).map(Some)
        } else {
            self.plan_move(uid, club, MoveTerms::default(), None)
                .and_then(|plan| self.plan_fee(plan.from_club, plan.to_club, Some(fee)))
                .map(|_| None)
        };
        (fee, planned)
    }
}

/// How many players one call may move, each once.
fn several(uids: Vec<u32>) -> Result<Vec<u32>, Failure> {
    let mut seen = BTreeSet::new();
    let uids: Vec<u32> = uids.into_iter().filter(|&uid| seen.insert(uid)).collect();
    if uids.len() > MOST_MOVED {
        return Err(Failure::new("move.tooMany", format!("At most {MOST_MOVED} players can move at once."))
            .with("most", MOST_MOVED));
    }
    Ok(uids)
}

/// Checks that the transfer of the player `uid` to the club `club` can be arranged for the game to make on the day given,
/// or the next one, and says what it would be; the error says why it cannot. Nothing is written. Off the window's thread:
/// the first time, finding the game's transfers takes a few seconds.
#[tauri::command]
pub(crate) async fn plan_arranged_transfer(
    app: tauri::AppHandle,
    uid: u32,
    club: u32,
    deal: TransferRequest,
) -> Result<ArrangedPreview, Failure> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let guard = state.lock()?;
        let connection = guard.as_ref().ok_or_else(not_connected)?;
        let plan = connection.plan_arranged(uid, club, deal)?;
        Ok(ArrangedPreview {
            from: connection.named_club(plan.from_club),
            to: connection.named_club(plan.to_club),
            fee: plan.fee,
            clauses: connection.show_clauses(&plan.clauses),
            move_day: plan.move_day.to_number(),
            contract: plan.terms,
        })
    })
    .await?
}

/// Arranges the transfer of the player `uid` to the club `club`, worked out again from the game as it is now, and logs it.
/// The game moves him, writes the move into his history and pays the fee on that day; until then one undo takes it back.
#[tauri::command]
pub(crate) async fn arrange_transfer(
    app: tauri::AppHandle,
    uid: u32,
    club: u32,
    deal: TransferRequest,
) -> Result<LoggedChange, Failure> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut guard = state.lock()?;
        let connection = guard.as_mut().ok_or_else(not_connected)?;
        let plan = connection.plan_arranged(uid, club, deal)?;
        let done = connection.session.apply_arranged_transfer(&plan)?;
        Ok(connection.log_arranged(done, &plan, None))
    })
    .await?
}

/// Checks that the loan of the player `uid` to the club `club` can be arranged on the terms `loan`, and says what it would
/// be; the error says why it cannot. Nothing is written. Off the window's thread, like `plan_arranged_transfer`.
#[tauri::command]
pub(crate) async fn plan_arranged_loan(
    app: tauri::AppHandle,
    uid: u32,
    club: u32,
    loan: LoanRequest,
) -> Result<LoanPreview, Failure> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let guard = state.lock()?;
        let connection = guard.as_ref().ok_or_else(not_connected)?;
        let plan = connection.plan_loan(uid, club, &loan)?;
        let moved_from =
            connection.players.get(uid).zip(connection.clubs.get(plan.to_club)).and_then(|(player, to)| {
                let last = connection.session.moved_this_season(player, to, plan.move_day)?;
                Some(MovedFrom {
                    uid: last.uid,
                    name: last.name.unwrap_or_else(|| connection.club_name(last.uid)),
                    left: last.left.map_or(0, FmDate::to_number),
                })
            });
        Ok(LoanPreview {
            from: connection.named_club(plan.from_club),
            to: connection.named_club(plan.to_club),
            move_day: plan.move_day.to_number(),
            until: plan.loan.map_or(loan.until, |planned| planned.until),
            wage: plan.terms.wage,
            wage_share: loan.wage_share,
            monthly_fee: loan.monthly_fee,
            option_fee: loan.option_fee,
            mandatory: loan.option_fee.is_some() && loan.mandatory,
            squad_status: plan.terms.squad_status,
            moved_from,
        })
    })
    .await?
}

/// Arranges the loan of the player `uid` to the club `club` on the terms `loan`, worked out again from the game as it is
/// now, and logs it. The game makes the loan on its day, as it makes its own; until then one undo takes it back.
#[tauri::command]
pub(crate) async fn arrange_loan(
    app: tauri::AppHandle,
    uid: u32,
    club: u32,
    loan: LoanRequest,
) -> Result<LoggedChange, Failure> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut guard = state.lock()?;
        let connection = guard.as_mut().ok_or_else(not_connected)?;
        let plan = connection.plan_loan(uid, club, &loan)?;
        let done = connection.session.apply_arranged_transfer(&plan)?;
        Ok(connection.log_arranged(done, &plan, None))
    })
    .await?
}

/// The moves the game is to make on a later day, its own and those the editor arranged, the soonest first.
#[tauri::command]
pub(crate) async fn pending_moves(app: tauri::AppHandle) -> Result<Vec<PendingRow>, Failure> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let guard = state.lock()?;
        guard.as_ref().ok_or_else(not_connected)?.pending_rows()
    })
    .await?
}

/// Changes the move of the player `uid` agreed as the offer `number`, and logs it; one undo takes it back until the day.
#[tauri::command]
pub(crate) async fn change_pending_move(
    app: tauri::AppHandle,
    uid: u32,
    number: u32,
    change: ChangeRequest,
) -> Result<LoggedChange, Failure> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut guard = state.lock()?;
        let connection = guard.as_mut().ok_or_else(not_connected)?;
        let change = MoveChange {
            day: connection.move_day(change.day)?,
            fee: change.fee,
            wage: change.wage,
            expires: change.expires,
            clauses: change.clauses.map(TransferClauses::from),
        };
        let plan = connection.session.plan_pending_change(uid, number, &change)?;
        connection.revise(&plan)
    })
    .await?
}

/// Calls off the move of the player `uid` agreed as the offer `number`, as the game calls one off, and logs it; one undo
/// brings it back until its day.
#[tauri::command]
pub(crate) async fn call_off_pending_move(
    app: tauri::AppHandle,
    uid: u32,
    number: u32,
) -> Result<LoggedChange, Failure> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut guard = state.lock()?;
        let connection = guard.as_mut().ok_or_else(not_connected)?;
        let plan = connection.session.plan_call_off(uid, number)?;
        connection.revise(&plan)
    })
    .await?
}

/// A competition a bonus can be for.
#[derive(Serialize)]
pub(crate) struct NamedCompetition {
    uid: u32,
    name: String,
}

/// The competitions the club `club` plays in, its league first, for the bonuses of a transfer to it.
#[tauri::command]
pub(crate) async fn transfer_competitions(app: tauri::AppHandle, club: u32) -> Result<Vec<NamedCompetition>, Failure> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut guard = state.lock()?;
        let connection = guard.as_mut().ok_or_else(not_connected)?;
        // Without the game's matches there is still the league the club has.
        let _ = connection.todays_fixtures();
        let to = connection.clubs.get(club).ok_or_else(|| not_found(Entity::Club, club))?;
        let senior = connection.session.team_object(to, 0)?;
        let fixtures = connection.fixtures.as_ref().and_then(|(_, read)| read.as_ref());
        let found = connection.session.team_competitions(senior, fixtures);
        Ok(found.into_iter().map(|found| NamedCompetition { uid: found.uid, name: found.name }).collect())
    })
    .await?
}

/// Says what moving the players `uids` to the club `club` as `how` asks would do: what each costs, and why one cannot
/// move. Each is worked out on its own, from the game as it is now. Nothing is written.
#[tauri::command]
pub(crate) async fn plan_moves(
    app: tauri::AppHandle,
    uids: Vec<u32>,
    club: u32,
    how: ManyRequest,
) -> Result<ManyPreview, Failure> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let guard = state.lock()?;
        let connection = guard.as_ref().ok_or_else(not_connected)?;
        let mut move_day = None;
        let rows: Vec<ManyRow> = several(uids)?
            .into_iter()
            .map(|uid| {
                let (fee, planned) = connection.plan_one(uid, club, &how);
                if let Ok(Some(plan)) = &planned {
                    move_day = Some(plan.move_day.to_number());
                }
                let from = connection.players.get(uid).and_then(|player| player.club_uid);
                ManyRow {
                    uid,
                    name: connection.player_name(uid),
                    from: from.map(|uid| connection.named_club(uid)),
                    fee,
                    error: planned.err(),
                }
            })
            .collect();
        let total = rows.iter().filter(|row| row.error.is_none()).map(|row| row.fee).sum();
        Ok(ManyPreview { to: connection.named_club(club), move_day, rows, total })
    })
    .await?
}

/// Moves the players `uids` to the club `club` as `how` asks, one after another, each worked out from the game as the one
/// before left it, as one batch: those that cannot move are left where they are, and named.
#[tauri::command]
pub(crate) async fn make_moves(
    app: tauri::AppHandle,
    uids: Vec<u32>,
    club: u32,
    how: ManyRequest,
) -> Result<MassReport, Failure> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut guard = state.lock()?;
        let connection = guard.as_mut().ok_or_else(not_connected)?;
        let uids = several(uids)?;
        let batch = connection.fresh_id();
        let mut report = MassReport { batch, applied: 0, failed: Vec::new() };
        for uid in uids {
            let (fee, planned) = connection.plan_one(uid, club, &how);
            let made = planned.and_then(|plan| match plan {
                Some(plan) => {
                    let done = connection.session.apply_arranged_transfer(&plan)?;
                    connection.log_arranged(done, &plan, Some(batch));
                    Ok(())
                }
                None => connection.move_now(uid, club, MoveTerms::default(), Some(fee), None, Some(batch)).map(|_| ()),
            });
            match made {
                Ok(()) => report.applied += 1,
                Err(error) => {
                    let name = connection.player_name(uid);
                    report.failed.push(MassFailure { uid, name, field: "club".to_owned(), error });
                }
            }
        }
        Ok(report)
    })
    .await?
}

/// The last day of a loan of the player `uid` agreed now until the end of the season: 29 June, at least a month away,
/// and no later than his contract runs; none without an in-game date.
#[tauri::command(async)]
pub(crate) fn season_loan_end(state: State<'_, AppState>, uid: u32) -> Result<Option<i64>, Failure> {
    let guard = state.lock()?;
    let connection = guard.as_ref().ok_or_else(not_connected)?;
    let player = connection.players.get(uid).ok_or_else(|| not_found(Entity::Player, uid))?;
    Ok(connection.session.season_loan_end(player))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clauses_read_from_the_window_and_shown_say_the_same() {
        let text = serde_json::json!({
            "sellOn": 20,
            "instalments": { "amount": 10_000_000, "months": 24 },
            "bonuses": [
                { "amount": 400_000, "for": "leagueGoals", "count": 10 },
                { "amount": 5_000_000, "for": "winning", "competition": 11, "competitionName": "Premier League" },
            ],
            "buyBack": { "fee": 90_000_000, "from": 20280701, "until": 20290630 },
            "wageContribution": 50_000,
        });
        let sent: Clauses = serde_json::from_value(text.clone()).unwrap();
        let clauses = TransferClauses::from(sent);
        assert_eq!(clauses.bonuses[0].paid_for, BonusFor::LeagueGoals(10));
        assert_eq!(clauses.buy_back, Some(BuyBack { fee: 90_000_000, between: Some((20280701, 20290630)) }));
        assert_eq!(named_in([&clauses]), BTreeSet::from([11]));
        let names = BTreeMap::from([(11, "Premier League".to_owned())]);
        assert_eq!(serde_json::to_value(Clauses::shown(&clauses, &names)).unwrap(), text);
        assert_eq!(Clauses::shown(&TransferClauses::default(), &names), Clauses::default());
    }

    #[test]
    fn a_count_a_byte_does_not_hold_goes_on_as_one_the_checks_refuse() {
        for count in [-1, 256, 1_000] {
            let bonus = BonusTerms {
                amount: 1,
                paid_for: BonusKind::Caps,
                count: Some(count),
                competition: None,
                competition_name: None,
            };
            assert_eq!(bonus.read().paid_for, BonusFor::Caps(u8::MAX));
        }
    }

    #[test]
    fn what_a_player_costs_in_a_move_of_several() {
        let value = ManyFee::Value { percent: 150 };
        assert_eq!(value.of(Some(10_000_001)), Some(15_000_001));
        // Not for sale, or a value the game does not say.
        assert_eq!([Some(NOT_FOR_SALE), Some(-1), None].map(|of| value.of(of)), [None; 3]);
        assert_eq!((ManyFee::None.of(Some(5)), ManyFee::Same { amount: 7 }.of(None)), (Some(0), Some(7)));
    }

    #[test]
    fn each_player_moves_once_and_not_too_many_at_once() {
        assert_eq!(several(vec![3, 1, 3, 2, 1]).unwrap(), [3, 1, 2]);
        assert_eq!(several((0..=MOST_MOVED as u32).collect()).unwrap_err().code, "move.tooMany");
    }
}
