//! What a league's squad rules (see `rules.rs`) mean for one squad: how many of its players each limit on foreign,
//! non-EU or homegrown players counts, now and with a signing.
//!
//! The game has the counting in its code, not in the rules: a kind of rule is only a name (`foreign_over_24_players_
//! in_squad`). The editor counts the kinds it can tell a player's side of from what the game keeps of him: his
//! nationalities, the nations and clubs he was trained in, his age, whether he keeps goal. A rule of another kind, or
//! one under a condition the editor does not know, is left out rather than guessed at.
//!
//! Everything here only reads memory.

use serde::Serialize;

use crate::date::FmDate;
use crate::nation_terms::LeagueTerms;
use crate::players::PlayerSummary;
use crate::relations::{Relation, Tie};
use crate::rules::{CompetitionRules, SquadRule};
use crate::session::Session;

/// Türkiye, where a senior cap for another nation makes a player foreign whatever his second nationality.
const TURKIYE: u32 = 799;

/// The condition of a rule under which last season's players may be a year older.
const YEAR_OLDER: &str = "1yol";

/// The conditions of a rule that leave it in force for every club of its division: that one, and the one by which
/// players of Turkic nations who joined in 2023/24 count as domestic.
const HARMLESS: [&str; 2] = [YEAR_OLDER, "Tk24"];

/// How many days before a season's first match a player must have joined his club to be last season's.
const SETTLED: i64 = 91;

/// Where a limit counts players.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LimitScope {
    /// Those registered for the season.
    Squad,
    /// Those named for a match.
    MatchSquad,
    /// Those on the pitch.
    Eleven,
}

/// Whom a limit counts. To the game "over 24" is 24 or older and "under 23" younger than 23, on the day the
/// competition takes ages on (see [`AgeDays`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Whom {
    Foreign,
    ForeignOver(u16),
    /// Not foreign.
    Domestic,
    DomesticUnder(u16),
    Over(u16),
    Under(u16),
    NonEuropean,
    /// Not European, but for the players under this age. The game counts those of the Cotonou agreement's nations here.
    NonEuropeanFrom(u16),
    /// Trained where the rule says, at the ages it names; or not.
    Homegrown(Place, Training),
    NotHomegrown(Place, Training),
    /// Rated for goal, or not.
    Goalkeeper,
    DomesticGoalkeeper,
    Outfield,
}

impl Whom {
    /// Whether it asks how old a player is.
    fn by_age(self) -> bool {
        matches!(
            self,
            Whom::ForeignOver(_) | Whom::DomesticUnder(_) | Whom::Over(_) | Whom::Under(_) | Whom::NonEuropeanFrom(_)
        )
    }

    /// Whether it goes by a player's place on the pitch: told where a squad is registered, but no signing is planned
    /// against it.
    fn by_place(self) -> bool {
        matches!(self, Whom::Goalkeeper | Whom::DomesticGoalkeeper | Whom::Outfield)
    }

    /// Whether it goes by where a player is from or was trained: a signing is planned against those on a match squad
    /// and an eleven too, against the others only where they count the squad.
    fn by_origin(self) -> bool {
        !self.by_place() && !matches!(self, Whom::Domestic | Whom::DomesticUnder(_) | Whom::Over(_) | Whom::Under(_))
    }
}

/// Where a rule has a player trained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// In the league's nation.
    Nation,
    Club,
    Either,
}

/// The ages a rule has him trained at, and whether his time on loan counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Training {
    FromFifteen,
    FromFifteenButLoans,
    /// At any age before 21.
    Before21,
    Before21ButLoans,
}

impl Training {
    /// The codes of the ties to a nation or a club that meet it, which the game writes as it works them out (see
    /// docs/recon/fm27-nationality.md): of 1, "15-21", and 2, "0-21", a player has the first alone where he meets both.
    fn codes(self) -> &'static [u8] {
        match self {
            Training::FromFifteen => &[1],
            Training::FromFifteenButLoans => &[5],
            Training::Before21 => &[1, 2],
            Training::Before21ButLoans => &[5, 8],
        }
    }
}

