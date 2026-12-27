//! Who a club's teams have registered for the competitions they play in, how a player would count in one, his work
//! permit, and the days a division's clubs trade on (see `fmlibre_core`'s `registration.rs`, `work_permit.rs` and
//! `windows.rs`): what the window shows of them, and changing them.

use std::collections::BTreeSet;

use fmlibre_core::{
    Change, ClubSummary, CompetitionRules, Eligibility, Entity, Fixtures, FmDate, ListTeam, MoveError, PermitSet,
    PermitState, PlayerSummary, RegistrationSet, RuleError, RuleReadError, RuleUnavailable, SquadList, TransferWindow,
    WindowChange, WindowKind,
};
use serde::{Deserialize, Serialize};
use tauri::{Manager, State};

use crate::{
    AppState, Connection, Failure, LoggedChange, MassFailure, MassReport, TieChange, TieEnd, Undo, data_changed,
    not_connected, not_found, read_fixtures_beside,
};

/// The most players one call registers or takes off a list.
const MOST_REGISTERED: usize = 100;

/// The list a change to a player's registration put him on or took him off: his club and the competitions it is for.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RegistrationNote {
    club: String,
    competitions: Vec<String>,
}

/// The transfer window a change gave other days, and its days before and after.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WindowNote {
    /// Whether it is one in which clubs may only take players without a club.
    free_agents: bool,
    from: WindowDays,
    to: WindowDays,
    /// Whether the seasons to come have the days too.
    later: bool,
    nation: Option<String>,
}

/// The first and the last day of a window, as numbers (20280701); none where the game counted them another way.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct WindowDays {
    opens: Option<i64>,
    closes: Option<i64>,
}

/// The lists of a club's teams with the players who can be on them, or why the app shows none on this version of the
/// game.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SquadListsRead {
    unavailable: Option<RuleUnavailable>,
    club: String,
    teams: Vec<ListTeam>,
    players: Vec<Registrable>,
    lists: Vec<SquadList>,
}

/// A player who can be registered: his list row, and the team he plays for.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Registrable {
    #[serde(flatten)]
    player: PlayerSummary,
    team: usize,
    on_loan: bool,
    /// Whether he may not play for want of a work permit.
    lacks_permit: bool,
}

/// A player to register, or to take off a list.
#[derive(Debug, Clone, Copy, Deserialize)]
pub(crate) struct RegistrationInput {
    uid: u32,
    registered: bool,
}

/// A division's transfer windows, or why the app shows none on this version of the game.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WindowsRead {
    unavailable: Option<RuleUnavailable>,
    windows: Vec<WindowView>,
}

/// A window as the app shows it: with the days between which its own may lie.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WindowView {
    #[serde(flatten)]
    window: TransferWindow,
    first: FmDate,
    last: FmDate,
}

/// What `set_transfer_window` answers: the change it logged, and the division's windows now.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WindowSet {
    change: LoggedChange,
    windows: Vec<WindowView>,
}

/// Reads the competitions' squad rules beside the connection, unless this season's are read already. Why there are
/// none, when they cannot be read.
fn read_rules_beside(state: &AppState) -> Result<Option<RuleUnavailable>, Failure> {
    state.read_beside(
        |connection| connection.wants_rules().then_some(()),
        |session, ()| session.checked_squad_rules().ok(),
        |connection, found| connection.rules = Some(found),
    );
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    if connection.rules.is_none() {
        match connection.session.checked_squad_rules() {
            Ok(found) => connection.rules = Some(found),
            Err(RuleReadError::Unavailable(reason)) => return Ok(Some(reason)),
            Err(RuleReadError::Memory(err)) => return Err(err.into()),
        }
    }
    Ok(None)
}

