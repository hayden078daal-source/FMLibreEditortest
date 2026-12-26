//! The game's competitions by their rows, and those a club plays in.
//!
//! The bonuses of a transfer or a contract name a competition by its row in the game's table of them (see `tables.rs`),
//! not by its UID: the game's own hold 7 for the Premier League (UID 11) and 637 for the Champions League (UID 1301394).
//! Read on Steam 27314995 (a save of October 2033): 8,331 competitions, each with its row in a field of its own. A bonus
//! made with a UID reads "win the comp#1" on the game's Clauses page.

use std::collections::BTreeSet;

use crate::fixtures::Fixtures;
use crate::prize_money::Competition;
use crate::session::Session;
use crate::tables::heads;

/// The UID the game's database gives friendlies as a competition.
const FRIENDLY: u32 = 104_551;

/// The game's competitions, by their rows.
#[derive(Debug, Default)]
pub(crate) struct CompetitionRows {
    /// Where each is, and its UID; 0 and 0 for a row without one.
    rows: Vec<(u64, u32)>,
}

impl CompetitionRows {
    /// The UID of the competition of the row `row`.
    pub(crate) fn uid(&self, row: u32) -> Option<u32> {
        self.rows.get(row as usize).filter(|(at, _)| *at != 0).map(|&(_, uid)| uid)
    }

    /// The row of the competition `uid`.
    pub(crate) fn row(&self, uid: u32) -> Option<u32> {
        let row = self.rows.iter().position(|&(at, held)| at != 0 && held == uid)?;
        u32::try_from(row).ok()
    }

    /// Where the competition `uid` is.
    fn address(&self, uid: u32) -> Option<u64> {
        self.rows.iter().find(|&&(at, held)| at != 0 && held == uid).map(|&(at, _)| at)
    }

    #[cfg(test)]
    pub(crate) fn of(uids: &[u32]) -> Self {
        Self { rows: uids.iter().enumerate().map(|(row, &uid)| (0x1_0000 + row as u64 * 0x1B0, uid)).collect() }
    }
}

impl Session {
    /// The game's competitions by their rows; none where the layout does not place them, or where a competition of the
    /// game's table does not hold the row it is at.
    pub(crate) fn competition_rows(&self) -> Option<CompetitionRows> {
        let layout = self.layout.competition.as_ref()?;
        let row_at = layout.row?;
        let records = self.table("COMP")?;
        let head = row_at.max(layout.uid) as usize + 4;
        let word = |bytes: &[u8], at: u64| bytes[at as usize..at as usize + 4].try_into().map(u32::from_le_bytes).ok();
        let held = heads(&self.process, &records, head).into_iter().zip(&records).enumerate();
        let rows: Option<Vec<(u64, u32)>> = held
            .map(|(row, (head, &at))| match head {
                Some(head) if word(&head, row_at)? as usize == row => Some((at, word(&head, layout.uid)?)),
                Some(_) => None,
                None => Some((0, 0)),
            })
            .collect();
        rows.map(|rows| CompetitionRows { rows })
    }

    /// The competitions `uids`, with their names; those the game does not have are left out.
    pub fn competitions_named(&self, uids: &BTreeSet<u32>) -> Vec<Competition> {
        let (Some(layout), false) = (self.layout.competition.as_ref(), uids.is_empty()) else {
            return Vec::new();
        };
        let Some(rows) = self.competition_rows() else {
            return Vec::new();
        };
        uids.iter().filter_map(|&uid| self.read_competition(rows.address(uid)?, layout)).collect()
    }

    /// The competitions the team at `team` plays in: those the matches arranged for it are of, by name, with its league
    /// first, friendlies left out. The league its club has stands last where it has no match of it: West Ham, playing the
    /// Championship's season, still had the Premier League there (Steam 27314995, October 2033).
    pub fn team_competitions(&self, team: u64, fixtures: Option<&Fixtures>) -> Vec<Competition> {
        let Some(layout) = self.layout.competition.as_ref() else {
            return Vec::new();
        };
        let league = self.layout.team.competition.and_then(|at| self.process.read_u64(team + at).ok());
        let entered = fixtures.map(|fixtures| fixtures.competitions_of(team)).unwrap_or_default();
        let read = |at: u64| self.read_competition(at, layout).filter(|found| found.uid != FRIENDLY);
        let mut found: Vec<Competition> =
            entered.iter().filter(|&&at| Some(at) != league).filter_map(|&at| read(at)).collect();
        found.sort_by(|a, b| a.name.cmp(&b.name));
        if let Some(own) = league.and_then(read) {
            let place = if league.is_some_and(|at| entered.contains(&at)) { 0 } else { found.len() };
            found.insert(place, own);
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_competition_is_named_by_its_row() {
        let mut rows = CompetitionRows::of(&[5, 6, 7, 1_301_394]);
        assert_eq!((rows.uid(3), rows.uid(4)), (Some(1_301_394), None));
        assert_eq!((rows.row(1_301_394), rows.row(3)), (Some(3), None));
        assert_eq!(rows.address(7), Some(0x1_0000 + 2 * 0x1B0));
        // A row without a competition is none's.
        rows.rows.push((0, 0));
        assert_eq!((rows.uid(4), rows.row(0), rows.address(0)), (None, None, None));
    }
}