/// The days a competition's rules go by where they ask how old a player is, this season's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct AgeDays {
    /// The day a player's age is taken on; none where the game gives none, and it is his age today.
    pub on: Option<FmDate>,
    /// Who joined his club by this day is last season's player to [`YEAR_OLDER`]; none where that is not known, and
    /// everyone is.
    pub settled_by: Option<FmDate>,
}

impl AgeDays {
    /// The days for a competition whose rules take ages before the day `ages`, and whose season's first match is on
    /// `first`. The game takes a player's age on the day before the one it keeps: 31 December for the Süper Lig's 1
    /// January.
    pub fn new(ages: Option<FmDate>, first: Option<FmDate>) -> Self {
        Self { on: ages.map(|day| day.plus_days(-1)), settled_by: first.map(|day| day.plus_days(-SETTLED)) }
    }
}

/// The rating for goal from which a player is a goalkeeper to the editor.
const GOALKEEPER_FROM: u8 = 15;

/// A limit of a league that the editor can count a squad against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SquadLimit {
    /// The kind of rule: the game's number and its name for it.
    pub kind: u16,
    pub name: String,
    pub scope: LimitScope,
    /// Whether the value is the most it allows, rather than the least it asks for.
    pub at_most: bool,
    pub value: i32,
    /// For one that goes by age: the day it takes a player's age on, where that is not today, and whether last season's
    /// players may be a year older.
    pub ages_on: Option<FmDate>,
    pub year_older: bool,
    #[serde(skip)]
    settled_by: Option<FmDate>,
    #[serde(skip)]
    whom: Whom,
}

/// The limits of the league a club's squad is registered in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SquadLimits {
    /// The nation whose league it is: whose players are not foreign.
    pub nation_uid: Option<u32>,
    pub limits: Vec<SquadLimit>,
}

/// What the rules count of a player: whether he is foreign or European to the league, and where he was trained.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Passport {
    pub foreign: bool,
    pub european: bool,
    /// The same without the nations of the Cotonou agreement (see `nation_terms.rs`).
    european_but_cotonou: bool,
    /// The homegrown rules he meets for the league's nation, and for the club (see `HOMEGROWN_RULES`).
    nation_rules: Vec<u8>,
    club_rules: Vec<u8>,
    /// How old he is today, the day he was born and the day he joined his club.
    age: Option<u16>,
    born: Option<FmDate>,
    joined: Option<FmDate>,
    goalkeeper: bool,
}

impl Passport {
    /// How old he is on `day`; today, where none is given.
    fn age_on(&self, day: Option<FmDate>) -> Option<u16> {
        match self.born.zip(day) {
            Some((born, day)) => Some(born.age_on(day).unwrap_or(0)),
            None => self.age,
        }
    }
}

/// A limit counted for a squad.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitCount {
    #[serde(flatten)]
    pub limit: SquadLimit,
    /// The UIDs of the club's players it counts: of all of the squad, or of the eleven for a limit on the eleven.
    pub members: Vec<u32>,
}

impl SquadLimit {
    /// The limit the rule `rule` sets, if the editor can count players against it; `ages` are the days its competition
    /// goes by.
    fn of(rule: &SquadRule, ages: AgeDays) -> Option<Self> {
        let condition = rule.condition.as_deref();
        let limit = Self::read(rule.kind, rule.name.as_deref()?, rule.at_most(), rule.value, condition)?;
        Some(limit.on(ages))
    }

    /// The limit with the days it goes by, for one that asks how old a player is.
    fn on(self, ages: AgeDays) -> Self {
        if self.whom.by_age() { Self { ages_on: ages.on, settled_by: ages.settled_by, ..self } } else { self }
    }

