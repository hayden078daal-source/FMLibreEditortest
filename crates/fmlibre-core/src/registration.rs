//! Who a club's teams have registered for the competitions they play in, and registering more of its players or fewer on
//! any day (#312). The game takes registrations only on the days a competition's rules give: a player who came after
//! them watches until the next.
//!
//! A competition's set of fixture rules (see `rules.rs`) names the kind of list its squads are registered on: one for a
//! nation's league, one for UEFA's three competitions, others by continent, or none. A player on a team's list has an
//! entry in his own list of relations (see `relations.rs`): the team, the relation 25 and the kind of list. The game
//! looks for that entry when it asks whether he may play. Tried in the game: a player given one by the editor in a month
//! his club could register nobody was picked for its next match in the Champions League and played it (see
//! docs/recon/fm27-squad-registration.md).
//!
//! Some competitions let young players play without being registered, which the game works out for each of them; the
//! editor says who is on the list, not who may play without.

use serde::Serialize;

use crate::clubs::ClubSummary;
use crate::fixtures::Fixtures;
use crate::players::{PlayerIndex, PlayerSummary};
use crate::prize_money::Competition;
use crate::profile::RulesLayout;
use crate::relations::ListChange;
use crate::rules::{CompetitionRules, SquadRule};
use crate::session::Session;
use crate::squad::Loan;
use crate::squad_limits::{LimitCount, Passport, SquadLimit, SquadLimits};
use crate::transfer::MoveError;
use crate::work_permit::PermitState;

/// In a player's list of relations: a team for a target, and the relation that says he is on one of its lists.
const TEAM: u8 = 4;
const REGISTERED: u8 = 25;

/// What a set of fixture rules says for its kind of list when no club registers a squad: 255 for none at all, 11 for
/// the squads national teams name.
const NO_LIST: [u8; 2] = [11, 255];

/// The most players a set says its squads may have where it sets no limit.
const NO_LIMIT: u8 = 99;

/// The game's name for the rule on how many players a squad may have.
const SQUAD_SIZE: &str = "max_squad_size";

/// The most competitions a list is said to be for when the team has had no match of any of them: more are not a team's
/// (a nation's league list is that of every such nation).
const FEW: usize = 3;

/// How far back a match is one of this season's, in days. Older ones are left over in the game's memory.
const SEASON: i64 = 330;

/// The kind of list a competition's squads are registered on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListKind {
    /// The game's number for it.
    pub kind: u8,
    /// The most players a squad may have on it; none where the competition sets no limit.
    pub most: Option<u8>,
}

/// A list a team of a club registers its squad on.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SquadList {
    /// The team's place in its club's list of teams, 0 for the senior one.
    pub team: usize,
    #[serde(flatten)]
    pub list: ListKind,
    /// The competitions the team plays that take their squads from it, the one whose limits it has first.
    pub competitions: Vec<Competition>,
    /// The players of the club on it.
    pub registered: Vec<u32>,
    /// The limits a squad has to keep, as far as the editor counts them, each with the players of the club it counts,
    /// on the list or not.
    pub limits: Vec<LimitCount>,
}

/// A player who can be registered: one who plays for a team of the club.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Eligible {
    pub uid: u32,
    /// The place of the team he plays for in the club's list of teams.
    pub team: usize,
    /// Whether he is there on loan.
    pub on_loan: bool,
}

/// A team of the club, to name it by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListTeam {
    pub index: usize,
    /// The game's code for the kind of team: 0 for the first team.
    pub kind: u8,
    pub age_limit: Option<u8>,
}

/// The lists of a club's teams, and the players who can be registered on them.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SquadLists {
    pub teams: Vec<ListTeam>,
    pub players: Vec<Eligible>,
    pub lists: Vec<SquadList>,
}

/// How a player would count in a competition, for the club he plays for.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Eligibility {
    pub competition: Competition,
    /// Whether he is foreign to the competition's nation; none for one without a nation.
    pub foreign: Option<bool>,
    /// Whether he counts as a European there; none for one without a nation, or whose leagues make no such difference.
    pub european: Option<bool>,
    /// Whether he needs a work permit to play for a club of the competition's nation, and has one; none for a
    /// competition without a nation, and where the editor cannot tell.
    pub permit: Option<PermitState>,
    /// Its limits on a squad, a match squad and an eleven that the editor counts, and whether each counts him.
    pub limits: Vec<LimitOnPlayer>,
}

