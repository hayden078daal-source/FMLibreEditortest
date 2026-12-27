//! Whom a player or a member of staff likes and dislikes, what he speaks, whether he plays for his country, and the
//! promises between him and his manager (see `fmlibre_core`'s `people.rs`): what the window changes of them.

use fmlibre_core::{
    BondKind, BondSet, BondTo, Change, Entity, FmDate, InternationalSet, Language, LanguageSet, ManagerBond,
    PersonDetails, PromiseEdit, PromiseSet, PromiseState, StaffSummary, Target,
};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::{AppState, Connection, Failure, LoggedChange, Undo, not_connected};

/// What a change to what someone likes, speaks or was promised is about.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PersonNote {
    /// The club, the other person, the language or the nation, by name; the competition of a promise about one.
    name: Option<String>,
    /// Why he likes the club or the person since the change, by the game's code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reason: Option<u8>,
    /// What the promise is about (see `fmlibre_core::Promise`); "women" for what someone knows of a nation's women's
    /// football.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    about: Option<String>,
}

impl PersonNote {
    fn named(name: Option<String>) -> Self {
        Self { name, reason: None, about: None }
    }

    /// The nation `name`, for its women's football or its men's.
    pub(crate) fn nation(name: String, women: bool) -> Self {
        Self { about: women.then(|| "women".to_owned()), ..Self::named(Some(name)) }
    }
}

/// Whom or what someone is to feel some way about: by UID, or one he has a tie to already, by its id.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum BondEnd {
    Club(u32),
    Player(u32),
    Staff(u32),
    Held(u64),
}

/// What is to become of a promise: another last day, as a number (20280630), kept, or taken away.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum PromiseInput {
    Until(i64),
    Keep,
    Remove,
}

impl Connection {
    /// Fills in how the person `uid` feels about each human manager of the save but himself. One user can run two clubs
    /// under the same name; then the club tells the two apart.
    pub(crate) fn name_managers(&self, uid: u32, person: Option<&mut PersonDetails>) {
        let Some(person) = person else { return };
        let humans: Vec<_> = self.staff.iter().filter(|member| member.is_human && member.uid != uid).collect();
        let name = |member: &StaffSummary| {
            let shared = humans.iter().filter(|other| other.name == member.name).count() > 1;
            match &member.club {
                Some(club) if shared => format!("{} ({club})", member.name),
                _ => member.name.clone(),
            }
        };
        let bond = |member: &&StaffSummary| ManagerBond {
            uid: member.uid,
            name: name(member),
            strength: person.feels_about(member.uid),
        };
        person.managers = humans.iter().map(bond).collect();
    }

    /// Logs a change of what the game keeps of `person`, of his `field` from `old` to `new`, with what it is about, in
    /// `batch` when it is one of several made at once.
    pub(crate) fn log_person(
        &mut self,
        person: &Target,
        field: &str,
        (old, new): (i64, i64),
        note: Option<PersonNote>,
        batch: Option<u32>,
        undo: Undo,
    ) -> LoggedChange {
        let change = Change { entity: person.entity, uid: person.uid, field: field.to_owned(), old, new };
        let name = match person.entity {
            Entity::Player => self.player_name(person.uid),
            _ => self.staff_name(person.uid),
        };
        let entry = self.entry(change, name, batch);
        self.push_log(LoggedChange { person: note, undo: Some(undo), ..entry })
    }

    /// Logs how someone feels about a club or a person, as a change of his `bond.club` or `bond.person` from one strength
    /// to the other (0 for neither good nor bad).
    fn log_bond(&mut self, done: BondSet) -> LoggedChange {
        let strength = |bond: &Option<fmlibre_core::Bond>| bond.as_ref().map_or(0, |bond| i64::from(bond.strength));
        let change = (strength(&done.before), strength(&done.after));
        let bond = done.after.as_ref().or(done.before.as_ref());
        let field = match bond.map(|bond| bond.kind) {
            Some(BondKind::Club) => "bond.club",
            _ => "bond.person",
        };
        let name = bond.map(|bond| bond.name.clone().unwrap_or_else(|| bond.uid.to_string()));
        let reason = done.after.as_ref().map(|bond| bond.reason).filter(|&reason| reason > 0);
        let note = PersonNote { reason, ..PersonNote::named(name) };
        let person = done.person;
        self.log_person(&person, field, change, Some(note), None, Undo::Bond(done))
    }

    /// Logs how well someone speaks a language, as a change of his `language` from one level to the other (0 for not at
    /// all).
    fn log_language(&mut self, done: LanguageSet) -> LoggedChange {
        let level = |level: Option<u8>| i64::from(level.unwrap_or(0));
        let change = (level(done.before), level(done.after));
        let (person, note) = (done.person, PersonNote::named(Some(done.language.name.clone())));
        self.log_person(&person, "language", change, Some(note), None, Undo::Language(done))
    }

