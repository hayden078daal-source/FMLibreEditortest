//! What a club keeps in lists of its own: its sponsorship deals, its debts, its affiliated clubs, what its board and its
//! supporters want of it, and its kits (see `fmlibre_core`'s `club_records.rs`): what the window reads and changes of
//! them. The deals are read by `club_sponsorships`.

use fmlibre_core::{
    Affiliation, AffiliationTerms, Change, ClubColours, ClubKits, ClubList, ClubRecordSet, ClubSummary, DealTerms,
    Debt, DebtTerms, Entity, InLeague, KitColours, KitEdit, NewObjective, Objective, ObjectiveTerms, Paid,
    new_objectives,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;

use crate::{AppState, ApplyReport, Connection, Failure, LoggedChange, Undo, not_connected, not_found};

/// What a club keeps in lists of its own, but for its sponsorship deals. None for what the editor cannot read on this
/// version of the game.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClubRecords {
    debts: Option<Vec<Debt>>,
    affiliations: Option<Vec<Affiliation>>,
    /// None as well for a club without a vision, as most are.
    vision: Option<ClubVision>,
    /// None as well for a club without kits.
    kits: Option<ClubKits>,
}

/// What the board and the supporters of a club want of it, and what else they could.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClubVision {
    objectives: Vec<Objective>,
    offered: Vec<NewObjective>,
}

/// What to do with one of a club's lists: with no id something is added, with no terms it is taken away.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", tag = "list")]
pub(crate) enum ClubRecordEdit {
    Deals {
        id: Option<u64>,
        terms: Option<DealTerms>,
    },
    Debts {
        id: Option<u64>,
        terms: Option<DebtTerms>,
        /// Of a new debt: whether the club gets the money.
        #[serde(default)]
        paid: bool,
    },
    Affiliates {
        id: Option<u64>,
        /// Of a new affiliation: the other club, and whether that is the main club of the two.
        #[serde(default)]
        other: Option<u32>,
        #[serde(default)]
        main: bool,
        terms: Option<AffiliationTerms>,
    },
    Objectives {
        id: Option<u64>,
        terms: Option<ObjectiveTerms>,
    },
    Kits {
        colours: Option<ClubColours>,
        parts: Vec<KitColours>,
    },
}

impl ClubRecordEdit {
    fn list(&self) -> ClubList {
        match self {
            ClubRecordEdit::Deals { .. } => ClubList::Deals,
            ClubRecordEdit::Debts { .. } => ClubList::Debts,
            ClubRecordEdit::Affiliates { .. } => ClubList::Affiliates,
            ClubRecordEdit::Objectives { .. } => ClubList::Objectives,
            ClubRecordEdit::Kits { .. } => ClubList::Kits,
        }
    }
}

/// What a change of one of a club's lists was, for the log: the deal, the debt, the affiliation or the objective as the
/// window has it, before and after, none before for one added and none after for one taken away. Of the kits, the
/// colours that changed.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClubNote {
    list: ClubList,
    before: Option<Value>,
    after: Option<Value>,
    /// The pounds of a new debt that went into the club's balance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    paid: Option<u32>,
}

/// What takes a change of one of a club's lists back, and out of its balance the money a new debt brought.
#[derive(Clone)]
pub(crate) struct UndoRecord {
    done: ClubRecordSet,
    paid: Vec<Paid>,
}

impl Connection {
    /// The league the club plays in, with how many clubs play there.
    fn in_league(&self, club: &ClubSummary) -> InLeague {
        let shares = |other: &&ClubSummary| other.league_uid.is_some() && other.league_uid == club.league_uid;
        InLeague { uid: club.league_uid, teams: self.clubs.iter().filter(shares).count() }
    }