/// A limit of a competition, and whether it counts a player.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitOnPlayer {
    #[serde(flatten)]
    pub limit: SquadLimit,
    pub counts: bool,
}

/// Registering a player on a list, or taking him off it, worked out from the game as it is now.
#[derive(Debug, Clone)]
pub struct RegistrationPlan {
    pub player: u32,
    /// Whether he is to be on the list.
    pub registered: bool,
    change: ListChange,
}

/// A player registered on a list, or taken off it: what was done, and what undoing it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegistrationSet {
    pub player: u32,
    pub club: u32,
    pub team: usize,
    pub kind: u8,
    pub registered: bool,
}

/// An entry of a player's list of relations that says he is on a list: where it is, the team and the kind of list.
struct Entry {
    index: usize,
    team: u64,
    kind: u8,
}

impl Session {
    /// Whether the editor can register a club's players: the squad rules were checked on this build of the game, and its
    /// layout says which list each competition's squads are registered on.
    pub fn registers_squads(&self) -> bool {
        self.squad_rules_checked()
            && self
                .layout
                .rules
                .as_ref()
                .is_some_and(|r| r.fixture_squad_list.is_some() && r.fixture_squad_most.is_some())
    }

    /// The kind of list the competitions of the set of fixture rules at `set` register their squads on; none where they
    /// register none, or where the layout does not place it.
    pub(crate) fn list_kind(&self, layout: &RulesLayout, set: u64) -> Option<ListKind> {
        let byte = |at: Option<u64>| self.process.read_bytes(set + at?, 1).ok().map(|bytes| bytes[0]);
        let (kind, most) = (byte(layout.fixture_squad_list)?, byte(layout.fixture_squad_most)?);
        (!NO_LIST.contains(&kind) && most > 0).then_some(ListKind { kind, most: (most < NO_LIMIT).then_some(most) })
    }

    /// The lists the teams of `club` register their squads on, by the competitions they play: the matches to come
    /// (`fixtures`) and the club's league say which, and its players' registrations for one the team has no match of
    /// yet, or no longer. With the players who can be on them, the limits each has and whom those count. `rules` are the
    /// competitions' (see [`Session::squad_rules`]).
    pub fn squad_lists(
        &self,
        club: &ClubSummary,
        rules: &[CompetitionRules],
        fixtures: &Fixtures,
        players: &PlayerIndex,
    ) -> Result<SquadLists, MoveError> {
        let teams = self.team_objects(club)?;
        let mut eligible = Vec::new();
        let mut named = Vec::new();
        for team in self.club_teams(club, players)? {
            named.push(ListTeam { index: team.index, kind: team.kind, age_limit: team.age_limit });
            let here = team.players.iter().filter(|member| member.plays_here);
            eligible.extend(here.map(|member| Eligible {
                uid: member.uid,
                team: team.index,
                on_loan: member.loan == Some(Loan::In),
            }));
        }
        let squad: Vec<&PlayerSummary> = eligible.iter().filter_map(|player| players.get(player.uid)).collect();
        let mut on_lists: Vec<(u32, u64, u8)> = Vec::new();
        for player in &squad {
            on_lists.extend(self.registrations(player)?.iter().map(|entry| (player.uid, entry.team, entry.kind)));
        }

        let today = self.game_date();
        let since = |team: u64, days: i64| match today {
            Some(today) => fixtures.competitions_since(team, today.plus_days(-days)),
            None => fixtures.competitions_of(team),
        };
        let mut lists: Vec<SquadList> = Vec::new();
        for (index, &team) in teams.iter().enumerate() {
            let plays = since(team, 0);
            let of_team = |rules: &&CompetitionRules| {
                plays.contains(&rules.places().db) || (index == 0 && Some(rules.competition.uid) == club.league_uid)
            };
            let mut found: Vec<(u8, Vec<&CompetitionRules>)> = Vec::new();
            for rules in rules.iter().filter(of_team) {
                let Some(list) = rules.squad_list else { continue };
                match found.iter_mut().find(|(kind, _)| *kind == list.kind) {
                    Some((_, of_kind)) => of_kind.push(rules),
                    None => found.push((list.kind, vec![rules])),
                }
            }
            // One its players are on though the team has no match to come: the competitions it has played this season, or
            // all of the list's where they are few.
            let played = since(team, SEASON);
            for &(_, of, kind) in &on_lists {
                if of == team && !found.iter().any(|&(known, _)| known == kind) {
                    let mut of_kind: Vec<_> =
                        rules.iter().filter(|rules| rules.squad_list.is_some_and(|list| list.kind == kind)).collect();
                    if of_kind.iter().any(|rules| played.contains(&rules.places().db)) {
                        of_kind.retain(|rules| played.contains(&rules.places().db));
                    }
                    if (1..=FEW).contains(&of_kind.len()) {
                        found.push((kind, of_kind));
                    }
                }
            }
            for (kind, mut of_kind) in found {
                in_order(&mut of_kind, club.league_uid);
                let first = of_kind[0];
                let limits = SquadLimits::of_list(first);
                // A continent's competitions count a player as trained in the club's own nation.
                let nation = first.competition.nation_uid.or(club.nation_uid);
                let passports: Vec<(u32, Passport)> =
                    squad.iter().map(|player| (player.uid, self.passport(player, nation, club.uid))).collect();
                lists.push(SquadList {
                    team: index,
                    list: ListKind { kind, most: of_kind.iter().find_map(|rules| most_on(rules)) },
                    competitions: of_kind.iter().map(|rules| rules.competition.clone()).collect(),
                    registered: on_lists
                        .iter()
                        .filter(|&&(_, of, on)| (of, on) == (team, kind))
                        .map(|&(uid, ..)| uid)
                        .collect(),
                    limits: limits.count(&passports, &[]),
                });
            }
        }
        Ok(SquadLists { teams: named, players: eligible, lists })
    }