    fn read(kind: u16, name: &str, at_most: bool, value: i32, condition: Option<&str>) -> Option<Self> {
        if !(0..=99).contains(&value) || condition.is_some_and(|key| !HARMLESS.contains(&key)) {
            return None;
        }
        let (whom, scope) = whom_and_scope(name)?;
        let year_older = whom.by_age() && condition == Some(YEAR_OLDER);
        let name = name.to_owned();
        Some(SquadLimit { kind, name, scope, at_most, value, ages_on: None, year_older, settled_by: None, whom })
    }

    /// Whether the limit counts the player.
    pub fn counts(&self, passport: &Passport) -> bool {
        let homegrown = |place: Place, training: Training| {
            let met = |rules: &[u8]| rules.iter().any(|rule| training.codes().contains(rule));
            (place != Place::Club && met(&passport.nation_rules))
                || (place != Place::Nation && met(&passport.club_rules))
        };
        let settled = self.settled_by.is_none_or(|by| passport.joined.is_none_or(|joined| joined <= by));
        let years = u16::from(self.year_older && settled);
        let age = passport.age_on(self.ages_on);
        let over = |limit: u16| age.is_none_or(|his| his >= limit + years);
        let under = |limit: u16| age.is_some_and(|his| his < limit + years);
        match self.whom {
            Whom::Foreign => passport.foreign,
            Whom::ForeignOver(limit) => passport.foreign && over(limit),
            Whom::Domestic => !passport.foreign,
            Whom::DomesticUnder(limit) => !passport.foreign && under(limit),
            Whom::Over(limit) => over(limit),
            Whom::Under(limit) => under(limit),
            Whom::NonEuropean => !passport.european,
            Whom::NonEuropeanFrom(limit) => !passport.european_but_cotonou && over(limit),
            Whom::Homegrown(place, training) => homegrown(place, training),
            Whom::NotHomegrown(place, training) => !homegrown(place, training),
            Whom::Goalkeeper => passport.goalkeeper,
            Whom::DomesticGoalkeeper => passport.goalkeeper && !passport.foreign,
            Whom::Outfield => !passport.goalkeeper,
        }
    }
}

/// What the game's name for a kind of rule says it counts, and where; none for one the editor does not count.
fn whom_and_scope(name: &str) -> Option<(Whom, LimitScope)> {
    const ENDINGS: [(&str, LimitScope); 5] = [
        ("_in_match_squad", LimitScope::MatchSquad),
        ("_in_starting_11", LimitScope::Eleven),
        ("_in_playing_11", LimitScope::Eleven),
        ("_in_11", LimitScope::Eleven),
        ("_in_squad", LimitScope::Squad),
    ];
    let (base, scope) = ENDINGS
        .iter()
        .find_map(|&(ending, scope)| name.strip_suffix(ending).map(|base| (base, scope)))
        .unwrap_or((name, LimitScope::Squad));
    let whom = match base {
        "all_foreign_players" | "international_players" => Whom::Foreign,
        "non_eec_players" => Whom::NonEuropean,
        "non_eec_players_except_u23" => Whom::NonEuropeanFrom(23),
        "same_nation_players" => Whom::Domestic,
        "homegrown_players_from_club_or_nation" => Whom::Homegrown(Place::Either, Training::Before21),
        "goalkeepers" => Whom::Goalkeeper,
        "domestic_goalkeepers" => Whom::DomesticGoalkeeper,
        "outfield_players" => Whom::Outfield,
        _ => {
            let aged = |before: &str, after: &str| base.strip_prefix(before)?.strip_suffix(after)?.parse::<u16>().ok();
            if let Some(age) = aged("foreign_over_", "_players") {
                Whom::ForeignOver(age)
            } else if let Some(age) = aged("under_", "_national_players") {
                Whom::DomesticUnder(age)
            } else if let Some(age) = aged("over_", "_players") {
                Whom::Over(age)
            } else if let Some(age) = aged("under_", "_players") {
                Whom::Under(age)
            } else if let Some((training, place)) = base.strip_prefix("homegrown_players_").and_then(trained) {
                Whom::Homegrown(place, training)
            } else {
                let (training, place) = base.strip_prefix("non_homegrown_players_").and_then(trained)?;
                Whom::NotHomegrown(place, training)
            }
        }
    };
    Some((whom, scope))
}