    /// The record `id` of one of the club's lists, as the window has it.
    fn club_record(&self, club: &ClubSummary, list: ClubList, id: u64) -> Option<Value> {
        let (session, target) = (&self.session, club.target());
        match list {
            ClubList::Deals => found(session.checked_sponsorships(club).ok()?, |deal| deal.id == id),
            ClubList::Debts => found(session.club_debts(&target).ok()?, |debt| debt.id == id),
            ClubList::Affiliates => found(session.club_affiliations(&target).ok()?, |tie| tie.id == id),
            ClubList::Objectives => {
                let objectives = session.club_objectives(club, self.in_league(club)).ok()??;
                found(objectives, |objective| objective.id == id)
            }
            ClubList::Kits => None,
        }
    }

    /// Writes `edit` to the club's list.
    fn write_club_record(&self, club: &ClubSummary, edit: &ClubRecordEdit) -> Result<ClubRecordSet, Failure> {
        let (session, target) = (&self.session, club.target());
        Ok(match edit {
            ClubRecordEdit::Deals { id, terms } => session.set_club_deal(club, *id, terms.as_ref())?,
            ClubRecordEdit::Debts { id, terms, .. } => session.set_club_debt(&target, *id, terms.as_ref())?,
            ClubRecordEdit::Affiliates { id: Some(id), terms, .. } => {
                session.change_affiliation(&target, *id, terms.as_ref())?
            }
            ClubRecordEdit::Affiliates { id: None, other, main, terms } => {
                let other = other.unwrap_or_default();
                let other = self.clubs.get(other).ok_or_else(|| not_found(Entity::Club, other))?.target();
                let terms = terms.as_ref().ok_or(fmlibre_core::MoveError::SameRecord)?;
                let [main, affiliate] = if *main { [other, target] } else { [target, other] };
                session.add_affiliation(&main, &affiliate, terms)?
            }
            ClubRecordEdit::Objectives { id, terms } => {
                session.set_club_objective(club, self.in_league(club), *id, terms.as_ref())?
            }
            ClubRecordEdit::Kits { colours, parts } => {
                session.set_club_kits(&target, &KitEdit { colours: *colours, parts: parts.clone() })?
            }
        })
    }

    /// Logs a change of one of the club's lists, as a change of its `record.deals`, `record.debts`,
    /// `record.affiliates`, `record.objectives` or `record.kits`: from 0 to 1 for something added, from 1 to 0 for
    /// something taken away and from 1 to 2 for something changed, with what it was and is.
    fn log_club_record(&mut self, club: &ClubSummary, note: ClubNote, undo: UndoRecord) -> LoggedChange {
        let list = match note.list {
            ClubList::Deals => "deals",
            ClubList::Debts => "debts",
            ClubList::Affiliates => "affiliates",
            ClubList::Objectives => "objectives",
            ClubList::Kits => "kits",
        };
        let (old, new) = match (&note.before, &note.after) {
            (None, _) => (0, 1),
            (Some(_), None) => (1, 0),
            (Some(_), Some(_)) => (1, 2),
        };
        let change = Change { entity: Entity::Club, uid: club.uid, field: format!("record.{list}"), old, new };
        let entry = self.entry(change, club.name.clone(), None);
        self.push_log(LoggedChange { record: Some(note), undo: Some(Undo::ClubRecord(undo)), ..entry })
    }

    /// Reads the club's own colours again, after they were changed or put back, for the window draws the club in them.
    fn read_colours_again(&mut self, club: &ClubSummary) {
        if let Ok(Some(kits)) = self.session.club_kits(&club.target()) {
            self.clubs.update(club.uid, |club| club.colours = kits.colours);
        }
    }

    /// The balance of the club `uid` came to be another with one of its lists: frozen money is held at that from now on.
    fn balance_moved(&mut self, uid: u32) {
        let (Some(club), Some(floor)) = (self.clubs.get(uid), self.frozen.money.get_mut(&uid)) else {
            return;
        };
        let balance = self.session.field(Entity::Club, "finance.balance");
        if let Ok(now) = balance.and_then(|balance| self.session.read_field(&club.target(), &balance)) {
            *floor = now;
        }
    }