impl Connection {
    /// The lists the teams of the club `club` register their squads on. A list is told by the matches its team has to
    /// play: where those cannot be read, by the club's league and by its players' registrations.
    fn squad_lists(&self, club: u32) -> Result<SquadListsRead, Failure> {
        let summary = self.clubs.get(club).ok_or_else(|| not_found(Entity::Club, club))?;
        let none = Fixtures::default();
        let fixtures = self.fixtures.as_ref().and_then(|(_, fixtures)| fixtures.as_ref()).unwrap_or(&none);
        let rules = self.rules.as_deref().unwrap_or_default();
        let found = self.session.squad_lists(summary, rules, fixtures, &self.players)?;
        let players = found.players.iter().filter_map(|eligible| {
            let player = self.players.get(eligible.uid)?.clone();
            let permit = summary.nation_uid.and_then(|nation| self.session.permit_state(&player, nation));
            Some(Registrable {
                player,
                team: eligible.team,
                on_loan: eligible.on_loan,
                lacks_permit: permit == Some(PermitState::Lacks),
            })
        });
        Ok(SquadListsRead {
            unavailable: None,
            club: summary.name.clone(),
            teams: found.teams,
            players: players.collect(),
            lists: found.lists,
        })
    }

    /// Puts the player `uid` on the list `kind` of the team at `team` in the list of the club `club`, or takes him off it,
    /// and logs it as a change of his `registration`, with the list's competitions; none when he was as wanted already.
    fn register(
        &mut self,
        change: RegistrationInput,
        club: u32,
        team: usize,
        kind: u8,
        competitions: &[String],
        batch: Option<u32>,
    ) -> Result<Option<LoggedChange>, Failure> {
        let RegistrationInput { uid, registered } = change;
        let Some(done) = self.set_registered(uid, club, team, kind, registered)? else {
            return Ok(None);
        };
        let club = self.clubs.get(club).map(|club| club.name.clone()).unwrap_or_default();
        let note = RegistrationNote { club, competitions: competitions.to_vec() };
        let change = Change {
            entity: Entity::Player,
            uid,
            field: "registration".to_owned(),
            old: i64::from(!registered),
            new: i64::from(registered),
        };
        let entry = self.entry(change, self.player_name(uid), batch);
        let undo = Some(Undo::Registration(done));
        Ok(Some(self.push_log(LoggedChange { registration: Some(note), undo, ..entry })))
    }

    /// Puts the player `uid` on a list of the club `club`, or takes him off it; none when he was as wanted already.
    fn set_registered(
        &self,
        uid: u32,
        club: u32,
        team: usize,
        kind: u8,
        registered: bool,
    ) -> Result<Option<RegistrationSet>, Failure> {
        let player = self.players.get(uid).ok_or_else(|| not_found(Entity::Player, uid))?;
        let club = self.clubs.get(club).ok_or_else(|| not_found(Entity::Club, club))?;
        match self.session.register(player, club, team, kind, registered) {
            // The other uses of this refusal are about a captain.
            Err(MoveError::NotInTeam) => {
                Err(Failure::new("registration.notHere", "He does not play for this club any more."))
            }
            done => Ok(done?),
        }
    }

    /// Takes back a registration: the player is put on the list again, or taken off it, as long as he is as it left him.
    pub(crate) fn undo_registration(&self, done: &RegistrationSet) -> Result<(), Failure> {
        let put_back = self.set_registered(done.player, done.club, done.team, done.kind, !done.registered)?;
        put_back.map(|_| ()).ok_or_else(data_changed)
    }

    /// The club `player` plays for now, as the game has it: he may have moved since the lists were read.
    fn club_now(&self, player: &PlayerSummary) -> Option<&ClubSummary> {
        self.clubs.get(self.session.plays_for(player)?)
    }

    /// Whether `player` needs a work permit where he plays, and has one; none where he has no club, or the editor cannot
    /// tell.
    pub(crate) fn permit_state(&self, player: &PlayerSummary) -> Option<PermitState> {
        self.session.permit_state(player, self.club_now(player)?.nation_uid?)
    }

    /// Logs a work permit given to a player, as a change of his `permit` from 0 to the UID of the nation it is for, with
    /// its name kept as a tie's is.
    fn log_permit(&mut self, done: PermitSet, nation: String) -> LoggedChange {
        let change = Change {
            entity: Entity::Player,
            uid: done.player(),
            field: "permit".to_owned(),
            old: 0,
            new: i64::from(done.nation()),
        };
        let tie = TieChange { from: None, to: Some(TieEnd { name: nation, rule: None }) };
        let entry = self.entry(change, self.player_name(done.player()), None);
        self.push_log(LoggedChange { tie: Some(tie), undo: Some(Undo::Permit(done)), ..entry })
    }