/// The ages a homegrown rule has a player trained at, and where, from the rest of its name: "15_21_from_nation".
fn trained(rest: &str) -> Option<(Training, Place)> {
    let (ages, at) = rest.split_once("_from_")?;
    let training = match ages {
        "15_21" => Training::FromFifteen,
        "15_21_ignore_loans" => Training::FromFifteenButLoans,
        "0_21" => Training::Before21,
        "0_21_ignore_loans" => Training::Before21ButLoans,
        _ => return None,
    };
    let place = match at {
        "nation" => Place::Nation,
        "club" => Place::Club,
        "club_or_nation" => Place::Either,
        _ => return None,
    };
    Some((training, place))
}

impl SquadLimits {
    /// The limits of the league whose rules these are that a signing is planned against, this season's.
    pub fn of(rules: &CompetitionRules) -> Self {
        let all = Self::all_of(rules);
        let planned =
            |limit: &SquadLimit| limit.whom.by_origin() || (limit.scope == LimitScope::Squad && !limit.whom.by_place());
        SquadLimits { limits: all.limits.into_iter().filter(planned).collect(), ..all }
    }

    /// What the competition whose rules these are asks of a squad as it is registered, this season's: its limits on the
    /// squad.
    pub fn of_list(rules: &CompetitionRules) -> Self {
        let all = Self::all_of(rules);
        let limits = all.limits.into_iter().filter(|limit| limit.scope == LimitScope::Squad).collect();
        SquadLimits { limits, ..all }
    }

    /// Its limits on a squad, a match squad and an eleven.
    pub(crate) fn all_of(rules: &CompetitionRules) -> Self {
        let limits = in_order(rules.current.iter().filter_map(|rule| SquadLimit::of(rule, rules.ages)));
        SquadLimits { nation_uid: rules.competition.nation_uid, limits }
    }

    /// The squad's players, with their passports, counted against each limit; `eleven` the UIDs of those of them who
    /// start.
    pub fn count(&self, squad: &[(u32, Passport)], eleven: &[u32]) -> Vec<LimitCount> {
        self.limits
            .iter()
            .map(|limit| LimitCount {
                limit: limit.clone(),
                members: squad
                    .iter()
                    .filter(|(uid, passport)| {
                        (limit.scope != LimitScope::Eleven || eleven.contains(uid)) && limit.counts(passport)
                    })
                    .map(|&(uid, _)| uid)
                    .collect(),
            })
            .collect()
    }
}

/// Limits as they bind: of a kind there twice the stricter one, and those on the squad before those on a match, the
/// most a squad may have before the least it must.
fn in_order(read: impl Iterator<Item = SquadLimit>) -> Vec<SquadLimit> {
    let mut limits: Vec<SquadLimit> = Vec::new();
    for limit in read {
        match limits.iter_mut().find(|known| known.kind == limit.kind && known.at_most == limit.at_most) {
            Some(known) => {
                let stricter = if limit.at_most { limit.value < known.value } else { limit.value > known.value };
                if stricter {
                    *known = limit;
                }
            }
            None => limits.push(limit),
        }
    }
    limits.sort_by_key(|limit| (limit.scope as u8, !limit.at_most));
    limits
}