    /// Logs whether someone has retired from international football, as a change of his `international.retired`.
    fn log_international(&mut self, done: InternationalSet) -> LoggedChange {
        let (person, retired) = (done.person, i64::from(done.retired));
        let undo = Undo::International(done);
        self.log_person(&person, "international.retired", (1 - retired, retired), None, None, undo)
    }

    /// Logs a promise given another last day, as a change of `promise.until` from one day to the other; one now kept, of
    /// `promise.kept` from 0, or 2 for one that was broken, to 1; or one taken away, of `promise.held` from 1, 2 where it
    /// was kept or 3 where it was broken, to 0.
    fn log_promise(&mut self, done: PromiseSet) -> LoggedChange {
        let day = |day: Option<FmDate>| day.map_or(0, FmDate::to_number);
        let was = match done.before.state {
            PromiseState::Open => 0,
            PromiseState::Kept => 1,
            PromiseState::Broken => 2,
        };
        let (field, change) = match &done.after {
            None => ("promise.held", (was + 1, 0)),
            Some((_, PromiseState::Kept)) if done.before.state != PromiseState::Kept => ("promise.kept", (was, 1)),
            Some((until, _)) => ("promise.until", (day(done.before.until), day(*until))),
        };
        let about = Some(done.before.about.to_owned());
        let note = PersonNote { about, ..PersonNote::named(done.before.competition.clone()) };
        let person = done.person;
        self.log_person(&person, field, change, Some(note), None, Undo::Promise(done))
    }
}

/// The languages people speak, by name, in the game's own language. Only reads.
#[tauri::command(async)]
pub(crate) fn list_languages(state: State<'_, AppState>) -> Result<Vec<Language>, Failure> {
    let guard = state.lock()?;
    Ok(guard.as_ref().ok_or_else(not_connected)?.session.languages())
}

/// Sets how the player or member of staff `uid` feels about a club or a person: `strength` from 1 to 100 for one he
/// likes, with why, by the game's code, below 0 for one he does not, and 0 for neither, which takes the tie away. Logged
/// and undone like any change.
#[tauri::command(async)]
pub(crate) fn set_bond(
    state: State<'_, AppState>,
    entity: Entity,
    uid: u32,
    to: BondEnd,
    strength: i16,
    reason: u8,
) -> Result<LoggedChange, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    let (person, _) = connection.target(entity, uid)?;
    let bond = (strength != 0).then_some((strength, reason));
    let done = match to {
        BondEnd::Held(id) => connection.session.change_bond(&person, id, bond)?,
        BondEnd::Club(club) => {
            let club = connection.clubs.get(club).ok_or_else(|| crate::not_found(Entity::Club, club))?;
            connection.session.set_bond(&person, BondTo::Club(club), bond)?
        }
        BondEnd::Player(other) => {
            let (other, _) = connection.target(Entity::Player, other)?;
            connection.session.set_bond(&person, BondTo::Person(&other), bond)?
        }
        BondEnd::Staff(other) => {
            let (other, _) = connection.target(Entity::Staff, other)?;
            connection.session.set_bond(&person, BondTo::Person(&other), bond)?
        }
    };
    Ok(connection.log_bond(done))
}

/// Has the player or member of staff `uid` speak the language `language` (by its id) as well as `level` says, 1 to 10,
/// or not at all. Logged and undone like any change.
#[tauri::command(async)]
pub(crate) fn set_language(
    state: State<'_, AppState>,
    entity: Entity,
    uid: u32,
    language: u8,
    level: Option<u8>,
) -> Result<LoggedChange, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    let (person, _) = connection.target(entity, uid)?;
    let done = connection.session.set_language(&person, language, level)?;
    Ok(connection.log_language(done))
}

/// Has the player `uid` retire from international football, or play for his country again. Logged and undone like any
/// change.
#[tauri::command(async)]
pub(crate) fn set_international_retirement(
    state: State<'_, AppState>,
    uid: u32,
    retired: bool,
) -> Result<LoggedChange, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    let (person, _) = connection.target(Entity::Player, uid)?;
    let done = connection.session.set_international_retirement(&person, retired)?;
    Ok(connection.log_international(done))
}

/// Gives the promise `id` the player or member of staff `uid` gave or was given another last day, has it count as kept,
/// or takes it away. Logged and undone like any change.
#[tauri::command(async)]
pub(crate) fn change_promise(
    state: State<'_, AppState>,
    entity: Entity,
    uid: u32,
    id: u64,
    edit: PromiseInput,
) -> Result<LoggedChange, Failure> {
    let mut guard = state.lock()?;
    let connection = guard.as_mut().ok_or_else(not_connected)?;
    let (person, _) = connection.target(entity, uid)?;
    let edit = match edit {
        PromiseInput::Until(day) => PromiseEdit::Until(
            FmDate::from_number(day)
                .ok_or_else(|| Failure::new("promise.noDay", "That is no day of the calendar.").with("day", day))?,
        ),
        PromiseInput::Keep => PromiseEdit::Keep,
        PromiseInput::Remove => PromiseEdit::Remove,
    };
    let done = connection.session.edit_promise(&person, id, edit)?;
    Ok(connection.log_promise(done))
}