    /// The transfer windows of the division `uid`, as they are now.
    fn windows_of(&self, rules: &CompetitionRules) -> Vec<WindowView> {
        let windows = self.session.transfer_windows(rules).into_iter();
        windows
            .map(|window| {
                let (first, last) = window.bounds();
                WindowView { window, first, last }
            })
            .collect()
    }

    /// Logs a transfer window given other days, as a change of the competition's field `window` from the day it opened to
    /// the day it opens (0 where the game counted it another way), with its days.
    fn log_window(&mut self, rules: &CompetitionRules, done: WindowChange) -> LoggedChange {
        let number = |day: Option<FmDate>| day.map(FmDate::to_number);
        let note = WindowNote {
            free_agents: done.kind == WindowKind::FreeAgents,
            from: WindowDays { opens: number(done.opened), closes: number(done.closed) },
            to: WindowDays { opens: Some(done.opens.to_number()), closes: Some(done.closes.to_number()) },
            later: done.later,
            nation: rules.competition.nation.clone(),
        };
        let change = Change {
            entity: Entity::Competition,
            uid: done.competition,
            field: "window".to_owned(),
            old: number(done.opened).unwrap_or(0),
            new: done.opens.to_number(),
        };
        let entry = self.entry(change, rules.competition.name.clone(), None);
        self.push_log(LoggedChange { window: Some(note), undo: Some(Undo::Window(done)), ..entry })
    }

    /// The competition `uid` with its squad rules, as read last.
    fn known_rules(&self, uid: u32) -> Result<CompetitionRules, Failure> {
        self.rules_of(uid).cloned().ok_or_else(|| {
            Failure::new("rule.notRead", "The competition's squad rules have not been read: read them again.")
        })
    }
}

/// The lists the teams of the club `club` register their squads on, with the players who can be on them. The first time,
/// the competitions' squad rules and the game's matches are read for it, which takes a few seconds: beside the
/// connection. Only reads.
#[tauri::command]
pub(crate) async fn squad_lists(app: tauri::AppHandle, club: u32) -> Result<SquadListsRead, Failure> {
    tauri::async_runtime::spawn_blocking(move || -> Result<SquadListsRead, Failure> {
        let state = app.state::<AppState>();
        if let Some(reason) = read_rules_beside(&state)? {
            let club = String::new();
            let (teams, players, lists) = (Vec::new(), Vec::new(), Vec::new());
            return Ok(SquadListsRead { unavailable: Some(reason), club, teams, players, lists });
        }
        read_fixtures_beside(&state);
        let guard = state.lock()?;
        guard.as_ref().ok_or_else(not_connected)?.squad_lists(club)
    })
    .await?
}

/// Puts players of the club `club` on the list `kind` of its team at `team`, or takes them off it, as one batch: whether or
/// not the competition takes registrations today, and however many it takes. Those as wanted already are left out, and
/// those who cannot be are named.
#[tauri::command(async)]
pub(crate) fn register_players(
    state: State<'_, AppState>,
    club: u32,
    team: usize,
    kind: u8,
    changes: Vec<RegistrationInput>,
) -> Result<MassReport, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    if changes.len() > MOST_REGISTERED {
        let message = format!("At most {MOST_REGISTERED} players at a time.");
        return Err(Failure::new("registration.tooMany", message).with("most", MOST_REGISTERED));
    }
    let lists = connection.squad_lists(club)?.lists;
    let list = lists.iter().find(|list| (list.team, list.list.kind) == (team, kind)).ok_or_else(data_changed)?;
    let competitions: Vec<String> = list.competitions.iter().map(|competition| competition.name.clone()).collect();
    let batch = connection.fresh_id();
    let mut report = MassReport { batch, applied: 0, failed: Vec::new() };
    let mut seen = BTreeSet::new();
    for change in changes.into_iter().filter(|change| seen.insert(change.uid)) {
        match connection.register(change, club, team, kind, &competitions, Some(batch)) {
            Ok(Some(_)) => report.applied += 1,
            Ok(None) => {}
            Err(error) => report.failed.push(MassFailure {
                uid: change.uid,
                name: connection.player_name(change.uid),
                field: "registration".to_owned(),
                error,
            }),
        }
    }
    Ok(report)
}