impl Session {
    /// What squad rules count of `player` in a league of the nation `nation` for the club `club`: his nationalities,
    /// the second ones among them, by what the nation's leagues take them for (see [`Session::league_terms`]), and his
    /// trainings, read from his relations. A nation he needs no permit in counts as a nationality does. In Türkiye the
    /// others do not count for one with a senior cap: he is tied to the nation he plays for.
    pub fn passport(&self, player: &PlayerSummary, nation: Option<u32>, club: u32) -> Passport {
        let (relations, counted) = self.origins(player).unwrap_or_default();
        let tied = nation == Some(TURKIYE) && player.nation_uid != nation && self.senior_caps(player) > 0;
        let his = nations_counted(player.nation_uid, &relations, &counted, tied);
        let terms = nation.map(|nation| self.league_terms(nation));
        let any = |is: &dyn Fn(&LeagueTerms, u32) -> bool| {
            terms.as_deref().is_some_and(|terms| his.iter().any(|&uid| is(terms, uid)))
        };
        let rules = |tie: Tie, target: Option<u32>| -> Vec<u8> {
            relations
                .iter()
                .filter(|relation| relation.tie == tie && Some(relation.target_uid) == target)
                .filter_map(|relation| relation.rule)
                .collect()
        };
        Passport {
            // Nobody is foreign to a competition of no nation.
            foreign: terms.is_some() && !any(&LeagueTerms::is_own),
            european: any(&|terms, uid| terms.is_european(uid, true)),
            european_but_cotonou: any(&|terms, uid| terms.is_european(uid, false)),
            nation_rules: rules(Tie::TrainedInNation, nation),
            club_rules: rules(Tie::TrainedAtClub, Some(club)),
            age: player.age,
            born: player.date_of_birth,
            joined: self.joined_club(player),
            goalkeeper: player.position_ratings[0] >= GOALKEEPER_FROM,
        }
    }

    /// The day the player joined his club, the one he left his last club on; none where that cannot be read.
    fn joined_club(&self, player: &PlayerSummary) -> Option<FmDate> {
        let p = &self.layout.player;
        self.date_at(player.address + p.at(p.left_last_club?, player.shift))
    }

