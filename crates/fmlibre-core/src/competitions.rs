//! The game's competitions by their places in its array, and those a club plays in.
//!
//! The bonuses of a transfer or a contract name a competition by that place, not by its UID: the game's own hold 7 for
//! the Premier League (UID 11) and 637 for the Champions League (UID 1301394). Read on Steam 27314995 (a save of October
//! 2033): 8,331 competitions, 0x1B0 bytes apart, each with its place in a field of its own. A bonus made with a UID reads
//! "win the comp#1" on the game's Clauses page. The array is reached from a club's league, whose own place says where the
//! first competition is.

use std::collections::BTreeSet;

use fmlibre_mem::is_user_pointer;

use crate::fixtures::Fixtures;
use crate::prize_money::Competition;
use crate::session::Session;

/// The UID the game's database gives friendlies as a competition.
const FRIENDLY: u32 = 104_551;

/// How many competitions are read at once, and the most the array is taken to hold.
const ROWS_AT_ONCE: usize = 512;
const MOST_ROWS: usize = 1 << 16;

/// The competitions' array: where the first is, the bytes from one to the next, and the UID of each.
#[derive(Debug, Default)]
pub(crate) struct CompetitionRows {
    first: u64,
    size: u64,
    uids: Vec<u32>,
}

impl CompetitionRows {
    /// The UID of the competition at the place `row`.
    pub(crate) fn uid(&self, row: u32) -> Option<u32> {
        self.uids.get(row as usize).copied()
    }

    /// The place of the competition `uid`.
    pub(crate) fn row(&self, uid: u32) -> Option<u32> {
        let row = self.uids.iter().position(|&held| held == uid)?;
        u32::try_from(row).ok()
    }

    /// Where the competition `uid` is.
    fn address(&self, uid: u32) -> Option<u64> {
        self.row(uid).map(|row| self.first + u64::from(row) * self.size)
    }

    #[cfg(test)]
    pub(crate) fn of(uids: &[u32]) -> Self {
        Self { uids: uids.to_vec(), ..Self::default() }
    }
}

impl Session {
    /// The game's competitions by their places; none where the layout does not place them, or where what it leads to
    /// does not read as that array.
    pub(crate) fn competition_rows(&self) -> Option<CompetitionRows> {
        let layout = self.layout.competition.as_ref()?;
        let (row_at, size) = (layout.row?, layout.size?);
        let known = self.any_league()?;
        let class = self.process.read_u64(known).ok()?;
        let row = self.process.read_u32(known + row_at).ok()?;
        let first = known.checked_sub(u64::from(row) * size)?;
        let step = usize::try_from(size).ok()?;
        let mut uids = Vec::new();
        'array: while uids.len() < MOST_ROWS {
            let at = first + (uids.len() * step) as u64;
            // The last rows end before a whole block does: one row at a time from there on.
            let block = self.process.read_bytes(at, ROWS_AT_ONCE * step).or_else(|_| self.process.read_bytes(at, step));
            let Ok(block) = block else { break };
            for held in block.chunks_exact(step) {
                let half = |at: u64| held.get(at as usize..at as usize + 4)?.try_into().ok().map(u32::from_le_bytes);
                let in_place = held[..8] == class.to_le_bytes() && half(row_at)? as usize == uids.len();
                if !in_place {
                    break 'array;
                }
                uids.push(half(layout.uid)?);
            }
        }
        (uids.len() > row as usize).then_some(CompetitionRows { first, size, uids })
    }

    /// The league of the first club that plays in one.
    fn any_league(&self) -> Option<u64> {
        let (club, team) = (&self.layout.club, &self.layout.team);
        let league_at = team.competition?;
        let (begin, count) = self.arrays.clubs.as_ref()?.locate(&self.process, &self.plugin).ok()?;
        let clubs = self.process.read_bytes(begin, (count * 8) as usize).ok()?;
        let follow = |at: u64| self.process.read_u64(at).ok().filter(|&found| is_user_pointer(found));
        clubs.as_chunks::<8>().0.iter().map(|at| u64::from_le_bytes(*at)).filter(|&at| is_user_pointer(at)).find_map(
            |object| {
                let senior = follow(follow(object + club.teams)?)?;
                follow(senior + league_at)
            },
        )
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
    fn a_competition_is_named_by_its_place() {
        let rows = CompetitionRows { first: 0x1_0000, size: 0x1B0, uids: vec![5, 6, 7, 1_301_394] };
        assert_eq!((rows.uid(3), rows.uid(4)), (Some(1_301_394), None));
        assert_eq!((rows.row(1_301_394), rows.row(3)), (Some(3), None));
        assert_eq!(rows.address(7), Some(0x1_0000 + 2 * 0x1B0));
    }
}