/// How the player `uid` would count in the competition `competition`: whether he is foreign to it, and which of its limits
/// count him. Only reads; the first time, the competitions' squad rules too.
#[tauri::command]
pub(crate) async fn player_eligibility(
    app: tauri::AppHandle,
    uid: u32,
    competition: u32,
) -> Result<Eligibility, Failure> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Eligibility, Failure> {
        let state = app.state::<AppState>();
        if let Some(reason) = read_rules_beside(&state)? {
            return Err(Failure::new("rule.notRead", reason.to_string()));
        }
        let guard = state.lock()?;
        let connection = guard.as_ref().ok_or_else(not_connected)?;
        let player = connection.players.get(uid).ok_or_else(|| not_found(Entity::Player, uid))?;
        let club = connection.club_now(player);
        Ok(connection.session.eligibility(player, club, &connection.known_rules(competition)?))
    })
    .await?
}

/// Gives the player `uid` the work permit he needs to play for his club, as the game does when it makes a transfer.
/// Refused when he needs none, or has one by now. Logged and undone like any change.
#[tauri::command(async)]
pub(crate) fn give_work_permit(state: State<'_, AppState>, uid: u32) -> Result<LoggedChange, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    let player = connection.players.get(uid).ok_or_else(|| not_found(Entity::Player, uid))?;
    let club = connection.club_now(player).ok_or_else(data_changed)?;
    let nation = club.nation.clone().unwrap_or_default();
    let done = connection.session.give_permit(player, club)?.ok_or_else(data_changed)?;
    Ok(connection.log_permit(done, nation))
}

/// The days the clubs of the division `competition` trade on. Only reads; the first time, the competitions' squad rules
/// too.
#[tauri::command]
pub(crate) async fn transfer_windows(app: tauri::AppHandle, competition: u32) -> Result<WindowsRead, Failure> {
    tauri::async_runtime::spawn_blocking(move || -> Result<WindowsRead, Failure> {
        let state = app.state::<AppState>();
        if let Some(reason) = read_rules_beside(&state)? {
            return Ok(WindowsRead { unavailable: Some(reason), windows: Vec::new() });
        }
        let guard = state.lock()?;
        let connection = guard.as_ref().ok_or_else(not_connected)?;
        let rules = connection.known_rules(competition)?;
        Ok(WindowsRead { unavailable: None, windows: connection.windows_of(&rules) })
    })
    .await?
}

/// Gives the transfer window `index` of the division `competition` the days `opens` and `closes` (numbers as 20280701)
/// this season, and with `later` in the seasons to come. `from` is the day it opened on as the window showed it: refused
/// when the game has another one since. The change is logged, and Undo in Changes puts it back.
#[tauri::command(async)]
pub(crate) fn set_transfer_window(
    state: State<'_, AppState>,
    competition: u32,
    index: usize,
    from: Option<i64>,
    opens: i64,
    closes: i64,
    later: bool,
) -> Result<WindowSet, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    if let Some(lock) = connection.session.structure_lock() {
        return Err(MoveError::Locked(lock).into());
    }
    let rules = connection.known_rules(competition)?;
    let windows = connection.session.transfer_windows(&rules);
    let window = windows.iter().find(|window| window.index == index).ok_or_else(data_changed)?;
    if window.opens.map(FmDate::to_number) != from {
        return Err(data_changed());
    }
    let (first, last) = window.bounds();
    let day = |number: i64| FmDate::from_number(number).ok_or(RuleError::WindowDays { first, last });
    let done = connection.session.plan_window_change(&rules, window, day(opens)?, day(closes)?, later)?;
    connection.session.apply_window_change(&done)?;
    let change = connection.log_window(&rules, done);
    Ok(WindowSet { change, windows: connection.windows_of(&rules) })
}