    /// Takes back a change of one of a club's lists. The money of a new debt leaves the balance first, by its amount, as
    /// the game has moved the money on since; if the debt cannot go, it is paid again.
    pub(crate) fn undo_club_record(&mut self, uid: u32, undo: &UndoRecord) -> Result<(), Failure> {
        self.session.refund_fee(&undo.paid)?;
        if let Err(err) = self.session.undo_club_record(&undo.done) {
            let _ = self.session.repay_fee(&undo.paid);
            return Err(err.into());
        }
        if !undo.paid.is_empty() {
            self.balance_moved(uid);
        }
        if undo.done.list == ClubList::Kits {
            let club = self.clubs.get(uid).cloned();
            club.into_iter().for_each(|club| self.read_colours_again(&club));
        }
        Ok(())
    }
}

/// The first of `list` that `is` it, as the window has it.
fn found<T: Serialize>(list: Vec<T>, is: impl Fn(&T) -> bool) -> Option<Value> {
    list.into_iter().find(is).and_then(|one| serde_json::to_value(one).ok())
}

/// What differs between a club's kits before and after a change: its own colours where they do, and the parts that do.
fn changed_kits(before: ClubKits, after: ClubKits) -> [ClubKits; 2] {
    let differs: Vec<bool> = before.parts.iter().map(|part| !after.parts.contains(part)).collect();
    let ids: Vec<u64> = before.parts.iter().zip(&differs).filter(|(_, d)| **d).map(|(part, _)| part.id).collect();
    let same_colours = before.colours == after.colours;
    [before, after].map(|kits| ClubKits {
        colours: kits.colours.filter(|_| !same_colours),
        parts: kits.parts.into_iter().filter(|part| ids.contains(&part.id)).collect(),
    })
}

/// What the club `club` keeps in lists of its own: what it owes, its affiliated clubs, what its board and its supporters
/// want of it, and its kits. Read from the game each time, some hundred records and no scan. Only reads.
#[tauri::command(async)]
pub(crate) fn club_records(state: State<'_, AppState>, club: u32) -> Result<ClubRecords, Failure> {
    let guard = state.lock()?;
    let connection = guard.as_ref().ok_or_else(not_connected)?;
    let club = connection.clubs.get(club).ok_or_else(|| not_found(Entity::Club, club))?;
    let (session, target) = (&connection.session, club.target());
    let placed = session.reads_club_list(ClubList::Debts);
    let objectives = session.club_objectives(club, connection.in_league(club)).ok().flatten();
    Ok(ClubRecords {
        debts: session.club_debts(&target).ok().filter(|_| placed),
        affiliations: session.club_affiliations(&target).ok().filter(|_| placed),
        vision: objectives.map(|objectives| ClubVision { objectives, offered: new_objectives() }),
        kits: session.club_kits(&target).ok().flatten(),
    })
}