    /// How `player` would count under the rules of the competition `rules`, playing for `club`: whether he is foreign to
    /// it, and which of its limits count him. A continent's competition counts a player as trained in the club's own
    /// nation.
    pub fn eligibility(
        &self,
        player: &PlayerSummary,
        club: Option<&ClubSummary>,
        rules: &CompetitionRules,
    ) -> Eligibility {
        let own = rules.competition.nation_uid;
        let nation = own.or(club.and_then(|club| club.nation_uid));
        let passport = self.passport(player, nation, club.map_or(0, |club| club.uid));
        let limits = SquadLimits::all_of(rules).limits.into_iter();
        Eligibility {
            competition: rules.competition.clone(),
            foreign: own.map(|_| passport.foreign),
            european: own.filter(|&nation| self.league_terms(nation).tell_europeans()).map(|_| passport.european),
            permit: own.and_then(|nation| self.permit_state(player, nation)),
            limits: limits.map(|limit| LimitOnPlayer { counts: limit.counts(&passport), limit }).collect(),
        }
    }

    /// Works out registering `player` on the list `kind` of the team at `team` in the list of `club`, or taking him off
    /// it. None when he is as wanted already. Only one who plays for the club can be registered; anyone can be taken
    /// off. Nothing is written.
    pub fn plan_registration(
        &self,
        player: &PlayerSummary,
        club: &ClubSummary,
        team: usize,
        kind: u8,
        registered: bool,
    ) -> Result<Option<RegistrationPlan>, MoveError> {
        let team = self.team_object(club, team)?;
        let list = self.relation_list(player)?.ok_or(MoveError::RelationsFull)?;
        let known = self.registered_on(&list.entries).into_iter().find(|on| (on.team, on.kind) == (team, kind));
        let change = match (known, registered) {
            (Some(_), true) | (None, false) => return Ok(None),
            (Some(on), false) => self.entry_removed(&list, on.index),
            (None, true) => {
                let p = &self.layout.player;
                let plays_for = self.process.read_u64(player.address + p.at(p.team, player.shift))?;
                if !self.team_objects(club)?.contains(&plays_for) {
                    return Err(MoveError::NotInTeam);
                }
                self.entry_added(&list, &self.registration_entry(team, kind))?
            }
        };
        Ok(Some(RegistrationPlan { player: player.uid, registered, change }))
    }