    /// How often the player played for a nation's senior team; 0 where that cannot be read.
    fn senior_caps(&self, player: &PlayerSummary) -> u16 {
        let p = &self.layout.player;
        let at = player.address + p.at(p.international_caps, player.shift);
        self.process.read_bytes(at, 2).map_or(0, |bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
    }
}

/// The nations a rule may count a player for: the first of his nationalities, `first`, the others among his
/// `relations`, those he needs no permit in and the ones `counted` with them; the first alone when senior caps leave him
/// `tied` to it.
fn nations_counted(first: Option<u32>, relations: &[Relation], counted: &[u32], tied: bool) -> Vec<u32> {
    let ties = relations.iter().filter(|held| matches!(held.tie, Tie::Nationality | Tie::WorkPermit));
    let others = ties.map(|held| held.target_uid).chain(counted.iter().copied());
    first.into_iter().chain(others.filter(|_| !tied)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit(name: &str, at_most: bool, value: i32) -> SquadLimit {
        SquadLimit::read(1, name, at_most, value, None).expect(name)
    }

    fn day(number: i64) -> Option<FmDate> {
        Some(FmDate::from_number(number).expect("a real day"))
    }

    fn passport(foreign: bool, european: bool, age: u16) -> Passport {
        Passport { foreign, european, european_but_cotonou: european, age: Some(age), ..Passport::default() }
    }

    #[test]
    fn the_kinds_the_editor_counts_and_where() {
        let read = |name: &str| whom_and_scope(name);
        assert_eq!(read("all_foreign_players_in_squad"), Some((Whom::Foreign, LimitScope::Squad)));
        assert_eq!(read("all_foreign_players_in_match_squad"), Some((Whom::Foreign, LimitScope::MatchSquad)));
        assert_eq!(read("all_foreign_players_in_starting_11"), Some((Whom::Foreign, LimitScope::Eleven)));
        assert_eq!(read("foreign_over_24_players_in_squad"), Some((Whom::ForeignOver(24), LimitScope::Squad)));
        assert_eq!(read("non_eec_players_in_11"), Some((Whom::NonEuropean, LimitScope::Eleven)));
        assert_eq!(
            read("homegrown_players_15_21_ignore_loans_from_club_in_squad"),
            Some((Whom::Homegrown(Place::Club, Training::FromFifteenButLoans), LimitScope::Squad))
        );
        assert_eq!(
            read("homegrown_players_0_21_ignore_loans_from_club_in_squad"),
            Some((Whom::Homegrown(Place::Club, Training::Before21ButLoans), LimitScope::Squad))
        );
        // A name without an ending counts the squad.
        assert_eq!(
            read("homegrown_players_0_21_from_nation"),
            Some((Whom::Homegrown(Place::Nation, Training::Before21), LimitScope::Squad))
        );
        assert_eq!(
            read("homegrown_players_15_21_from_club_or_nation"),
            Some((Whom::Homegrown(Place::Either, Training::FromFifteen), LimitScope::Squad))
        );
        assert_eq!(
            read("non_homegrown_players_0_21_from_nation_in_match_squad"),
            Some((Whom::NotHomegrown(Place::Nation, Training::Before21), LimitScope::MatchSquad))
        );
        assert_eq!(read("under_23_national_players_in_squad"), Some((Whom::DomesticUnder(23), LimitScope::Squad)));
        assert_eq!(read("over_19_players_in_match_squad"), Some((Whom::Over(19), LimitScope::MatchSquad)));
        assert_eq!(read("under_21_players_in_11"), Some((Whom::Under(21), LimitScope::Eleven)));
        assert_eq!(read("domestic_goalkeepers_in_squad"), Some((Whom::DomesticGoalkeeper, LimitScope::Squad)));
        assert_eq!(
            read("homegrown_players_from_club_or_nation"),
            Some((Whom::Homegrown(Place::Either, Training::Before21), LimitScope::Squad))
        );
        for other in [
            "max_squad_size",
            "over_21_outfield_players_in_match_squad",
            "all_foreign_players_on_bench",
            "all_foreign_players_except_asian_in_squad",
            "u23_homegrown_players_0_19_for_1_year_from_nation_in_match_squad",
            "yearly_wage",
        ] {
            assert_eq!(read(other), None, "{other}");
        }
    }

    #[test]
    fn the_nations_a_player_counts_for() {
        const GERMANY: u32 = 771;
        const ENGLAND: u32 = 765;
        let held = |tie: Tie, target_uid: u32| Relation {
            index: 0,
            tie,
            target: 0,
            target_uid,
            name: None,
            rule: None,
            days: None,
        };
        let relations =
            [held(Tie::TrainedInNation, GERMANY), held(Tie::Nationality, TURKIYE), held(Tie::WorkPermit, ENGLAND)];
        assert_eq!(nations_counted(Some(GERMANY), &relations, &[], false), [GERMANY, TURKIYE, ENGLAND]);
        // A second nationality counts until senior caps tie him to the first.
        assert_eq!(nations_counted(Some(GERMANY), &relations, &[], true), [GERMANY]);
        assert_eq!(nations_counted(Some(TURKIYE), &[], &[GERMANY], false), [TURKIYE, GERMANY]);
        assert_eq!(nations_counted(None, &[], &[], false), [0; 0]);
    }

    #[test]
    fn a_rule_with_an_age_counts_the_cotonou_nations() {
        let all = limit("non_eec_players_in_squad", true, 8);
        let but_the_young = limit("non_eec_players_except_u23_in_squad", true, 6);
        let nigerian = |age: u16| Passport { european_but_cotonou: false, ..passport(true, true, age) };
        assert!(!all.counts(&nigerian(25)) && but_the_young.counts(&nigerian(25)));
        assert!(!but_the_young.counts(&nigerian(22)));
        // One of the union counts in neither, one from elsewhere in both.
        assert!(!all.counts(&passport(true, true, 25)) && !but_the_young.counts(&passport(true, true, 25)));
        assert!(all.counts(&passport(true, false, 25)) && but_the_young.counts(&passport(true, false, 25)));
    }

    #[test]
    fn ages_are_taken_on_the_leagues_own_day() {
        // The Süper Lig of 2027/28: its rules' day is 1 January 2028, its first match on 15 August 2027.
        let ages = AgeDays::new(day(20280101), day(20270815));
        assert_eq!((ages.on, ages.settled_by), (day(20271231), day(20270516)));
        let read =
            |name: &str, condition: Option<&str>| SquadLimit::read(1, name, true, 6, condition).expect(name).on(ages);
        let born = |born: i64, joined: i64| Passport {
            foreign: true,
            born: day(born),
            joined: day(joined),
            age: Some(23),
            ..Passport::default()
        };
        // Over 24 is 24 or older on that day, whatever his age today.
        let over = read("foreign_over_24_players_in_squad", None);
        assert!(over.counts(&born(20031231, 20270701)) && !over.counts(&born(20040101, 20270701)));
        // Under the condition, last season's players only from 25.
        let kept = read("foreign_over_24_players_in_squad", Some("1yol"));
        assert!(kept.year_older && kept.counts(&born(20031231, 20270701)));
        assert!(!kept.counts(&born(20031231, 20270516)) && kept.counts(&born(20021231, 20270516)));
        // Under 23 is not 23 yet, and only who is not foreign.
        let young = read("under_23_national_players_in_squad", None);
        let domestic = |at: i64| Passport { foreign: false, ..born(at, 20270701) };
        assert!(young.counts(&domestic(20050101)) && !young.counts(&domestic(20041231)));
        assert!(!young.counts(&born(20050101, 20270701)));
        // One that asks for no age keeps no day.
        assert_eq!(read("all_foreign_players_in_squad", None).ages_on, None);
    }

    #[test]
    fn homegrown_rules_by_the_ages_they_name() {
        let trained = |rules: &[u8]| Passport { nation_rules: rules.to_vec(), ..Passport::default() };
        let (from_fifteen, from_birth) = (
            limit("homegrown_players_15_21_from_nation", false, 8),
            limit("homegrown_players_0_21_from_nation", false, 8),
        );
        for (rules, fifteen, birth) in [
            (&[1][..], true, true),
            // On loan elsewhere for a part of it: the game gives him no other code.
            (&[5], false, false),
            (&[2], false, true),
            (&[10], false, false),
            (&[], false, false),
        ] {
            assert_eq!(from_fifteen.counts(&trained(rules)), fifteen, "{rules:?}");
            assert_eq!(from_birth.counts(&trained(rules)), birth, "{rules:?}");
        }
        // Serie A's rule on the club's own and the Eliteserien's leave his loans out.
        let at_club = |rules: &[u8]| Passport { club_rules: rules.to_vec(), ..Passport::default() };
        let italian = limit("homegrown_players_15_21_ignore_loans_from_club_in_squad", false, 4);
        let norwegian = limit("homegrown_players_0_21_ignore_loans_from_club_in_squad", false, 2);
        for (rules, his) in [(&[1][..], (false, false)), (&[1, 5], (true, true)), (&[2, 8], (false, true))] {
            assert_eq!((italian.counts(&at_club(rules)), norwegian.counts(&at_club(rules))), his, "{rules:?}");
        }
        let either = limit("homegrown_players_from_club_or_nation", false, 8);
        assert!(either.counts(&trained(&[2])) && !either.counts(&trained(&[])));
        assert!(either.counts(&Passport { club_rules: vec![1], ..Passport::default() }));
    }

    #[test]
    fn goalkeepers_and_the_nations_own_players() {
        let keeper = |foreign: bool| Passport { goalkeeper: true, ..passport(foreign, true, 25) };
        let counts = |name: &str, passport: &Passport| limit(name, false, 2).counts(passport);
        assert!(counts("goalkeepers_in_squad", &keeper(true)) && !counts("outfield_players_in_squad", &keeper(true)));
        assert!(!counts("domestic_goalkeepers_in_squad", &keeper(true)));
        assert!(counts("domestic_goalkeepers_in_squad", &keeper(false)));
        assert!(!counts("domestic_goalkeepers_in_squad", &passport(false, true, 25)));
        assert!(counts("same_nation_players_in_squad", &passport(false, true, 25)));
        assert!(!counts("same_nation_players_in_squad", &passport(true, true, 25)));
    }

    #[test]
    fn a_signing_is_planned_against_what_it_can_break() {
        let mut rules = CompetitionRules::test(1, "League");
        rules.current = vec![
            SquadRule::test(1, "goalkeepers_in_squad", 5),
            SquadRule::test(2, "over_19_players_in_match_squad", 5),
            SquadRule::test(3, "over_23_players_in_squad", 5),
            SquadRule::test(4, "all_foreign_players_in_match_squad", 5),
        ];
        let names = |limits: SquadLimits| limits.limits.into_iter().map(|limit| limit.name).collect::<Vec<_>>();
        assert_eq!(names(SquadLimits::of(&rules)), ["over_23_players_in_squad", "all_foreign_players_in_match_squad"]);
        assert_eq!(names(SquadLimits::of_list(&rules)), ["goalkeepers_in_squad", "over_23_players_in_squad"]);
        assert_eq!(SquadLimits::all_of(&rules).limits.len(), 4);
    }

    #[test]
    fn a_squad_is_counted_against_each_limit() {
        let limits = SquadLimits {
            limits: vec![
                limit("all_foreign_players_in_squad", true, 2),
                limit("foreign_over_24_players_in_squad", true, 1),
                limit("all_foreign_players_in_11", true, 1),
                limit("homegrown_players_15_21_from_nation", false, 1),
            ],
            ..SquadLimits::default()
        };
        let squad = [
            (1, passport(true, true, 30)),
            (2, passport(true, false, 22)),
            (3, passport(false, false, 27)),
            (4, Passport { nation_rules: vec![1], ..passport(false, false, 20) }),
        ];
        let members: Vec<Vec<u32>> = limits.count(&squad, &[2, 3]).into_iter().map(|count| count.members).collect();
        // The one on the eleven counts those who start alone.
        assert_eq!(members, vec![vec![1, 2], vec![1], vec![2], vec![4]]);
        // One whose age is not known may be older than any.
        let unknown = Passport { age: None, ..passport(true, true, 0) };
        assert!(limits.limits[1].counts(&unknown));
    }

    #[test]
    fn a_leagues_rules_give_its_limits() {
        let rules = [
            SquadLimit::read(21, "all_foreign_players_in_match_squad", true, 12, None),
            SquadLimit::read(20, "all_foreign_players_in_squad", true, 14, None),
            SquadLimit::read(20, "all_foreign_players_in_squad", true, 12, Some("Tk24")),
            // In force for some clubs only, or of a kind the editor does not count.
            SquadLimit::read(22, "non_eec_players_in_squad", true, 8, Some("twbt")),
            SquadLimit::read(23, "max_squad_size", true, 28, None),
            SquadLimit::read(24, "homegrown_players_15_21_from_nation", false, 8, None),
        ];
        let read: Vec<(String, bool, i32)> = in_order(rules.into_iter().flatten())
            .into_iter()
            .map(|limit| (limit.name, limit.at_most, limit.value))
            .collect();
        assert_eq!(
            read,
            vec![
                ("all_foreign_players_in_squad".to_owned(), true, 12),
                ("homegrown_players_15_21_from_nation".to_owned(), false, 8),
                ("all_foreign_players_in_match_squad".to_owned(), true, 12),
            ]
        );
    }
}