/// Changes one of the lists of the club `club` as `edit` says: adds something to it, changes something in it or takes it
/// away. Logged and undone like any change, a new debt with the money the club got of it.
#[tauri::command(async)]
pub(crate) fn change_club_record(
    state: State<'_, AppState>,
    club: u32,
    edit: ClubRecordEdit,
) -> Result<ApplyReport, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    let club = connection.clubs.get(club).ok_or_else(|| not_found(Entity::Club, club))?.clone();
    let list = edit.list();
    let id = match &edit {
        ClubRecordEdit::Deals { id, .. }
        | ClubRecordEdit::Debts { id, .. }
        | ClubRecordEdit::Affiliates { id, .. }
        | ClubRecordEdit::Objectives { id, .. } => *id,
        ClubRecordEdit::Kits { .. } => None,
    };
    let was = id.and_then(|id| connection.club_record(&club, list, id));
    let kits = |connection: &Connection| connection.session.club_kits(&club.target()).ok().flatten();
    let old_kits = if list == ClubList::Kits { kits(connection) } else { None };
    // The money of a new debt, refused before anything is written where the club's balance cannot take it.
    let money = match &edit {
        ClubRecordEdit::Debts { id: None, terms: Some(terms), paid: true } => terms.left,
        _ => None,
    };
    let paid = match money {
        Some(left) => vec![connection.session.plan_payment(&club.target(), i64::from(left))?],
        None => Vec::new(),
    };
    let done = connection.write_club_record(&club, &edit)?;
    if let Err(err) = connection.session.repay_fee(&paid) {
        connection.session.undo_club_record(&done)?;
        return Err(err.into());
    }
    if !paid.is_empty() {
        connection.balance_moved(club.uid);
    }
    let (before, after) = match old_kits.zip(if list == ClubList::Kits { kits(connection) } else { None }) {
        Some((before, after)) => {
            let [before, after] = changed_kits(before, after).map(|kits| serde_json::to_value(kits).ok());
            connection.read_colours_again(&club);
            (before, after)
        }
        None => (was, connection.club_record(&club, list, done.id)),
    };
    let note = ClubNote { list, before, after, paid: money };
    let applied = vec![connection.log_club_record(&club, note, UndoRecord { done, paid })];
    Ok(ApplyReport { applied, failed: Vec::new() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fmlibre_core::KitPart;

    #[test]
    fn only_the_kits_that_changed_are_logged() {
        let part = |id, main| KitPart { id, kit: 0, goalkeeper: false, part: 1, main, second: 0, number: 0 };
        let kits = |background, mains: [u32; 2]| ClubKits {
            colours: Some(ClubColours { foreground: 0, background }),
            parts: vec![part(1, mains[0]), part(2, mains[1])],
        };
        let [before, after] = changed_kits(kits(7, [10, 20]), kits(7, [10, 21]));
        assert_eq!((before.colours, before.parts), (None, vec![part(2, 20)]));
        assert_eq!((after.colours, after.parts), (None, vec![part(2, 21)]));
        let [before, after] = changed_kits(kits(7, [1, 2]), kits(8, [1, 2]));
        assert_eq!((before.parts.len(), after.parts.len()), (0, 0));
        assert_eq!(after.colours, Some(ClubColours { foreground: 0, background: 8 }));
    }

    /// The window names the list, and what it leaves out is none.
    #[test]
    fn an_edit_is_read_as_the_window_sends_it() {
        let edit = |text: &str| serde_json::from_str::<ClubRecordEdit>(text).expect("an edit");
        let debt =
            edit(r#"{"list":"debts","id":null,"terms":{"kind":1,"left":5,"interest":2,"end":20300630},"paid":true}"#);
        let ClubRecordEdit::Debts { id: None, terms: Some(terms), paid: true } = debt else { panic!("a new debt") };
        assert_eq!(terms.left, Some(5));
        let later = edit(r#"{"list":"debts","id":9,"terms":{"kind":1,"left":null,"interest":2,"end":20300630}}"#);
        let ClubRecordEdit::Debts { id: Some(9), terms: Some(terms), paid: false } = later else { panic!("a debt") };
        assert_eq!(terms.left, None);
        let deal = edit(r#"{"list":"deals","id":12}"#);
        assert!(matches!(deal, ClubRecordEdit::Deals { id: Some(12), terms: None }) && deal.list() == ClubList::Deals);
        let tie = edit(r#"{"list":"affiliates","other":679,"main":true,"terms":{"kind":0,"fee":0,"benefits":[2]}}"#);
        assert!(matches!(tie, ClubRecordEdit::Affiliates { id: None, other: Some(679), main: true, terms: Some(_) }));
        let kits = edit(r#"{"list":"kits","colours":{"foreground":1,"background":2},"parts":[]}"#);
        assert!(matches!(kits, ClubRecordEdit::Kits { colours: Some(_), .. }));
    }
}