    /// Registers `player` as [`Session::plan_registration`] works out, or takes him off the list; whether it did
    /// anything. The same the other way round undoes it.
    pub fn register(
        &self,
        player: &PlayerSummary,
        club: &ClubSummary,
        team: usize,
        kind: u8,
        registered: bool,
    ) -> Result<Option<RegistrationSet>, MoveError> {
        let Some(plan) = self.plan_registration(player, club, team, kind, registered)? else {
            return Ok(None);
        };
        self.write_relations(&plan.change)?;
        Ok(Some(RegistrationSet { player: player.uid, club: club.uid, team, kind, registered }))
    }

    /// The lists `player` is on.
    fn registrations(&self, player: &PlayerSummary) -> Result<Vec<Entry>, MoveError> {
        Ok(self.relation_list(player)?.map(|list| self.registered_on(&list.entries)).unwrap_or_default())
    }

    fn registered_on(&self, entries: &[Vec<u8>]) -> Vec<Entry> {
        let r = &self.layout.relation;
        let here = |entry: &&Vec<u8>| (entry[r.target_kind as usize], entry[r.relation as usize]) == (TEAM, REGISTERED);
        let entries = entries.iter().enumerate().filter(|(_, entry)| here(entry));
        entries
            .map(|(index, entry)| Entry {
                index,
                team: u64::from_le_bytes(entry[r.target as usize..r.target as usize + 8].try_into().expect("8 bytes")),
                kind: entry[r.value as usize],
            })
            .collect()
    }

    /// The bytes of a new entry that puts a player on the list `kind` of the team at `team`, as the game writes one.
    fn registration_entry(&self, team: u64, kind: u8) -> Vec<u8> {
        let r = &self.layout.relation;
        let mut entry = vec![0u8; r.size as usize];
        entry[r.target as usize..r.target as usize + 8].copy_from_slice(&team.to_le_bytes());
        entry[r.target_kind as usize] = TEAM;
        entry[r.relation as usize] = REGISTERED;
        entry[r.value as usize] = kind;
        entry[r.size as usize - 1] = 0xFF;
        entry
    }
}

/// The most players a squad may have on the list of the competition `rules`: what its rule on a squad's size says this
/// season, which may have been changed, and what its set of fixture rules says where no such rule is for every club.
fn most_on(rules: &CompetitionRules) -> Option<u8> {
    let list = rules.squad_list?;
    let for_all = |rule: &&SquadRule| rule.name.as_deref() == Some(SQUAD_SIZE) && rule.condition.is_none();
    let sizes = rules.current.iter().filter(for_all).filter(|rule| rule.at_most());
    match sizes.filter_map(|rule| u8::try_from(rule.value).ok()).min() {
        Some(most) => (most < NO_LIMIT).then_some(most),
        None => list.most,
    }
}

/// The competitions of one list as the editor names them: the club's league first, then the ones that limit the squad,
/// then the others as they were.
fn in_order(of_kind: &mut [&CompetitionRules], league: Option<u32>) {
    of_kind.sort_by_key(|rules| {
        let limits = rules.squad_list.is_some_and(|list| list.most.is_some());
        (Some(rules.competition.uid) != league, !limits)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_takes_as_many_as_the_rule_says() {
        let mut rules = CompetitionRules::test(11, "Premier League");
        assert_eq!(most_on(&rules), None);
        rules.squad_list = Some(ListKind { kind: 8, most: Some(25) });
        assert_eq!(most_on(&rules), Some(25));
        // As changed in the Competitions tab, beside one for some clubs only.
        let mut for_some = SquadRule::test(9, SQUAD_SIZE, 47);
        for_some.condition = Some("wu23".to_owned());
        rules.current = vec![for_some, SquadRule::test(9, SQUAD_SIZE, 28)];
        assert_eq!(most_on(&rules), Some(28));
        rules.current = vec![SquadRule::test(9, SQUAD_SIZE, i32::from(NO_LIMIT))];
        assert_eq!(most_on(&rules), None);
    }

    #[test]
    fn the_clubs_league_comes_first_then_what_limits_the_squad() {
        let rules = |uid: u32, most: Option<u8>| {
            let mut rules = CompetitionRules::test(uid, &format!("Competition {uid}"));
            rules.squad_list = Some(ListKind { kind: 8, most });
            rules
        };
        let (cup, shield, league) = (rules(1, None), rules(2, Some(25)), rules(3, None));
        let mut of_kind = vec![&cup, &shield, &league];
        in_order(&mut of_kind, Some(3));
        assert_eq!(of_kind.iter().map(|rules| rules.competition.uid).collect::<Vec<_>>(), [3, 2, 1]);
    }

    /// A player's registrations, in a list of relations laid out in memory of the test's own as the game lays it out
    /// (see `Session::over`): Windows only.
    #[cfg(windows)]
    #[test]
    fn a_player_is_put_on_a_list_and_taken_off_it() {
        use crate::session::Blocks;
        use fmlibre_mem::Process;

        let memory = Blocks::new(8);
        let layout = crate::layout_for(27).expect("FM27 layout");
        let process = Process::open_read_write(std::process::id()).expect("the test opens its own process");
        let session = Session::over(process, layout);
        let (p, c, t, size) =
            (&session.layout.player, &session.layout.club, &session.layout.team, session.layout.relation.size);

        // A club with two teams, and a player of the second one, who is tied to a nation already.
        let (club, teams, senior, reserves) = (memory.at(0), memory.at(1), memory.at(2), memory.at(3));
        session.put(club + c.uid, &7u32.to_le_bytes());
        for (at, value) in [(0, teams), (8, teams + 16), (16, teams + 16)] {
            session.put_pointer(club + c.teams + at, value);
        }
        session.put_pointer(teams, senior);
        session.put_pointer(teams + 8, reserves);
        session.put_pointer(senior + t.club, club);
        session.put_pointer(reserves + t.club, club);
        let (object, header, list) = (memory.at(4), memory.at(5), memory.at(6));
        session.put(object + p.at(p.uid, 0), &11u32.to_le_bytes());
        session.put_pointer(object + p.at(p.team, 0), reserves);
        session.put_pointer(object + p.at(p.relations, 0), header);
        for (at, value) in [(0, list), (8, list + size), (16, list + 4 * size)] {
            session.put_pointer(header + at, value);
        }
        let nationality = vec![0x55; size as usize];
        session.put(list, &nationality);
        let club = ClubSummary { address: club, uid: 7, ..ClubSummary::test(7, "Göztepe") };
        let player = PlayerSummary { address: object, ..PlayerSummary::test(11, "A player") };
        let on = || {
            let entries = session.registrations(&player).expect("his list");
            entries.iter().map(|entry| (entry.index, entry.team, entry.kind)).collect::<Vec<_>>()
        };
        let plan =
            |team: usize, kind: u8, registered: bool| session.plan_registration(&player, &club, team, kind, registered);
        // The writes themselves: the checks of the game's health are for a game, and this is none.
        let write = |plan: Option<RegistrationPlan>| {
            session.write_patches(&plan.expect("something to do").change.patches).expect("written");
        };

        assert!(on().is_empty());
        assert!(plan(0, 8, false).expect("a plan").is_none(), "he is on no list");
        // The senior team's league list, though he plays for the reserves; then its continental one.
        write(plan(0, 8, true).expect("a plan"));
        assert_eq!(on(), [(1, senior, 8)]);
        assert!(plan(0, 8, true).expect("a plan").is_none(), "he is on it already");
        write(plan(0, 0, true).expect("a plan"));
        assert_eq!(on(), [(1, senior, 8), (2, senior, 0)]);
        // Off the first one: the other moves up, and his nationality stays as it was.
        write(plan(0, 8, false).expect("a plan"));
        assert_eq!(on(), [(1, senior, 0)]);
        assert_eq!(session.process.read_bytes(list, size as usize).expect("his nationality"), nationality);

        // Once he plays for another club he can be taken off, not put on.
        session.put_pointer(object + p.at(p.team, 0), memory.at(7));
        assert!(matches!(plan(0, 8, true), Err(MoveError::NotInTeam)));
        assert!(plan(0, 0, false).expect("a plan").is_some());
        assert!(matches!(plan(2, 8, true), Err(MoveError::NoTeam { index: 2 })));
        std::hint::black_box(&memory);
    }
}
