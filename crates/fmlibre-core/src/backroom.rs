//! The best first-team staff a club can have for a weekly wage bill: so many coaches, physios, scouts and the others as
//! are asked for, picked from its own staff, those without a club and, where asked, other clubs' staff.
//!
//! Everyone is rated for a place as the game rates him (see `staff_ratings.rs`): a coach by the stars he has for the
//! training his place is for, as the coaches share the six kinds of the pitch between them; a goalkeeping, a fitness and
//! a set piece coach by the stars for theirs; anyone else by the game's weights for his job. The wages kept are those
//! of the contracts, as a move keeps them; one without a club is taken to ask for what the club pays the one of its own
//! staff nearest to him in ability, more for the better he is (see [`asking_wage`]).
//!
//! The team is the one with the highest total rating that the wage bill holds, near enough. Which people take which
//! places is the assignment of the best eleven (see `best_eleven.rs`), solved again and again with a price put on
//! wages: the lowest price at which the team comes within the bill gives it, and what is left of the bill then goes to
//! the raises that gain most. One of the club's own is only replaced for someone clearly better.
//!
//! It works on the staff as the lists have them; only whom the game plans to retire is read from it. Nothing is written.

use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::best_eleven::assign;
use crate::clubs::{ClubIndex, ClubSummary};
use crate::filter::staff_attribute;
use crate::session::Session;
use crate::staff::StaffSummary;
use crate::staff_move::post_of;
use crate::staff_ratings::{alike, half_stars, job_rating, training_rating};

/// The jobs a team is made of, in the order to show them, each with the most of it one club has: one of those at the
/// head of the others.
pub const BACKROOM_JOBS: [(u8, u8); 18] = [
    (20, 6),  // Assistant Coach
    (2, 12),  // Coach
    (34, 4),  // Goalkeeping Coach
    (26, 6),  // Fitness Coach
    (22, 2),  // Set Piece Coach
    (62, 1),  // Head Performance Analyst
    (60, 10), // Performance Analyst
    (50, 1),  // Head Physio
    (12, 12), // Physio
    (40, 1),  // Head of Sports Science
    (48, 10), // Sports Scientist
    (44, 1),  // Chief Scout
    (14, 30), // Scout
    (58, 10), // Recruitment Analyst
    (64, 1),  // Head of Youth Development
    (86, 1),  // Loan Manager
    (88, 1),  // Technical Director
    (10, 1),  // Director of Football
];

const COACH: u8 = 2;
const ASSISTANT: u8 = 20;
const SET_PIECE_COACH: u8 = 22;

type Training = &'static [&'static str];

const ATTACKING: [&str; 2] = ["attacking_tactical", "attacking_technical"];
const DEFENDING: [&str; 2] = ["defending_tactical", "defending_technical"];
const POSSESSION: [&str; 2] = ["possession_tactical", "possession_technical"];

/// How one to six coaches share the six kinds of training of the pitch; more than six take them over again.
const SHARES: [&[Training]; 6] = [
    &[&[
        "attacking_tactical",
        "attacking_technical",
        "defending_tactical",
        "defending_technical",
        "possession_tactical",
        "possession_technical",
    ]],
    &[
        &["attacking_tactical", "defending_tactical", "possession_tactical"],
        &["attacking_technical", "defending_technical", "possession_technical"],
    ],
    &[&ATTACKING, &DEFENDING, &POSSESSION],
    &[&ATTACKING, &DEFENDING, &["possession_tactical"], &["possession_technical"]],
    &[
        &ATTACKING,
        &["defending_tactical"],
        &["defending_technical"],
        &["possession_tactical"],
        &["possession_technical"],
    ],
    &[
        &["attacking_tactical"],
        &["attacking_technical"],
        &["defending_tactical"],
        &["defending_technical"],
        &["possession_tactical"],
        &["possession_technical"],
    ],
];

/// How much better, out of 100, someone has to be to take the place of one of the club's own.
const CLEARLY_BETTER: f32 = 2.0;

/// The club's own staff cost this much more a week for every 20 of ability, as the game's staff do near enough: half as
/// much again (measured over 13,000 contracts of a save of July 2027).
const RAISE: f64 = 1.5;
const RAISE_EVERY: f64 = 20.0;

/// The most someone without a club asks for, as times what his model at the club has.
const MOST_ASKED: f64 = 4.0;

/// The fewest staff a club has for its numbers to say anything about its league's.
const LEAST_STAFF: u32 = 5;

/// How often a team is looked for again without those of it who are about to retire.
const ROUNDS: u32 = 10;

/// What a team of staff is to be.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackroomRequest {
    /// How many of each job of [`BACKROOM_JOBS`], by contract code. A job left out stays as it is.
    pub places: BTreeMap<u8, u8>,
    /// The most all of them may be paid a week, pounds.
    pub wages: i64,
    /// Whether staff of other clubs are looked at too.
    #[serde(default)]
    pub employed: bool,
    /// Those not to be suggested.
    #[serde(default)]
    pub without: Vec<u32>,
}

/// Someone for a place.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackroomPick {
    pub uid: u32,
    pub name: String,
    pub age: Option<u16>,
    pub nation_uid: Option<u32>,
    pub club: Option<String>,
    pub club_uid: Option<u32>,
    /// How good he is there, 0 to 100, and the half stars it comes to for a place about training.
    pub rating: u8,
    pub half_stars: Option<u8>,
    /// What he is paid a week, or would be, pounds.
    pub wage: i64,
}

/// A place of the team: the job, the kinds of training it is about, who has it now and who is suggested for it. One who
/// stays is both; one with no one suggested leaves, and one with no one now is new.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackroomPlace {
    pub job: u8,
    pub training: Training,
    pub now: Option<BackroomPick>,
    pub suggested: Option<BackroomPick>,
}

/// The team suggested, and what those in its jobs are paid a week now and then, pounds.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackroomPlan {
    pub places: Vec<BackroomPlace>,
    pub wages_now: i64,
    pub wages: i64,
}

/// A kind of place, and who could take it.
struct Kind<'a> {
    job: u8,
    training: Training,
    /// How much each attribute adds to the rating, by its place in [`StaffSummary::attributes`].
    measure: Vec<(usize, f32)>,
    offers: Vec<Offer<'a>>,
}

/// Someone who could take a place of a kind.
#[derive(Clone, Copy)]
struct Offer<'a> {
    member: &'a StaffSummary,
    rating: f32,
    wage: i64,
    own: bool,
}

/// Who takes each place: the number of the offer among those of its kind.
type Team = Vec<Option<usize>>;

/// How many of each job of [`BACKROOM_JOBS`] a team of `club` is to have to begin with: as many as its first team has
/// now, or as many as the clubs of its league have in the middle of them, whichever is more.
pub fn usual_places<'a>(
    club: &ClubSummary,
    staff: impl IntoIterator<Item = &'a StaffSummary>,
    clubs: &ClubIndex,
) -> BTreeMap<u8, u8> {
    let mut counts: HashMap<u32, HashMap<u8, u32>> = HashMap::new();
    for member in staff.into_iter().filter(|member| member.first_team && !member.is_human) {
        let (Some(at), Some(job)) = (member.club_uid, member.job) else {
            continue;
        };
        let near = at == club.uid
            || club.league_uid.is_some() && clubs.get(at).is_some_and(|other| other.league_uid == club.league_uid);
        if near {
            *counts.entry(at).or_default().entry(job).or_default() += 1;
        }
    }
    let own = counts.remove(&club.uid).unwrap_or_default();
    let others: Vec<_> = counts.into_values().filter(|jobs| jobs.values().sum::<u32>() >= LEAST_STAFF).collect();
    let usual = |job: u8| {
        let mut theirs: Vec<u32> = others.iter().map(|jobs| jobs.get(&job).copied().unwrap_or(0)).collect();
        theirs.sort_unstable();
        theirs.get(theirs.len() / 2).copied().unwrap_or(0)
    };
    BACKROOM_JOBS
        .iter()
        .map(|&(job, most)| {
            let count = own.get(&job).copied().unwrap_or(0).max(usual(job));
            (job, count.min(u32::from(most)) as u8)
        })
        .collect()
}

impl Session {
    /// The best team of staff for `club` that `request` asks for, of `staff`, all there are (see [`backroom_plan`]):
    /// with no one new whom the game plans to retire. Only reads memory.
    pub fn best_staff<'a>(
        &self,
        club: &ClubSummary,
        clubs: &ClubIndex,
        staff: impl IntoIterator<Item = &'a StaffSummary>,
        request: &BackroomRequest,
    ) -> BackroomPlan {
        let staff: Vec<&StaffSummary> = staff.into_iter().collect();
        let mut request = request.clone();
        let mut plan = backroom_plan(club, clubs, &staff, &request);
        for _ in 0..ROUNDS {
            let new: HashSet<u32> = plan
                .places
                .iter()
                .filter_map(|place| place.suggested.as_ref())
                .filter(|pick| pick.club_uid != Some(club.uid))
                .map(|pick| pick.uid)
                .collect();
            let new: Vec<&StaffSummary> = staff.iter().copied().filter(|member| new.contains(&member.uid)).collect();
            let retiring = self.retiring_staff(&new);
            if retiring.is_empty() {
                break;
            }
            request.without.extend(retiring);
            plan = backroom_plan(club, clubs, &staff, &request);
        }
        plan
    }
}

/// The best team of staff for `club` that `request` asks for, of `staff`, all there are.
fn backroom_plan(
    club: &ClubSummary,
    clubs: &ClubIndex,
    staff: &[&StaffSummary],
    request: &BackroomRequest,
) -> BackroomPlan {
    let own = |m: &&StaffSummary| !m.is_human && m.first_team && m.club_uid == Some(club.uid) && m.wage.is_some();
    let own: Vec<&StaffSummary> = staff.iter().copied().filter(own).collect();
    let others = joiners(club, clubs, staff, request);
    let mut kinds: Vec<Kind> = Vec::new();
    // The kind of each place, by its number in `kinds`.
    let mut places: Vec<usize> = Vec::new();
    for &(job, most) in &BACKROOM_JOBS {
        for place in 0..request.places.get(&job).copied().unwrap_or(0).min(most) {
            let training = training_of(job, request.places[&job].min(most), place);
            let kind =
                kinds.iter().position(|kind| kind.job == job && kind.training == training).unwrap_or_else(|| {
                    kinds.push(Kind { job, training, measure: measure(job, training), offers: Vec::new() });
                    kinds.len() - 1
                });
            places.push(kind);
        }
    }
    for kind in &mut kinds {
        kind.offers = offers(kind, &own, &others, places.len());
    }

    let asked = |member: &&&StaffSummary| member.job.is_some_and(|job| request.places.contains_key(&job));
    let current: Vec<&StaffSummary> = own.iter().filter(asked).copied().collect();
    let wages_now = current.iter().filter_map(|member| member.wage).map(i64::from).sum();
    let team = best_team(&kinds, &places, &current, request.wages);
    let mut plan = BackroomPlan { places: shown(&kinds, &places, &team, &current), wages_now, wages: 0 };
    plan.wages = plan.places.iter().filter_map(|place| place.suggested.as_ref()).map(|pick| pick.wage).sum();
    plan
}

/// The kinds of training the `place`th of `count` staff in the job `job` is there for; none but for coaches.
fn training_of(job: u8, count: u8, place: u8) -> Training {
    match job {
        COACH => {
            let shares = SHARES[usize::from(count).clamp(1, SHARES.len()) - 1];
            shares[usize::from(place) % shares.len()]
        }
        34 => &["goalkeeping"],
        26 => &["fitness"],
        SET_PIECE_COACH => &["set_pieces"],
        _ => &[],
    }
}

/// How much each attribute adds to how good someone is in the job `job` with the training `training`, by its place in
/// [`StaffSummary::attributes`]: every rating is a sum of so much of each.
fn measure(job: u8, training: Training) -> Vec<(usize, f32)> {
    let rating = |shown: &dyn Fn(&str) -> u8| match training {
        [] => job_rating(job, shown).unwrap_or(0.0),
        kinds => kinds.iter().map(|kind| training_rating(kind, shown)).sum::<f32>() / kinds.len() as f32,
    };
    let attributes = crate::STAFF_ATTRIBUTE_GROUPS.iter().flat_map(|(_, keys)| keys.iter());
    attributes
        .filter_map(|key| Some((staff_attribute(key)?, rating(&|other| u8::from(other == *key)))))
        .filter(|&(_, weight)| weight > 0.0)
        .collect()
}

/// Those of `staff` who could join `club` for `request`: without a club, whom the game would have sign there, women for
/// a women's club and men for a men's; and where it asks for them the staff of other clubs of its kind, but for the
/// clubs human managers run.
fn joiners<'a>(
    club: &ClubSummary,
    clubs: &ClubIndex,
    staff: &[&'a StaffSummary],
    request: &BackroomRequest,
) -> Vec<&'a StaffSummary> {
    let without: HashSet<u32> = request.without.iter().copied().collect();
    let managed: HashSet<u32> = staff.iter().filter(|member| member.is_human).filter_map(|m| m.club_uid).collect();
    let joins = |member: &&StaffSummary| match member.club_uid {
        None => member.woman.is_none_or(|woman| woman == club.women),
        Some(at) => {
            let like_it = clubs.get(at).is_some_and(|theirs| theirs.women == club.women);
            request.employed && at != club.uid && like_it && !managed.contains(&at)
        }
    };
    staff.iter().copied().filter(|m| !m.is_human && !without.contains(&m.uid)).filter(joins).collect()
}

/// Everyone who could take a place of `kind`: the club's `own` in the job, and of `others` those without a club who
/// would like it or something the game asks the same of, and those who do it elsewhere. Of a team of `size` places only
/// those can be taken that fewer than that many are both better and cheaper than: the rest are left out.
fn offers<'a>(kind: &Kind, own: &[&'a StaffSummary], others: &[&'a StaffSummary], size: usize) -> Vec<Offer<'a>> {
    let paid = |member: &StaffSummary| member.wage.filter(|_| member.job == Some(kind.job)).map(i64::from);
    let asks = |member: &StaffSummary| match member.job {
        None if would_like(member, kind.job) => asking_wage(member, kind.job, own),
        _ => member.club_uid.and_then(|_| paid(member)),
    };
    let offer = |member: &'a StaffSummary, wage: Option<i64>, own: bool| {
        Some(Offer { member, rating: rating(member, &kind.measure), wage: wage?.max(0), own })
    };
    let ours = own.iter().filter_map(|&member| offer(member, paid(member), true));
    let mut offers: Vec<Offer> = ours.chain(others.iter().filter_map(|&m| offer(m, asks(m), false))).collect();
    offers.sort_by(|a, b| b.rating.total_cmp(&a.rating).then_with(|| a.wage.cmp(&b.wage)));
    // The lowest wages of those better than the next one, as many as there are places.
    let mut lowest: BinaryHeap<i64> = BinaryHeap::new();
    offers.retain(|offer| {
        let taken = lowest.len() > size && lowest.peek().is_some_and(|&highest| highest <= offer.wage);
        if !taken {
            lowest.push(offer.wage);
            if lowest.len() > size + 1 {
                lowest.pop();
            }
        }
        offer.own || !taken
    });
    offers
}

/// Whether someone without a club would take the job `job`: one of the two he would like best, or one the game asks the
/// same of. An assistant or a coach would coach set pieces too, which hardly anyone puts first. Someone who has said
/// nothing takes anything; a player who would like to go on playing, nothing.
fn would_like(member: &StaffSummary, job: u8) -> bool {
    let mut wishes = member.preferred_jobs.iter().filter(|&&wish| wish != 0).peekable();
    // A player-coach's wish is the coach's and one more.
    wishes.peek().is_none()
        || wishes.any(|&wish| {
            let wish = if wish > 1 { wish & !1 } else { wish };
            alike(wish, job) || (job == SET_PIECE_COACH && (wish == COACH || wish == ASSISTANT))
        })
}

/// What `member`, who has no club, would ask for a week in the job `job` at a club that pays its own staff as `own`
/// has it: as much as the one nearest to him in ability, of those in the job, else in its department, else of all, and
/// more or less for how much better he is. None at a club that pays no one, which nobody can be signed for.
pub(crate) fn asking_wage(member: &StaffSummary, job: u8, own: &[&StaffSummary]) -> Option<i64> {
    let paid = |other: &&&StaffSummary| other.wage.is_some_and(|wage| wage > 0) && other.contract_expires.is_some();
    let nearest = |alike: &dyn Fn(u8) -> bool| {
        own.iter()
            .filter(paid)
            .filter(|other| other.job.is_some_and(alike))
            .min_by_key(|other| other.current_ability.abs_diff(member.current_ability))
    };
    let post = post_of(job);
    let model = nearest(&|theirs| theirs == job)
        .or_else(|| nearest(&|theirs| post_of(theirs) == post))
        .or_else(|| nearest(&|_| true))?;
    let better = f64::from(member.current_ability) - f64::from(model.current_ability);
    let wage = f64::from(model.wage?) * RAISE.powf(better / RAISE_EVERY).clamp(1.0 / MOST_ASKED, MOST_ASKED);
    Some(rounded(wage))
}

/// A wage as a contract has it: to the nearest 50 pounds, or 10 below 1,000.
fn rounded(wage: f64) -> i64 {
    let step = if wage < 1000.0 { 10.0 } else { 50.0 };
    ((wage / step).round() * step).max(step) as i64
}

/// The team with the highest total rating for `places` (each a number in `kinds`) whose wages come to no more than
/// `wages`, near enough. A place one of the `current` staff has is always filled, and a new one where the wages last.
fn best_team(kinds: &[Kind], places: &[usize], current: &[&StaffSummary], wages: i64) -> Team {
    let filled: Vec<bool> = {
        let mut left: HashMap<u8, usize> = HashMap::new();
        for member in current {
            *left.entry(member.job.unwrap_or(0)).or_default() += 1;
        }
        places
            .iter()
            .map(|&kind| match left.get_mut(&kinds[kind].job) {
                Some(count) if *count > 0 => {
                    *count -= 1;
                    true
                }
                _ => false,
            })
            .collect()
    };
    let within = |team: &Team| cost(kinds, places, team) <= wages;
    // Every place filled if the wages last for it, else those filled now, else as many as they last for.
    let needed: [Vec<bool>; 3] = [vec![true; places.len()], filled, vec![false; places.len()]];
    for needed in &needed {
        let at = |price: f64| team_at(kinds, places, needed, price);
        let free = at(0.0);
        if within(&free) {
            return free;
        }
        // The price of 1,000 pounds a week, as a power of ten of the rating it has to gain.
        let (mut low, mut high) = (-3.0, 6.0);
        let mut best = at(10f64.powf(high));
        if !within(&best) {
            continue;
        }
        for _ in 0..30 {
            let middle = (low + high) / 2.0;
            let team = at(10f64.powf(middle));
            if within(&team) {
                (high, best) = (middle, team);
            } else {
                low = middle;
            }
        }
        spend_the_rest(kinds, places, &mut best, wages);
        return best;
    }
    vec![None; places.len()]
}

/// The team with the highest total of the ratings less `price` for every 1,000 pounds of wages; one not worth his wages
/// only takes a place that has to be filled.
fn team_at(kinds: &[Kind], places: &[usize], needed: &[bool], price: f64) -> Team {
    /// More than any rating, or any wages at any price: who takes a place that has to be filled is only weighed then.
    const FILLED: i64 = 1 << 50;
    let value = |offer: &Offer| {
        let rating = f64::from(offer.rating + if offer.own { CLEARLY_BETTER } else { 0.0 });
        ((rating - price * offer.wage as f64 / 1000.0) * 1000.0).max(-1e14) as i64
    };
    let mut people: HashMap<u32, usize> = HashMap::new();
    // The offers of each kind worth looking at now, by the person: as many as there are places, and one more.
    let near: Vec<Vec<(usize, usize, i64)>> = kinds
        .iter()
        .map(|kind| {
            let mut valued: Vec<(usize, i64)> = kind.offers.iter().map(value).enumerate().collect();
            valued.sort_by_key(|&(_, value)| std::cmp::Reverse(value));
            valued.truncate(places.len() + 1);
            valued
                .into_iter()
                .map(|(offer, value)| {
                    let next = people.len();
                    (offer, *people.entry(kind.offers[offer].member.uid).or_insert(next), value)
                })
                .collect()
        })
        .collect();
    let mut offered = vec![vec![None; people.len()]; kinds.len()];
    for (kind, near) in near.iter().enumerate() {
        for &(offer, person, _) in near {
            offered[kind][person] = Some(offer);
        }
    }
    let gains: Vec<Vec<i64>> = places
        .iter()
        .zip(needed)
        .map(|(&kind, &needed)| {
            let mut gains = vec![0; people.len()];
            for &(_, person, value) in &near[kind] {
                gains[person] = if needed { (FILLED + value).max(1) } else { value.max(0) };
            }
            gains
        })
        .collect();
    let taken = assign(&gains, people.len());
    places.iter().zip(taken).map(|(&kind, person)| person.and_then(|person| offered[kind][person])).collect()
}

/// Spends what `team` leaves of `wages` on the raises that gain most, one after another.
fn spend_the_rest(kinds: &[Kind], places: &[usize], team: &mut Team, wages: i64) {
    loop {
        let left = wages - cost(kinds, places, team);
        let on_it: HashSet<u32> = places
            .iter()
            .zip(&*team)
            .filter_map(|(&kind, &offer)| Some(kinds[kind].offers[offer?].member.uid))
            .collect();
        let mut best: Option<(f32, usize, usize)> = None;
        for (place, &kind) in places.iter().enumerate() {
            let offers = &kinds[kind].offers;
            let (rating, wage) = team[place].map_or((0.0, 0), |offer| {
                let own = if offers[offer].own { CLEARLY_BETTER } else { 0.0 };
                (offers[offer].rating + own, offers[offer].wage)
            });
            // The first one that can be paid is the best of the kind: they are in the order of their ratings.
            let better = offers.iter().position(|other| {
                other.wage - wage <= left && other.rating > rating && !on_it.contains(&other.member.uid)
            });
            if let Some(other) = better {
                let gain = offers[other].rating - rating;
                if best.is_none_or(|(most, ..)| gain > most) {
                    best = Some((gain, place, other));
                }
            }
        }
        match best {
            Some((_, place, offer)) => team[place] = Some(offer),
            None => return,
        }
    }
}

/// What `team` is paid a week.
fn cost(kinds: &[Kind], places: &[usize], team: &Team) -> i64 {
    places.iter().zip(team).filter_map(|(&kind, &offer)| Some(kinds[kind].offers[offer?].wage)).sum()
}

/// The places as shown, the best first of those of a kind: each with who takes it, and beside those taken by someone
/// new one of the `current` staff of the job who leaves, the worst first; those who leave with no one after them come
/// last in their job.
fn shown(kinds: &[Kind], places: &[usize], team: &Team, current: &[&StaffSummary]) -> Vec<BackroomPlace> {
    let picked: HashSet<u32> =
        places.iter().zip(team).filter_map(|(&kind, &offer)| Some(kinds[kind].offers[offer?].member.uid)).collect();
    let mut taken: Vec<(usize, Option<usize>)> = places.iter().copied().zip(team.iter().copied()).collect();
    // The offers of a kind are in the order of their ratings.
    taken.sort_by_key(|&(kind, offer)| (kind, offer.unwrap_or(usize::MAX)));
    let mut out = Vec::new();
    for &(job, _) in &BACKROOM_JOBS {
        let mut leaving: Vec<&StaffSummary> =
            current.iter().copied().filter(|member| member.job == Some(job) && !picked.contains(&member.uid)).collect();
        let suits = if leaving.is_empty() { Vec::new() } else { measure(job, &[]) };
        leaving.sort_by(|a, b| rating(b, &suits).total_cmp(&rating(a, &suits)));
        for &(kind, offer) in taken.iter().filter(|(kind, _)| kinds[*kind].job == job) {
            let kind = &kinds[kind];
            let suggested = offer.map(|offer| &kind.offers[offer]);
            let now = match suggested {
                Some(offer) if offer.own => Some(offer.member),
                _ => leaving.pop(),
            };
            let suggested = suggested.map(|offer| pick(offer.member, &kind.measure, kind.training, offer.wage));
            let now = now.map(|member| pick(member, &kind.measure, kind.training, member.wage.unwrap_or(0).into()));
            out.push(BackroomPlace { job, training: kind.training, now, suggested });
        }
        out.extend(leaving.into_iter().map(|member| {
            let now = pick(member, &suits, &[], member.wage.unwrap_or(0).into());
            BackroomPlace { job, training: &[], now: Some(now), suggested: None }
        }));
    }
    out
}

/// How good `member` is by `measure`, 0 to 100.
fn rating(member: &StaffSummary, measure: &[(usize, f32)]) -> f32 {
    let shown = |at: usize| f32::from(member.attributes.get(at).copied().unwrap_or(0));
    measure.iter().map(|&(at, weight)| weight * shown(at)).sum()
}

fn pick(member: &StaffSummary, measure: &[(usize, f32)], training: Training, wage: i64) -> BackroomPick {
    let rating = rating(member, measure);
    BackroomPick {
        uid: member.uid,
        name: member.name.clone(),
        age: member.age,
        nation_uid: member.nation_uid,
        club: member.club.clone(),
        club_uid: member.club_uid,
        rating: rating.round().clamp(0.0, 100.0) as u8,
        half_stars: (!training.is_empty()).then(|| half_stars(rating)),
        wage,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FmDate;

    const ATTRIBUTES: usize = 21;

    fn member(uid: u32, attributes: &[(&str, u8)]) -> StaffSummary {
        let mut held = vec![10; ATTRIBUTES];
        for &(key, value) in attributes {
            held[staff_attribute(key).expect(key)] = value;
        }
        StaffSummary { attributes: held, ..StaffSummary::test(uid, &format!("Member {uid}")) }
    }

    fn ours(uid: u32, job: u8, wage: i32, attributes: &[(&str, u8)]) -> StaffSummary {
        StaffSummary {
            club_uid: Some(7),
            job: Some(job),
            wage: Some(wage),
            first_team: true,
            current_ability: 100,
            contract_expires: Some(FmDate { year: 2028, month: 6, day: 30 }),
            ..member(uid, attributes)
        }
    }

    fn free(uid: u32, wish: u8, ability: u16, attributes: &[(&str, u8)]) -> StaffSummary {
        StaffSummary { preferred_jobs: [wish, 0], current_ability: ability, ..member(uid, attributes) }
    }

    fn club() -> ClubSummary {
        ClubSummary {
            uid: 7,
            name: "FC Test".to_owned(),
            short_name: None,
            women: false,
            reputation: None,
            founded: None,
            nation: None,
            nation_uid: None,
            league: None,
            league_uid: Some(1),
            league_nation: None,
            colours: None,
            address: 0,
        }
    }

    fn request(places: &[(u8, u8)], wages: i64) -> BackroomRequest {
        BackroomRequest { places: places.iter().copied().collect(), wages, ..BackroomRequest::default() }
    }

    /// The plan for the club among itself and another, 8, of the same kind.
    fn plan_of(staff: &[StaffSummary], request: &BackroomRequest) -> BackroomPlan {
        let clubs = ClubIndex::new(vec![club(), ClubSummary { uid: 8, ..club() }]);
        backroom_plan(&club(), &clubs, &staff.iter().collect::<Vec<_>>(), request)
    }

    /// Who is suggested for each place, and whom he follows.
    fn picks(plan: &BackroomPlan) -> Vec<(u8, Option<u32>, Option<u32>)> {
        let uid = |pick: &Option<BackroomPick>| pick.as_ref().map(|pick| pick.uid);
        plan.places.iter().map(|place| (place.job, uid(&place.now), uid(&place.suggested))).collect()
    }

    #[test]
    fn every_attribute_is_measured() {
        assert_eq!(crate::STAFF_ATTRIBUTE_GROUPS.iter().map(|(_, keys)| keys.len()).sum::<usize>(), ATTRIBUTES);
        let all = |measure: Vec<(usize, f32)>| measure.iter().map(|(_, weight)| weight * 20.0).sum::<f32>().round();
        assert!(BACKROOM_JOBS.iter().all(|&(job, _)| all(measure(job, training_of(job, 1, 0))) == 100.0));
        // Six coaches take a kind each, a seventh the first again.
        assert_eq!(training_of(COACH, 6, 2), ["defending_tactical"]);
        assert_eq!(training_of(COACH, 7, 6), ["attacking_tactical"]);
        assert_eq!(training_of(COACH, 3, 1), DEFENDING);
    }

    #[test]
    fn someone_better_is_found_within_the_wages() {
        let good = [("physiotherapy", 18)];
        let staff = [
            ours(1, 12, 1000, &[]),
            ours(2, 12, 1000, &[("physiotherapy", 15)]),
            free(3, 50, 100, &good),
            free(4, 14, 100, &good),
            free(5, 12, 140, &[("physiotherapy", 20), ("motivating", 18)]),
        ];
        let plan = |wages| plan_of(&staff, &request(&[(12, 2)], wages));
        // The one who would be a scout is not asked, and the dearer one only where the money lasts for him.
        assert_eq!(picks(&plan(2000)), [(12, Some(1), Some(3)), (12, Some(2), Some(2))]);
        let rich = plan(10_000);
        assert_eq!(picks(&rich), [(12, Some(1), Some(5)), (12, Some(2), Some(3))]);
        // 40 better than the club's own: one and a half times their wage, twice.
        assert_eq!((rich.wages_now, rich.wages), (2000, 2250 + 1000));
        // One who is not wanted leaves the place to the next.
        let without = BackroomRequest { without: vec![3], ..request(&[(12, 2)], 2000) };
        assert_eq!(picks(&plan_of(&staff, &without)), [(12, Some(2), Some(2)), (12, Some(1), Some(1))]);
    }

    #[test]
    fn a_new_place_is_filled_and_one_too_many_leaves() {
        let staff = [ours(1, 14, 800, &[]), ours(2, 14, 900, &[("judging_ability", 14)]), free(3, 0, 100, &[])];
        let fewer = plan_of(&staff, &request(&[(14, 1)], 5000));
        assert_eq!(picks(&fewer), [(14, Some(2), Some(2)), (14, Some(1), None)]);
        assert_eq!((fewer.wages_now, fewer.wages), (1700, 900));
        let more = plan_of(&staff, &request(&[(14, 3)], 5000));
        assert_eq!(picks(&more), [(14, Some(2), Some(2)), (14, Some(1), Some(1)), (14, None, Some(3))]);
        // Without the money for a third the place stays empty, and the two who are there stay.
        let poor = plan_of(&staff, &request(&[(14, 3)], 1700));
        assert_eq!(picks(&poor)[..2], [(14, Some(2), Some(2)), (14, Some(1), Some(1))]);
        assert_eq!(picks(&poor)[2], (14, None, None));
    }

    #[test]
    fn coaches_share_the_training_by_what_they_are_good_at() {
        let staff = [
            ours(1, 2, 2000, &[("attacking", 18)]),
            ours(2, 2, 2000, &[("defending", 18)]),
            free(3, 2, 100, &[("possession", 17), ("technical", 17), ("tactical", 17)]),
            free(4, 34, 100, &[("goalkeeping", 19), ("attacking", 20)]),
        ];
        let plan = plan_of(&staff, &request(&[(2, 3), (34, 1)], 20_000));
        let taken: Vec<_> = plan
            .places
            .iter()
            .map(|place| (place.training[0], place.suggested.as_ref().map(|pick| pick.uid)))
            .collect();
        assert_eq!(
            taken,
            [
                ("attacking_tactical", Some(1)),
                ("defending_tactical", Some(2)),
                ("possession_tactical", Some(3)),
                ("goalkeeping", Some(4)),
            ]
        );
        // 9 × 19 and 2 × (10 + 10 + 10) are 231 points of 300: four stars.
        let keepers = plan.places[3].suggested.as_ref().expect("a goalkeeping coach");
        assert_eq!((keepers.rating, keepers.half_stars), (77, Some(8)));
    }

    #[test]
    fn other_clubs_staff_come_only_when_asked_for() {
        let mut elsewhere = ours(3, 44, 1500, &[("judging_ability", 19), ("judging_potential", 19)]);
        (elsewhere.club_uid, elsewhere.first_team) = (Some(8), true);
        let staff = [ours(1, 44, 1200, &[]), elsewhere];
        let mut asked = request(&[(44, 1)], 3000);
        assert_eq!(picks(&plan_of(&staff, &asked)), [(44, Some(1), Some(1))]);
        asked.employed = true;
        assert_eq!(picks(&plan_of(&staff, &asked)), [(44, Some(1), Some(3))]);
        // The youth team's are left alone.
        let youth = [StaffSummary { first_team: false, ..ours(1, 44, 1200, &[]) }];
        assert_eq!(picks(&plan_of(&youth, &asked)), [(44, None, None)]);
        // Nor are those of a club a human manager runs asked for.
        let you = StaffSummary { is_human: true, club_uid: Some(8), ..ours(9, 16, 5000, &[]) };
        let staff = [&staff[..], &[you]].concat();
        assert_eq!(picks(&plan_of(&staff, &asked)), [(44, Some(1), Some(1))]);
    }

    #[test]
    fn a_woman_stays_at_a_mens_club_and_does_not_sign_for_one() {
        let good = [("physiotherapy", 20)];
        let woman = |member: StaffSummary| StaffSummary { woman: Some(true), ..member };
        let staff = [
            woman(ours(1, 12, 1000, &[("physiotherapy", 15)])),
            woman(free(3, 12, 100, &good)),
            StaffSummary { woman: Some(false), ..free(4, 12, 100, &[("physiotherapy", 12)]) },
        ];
        let plan = plan_of(&staff, &request(&[(12, 2)], 10_000));
        assert_eq!(picks(&plan), [(12, Some(1), Some(1)), (12, None, Some(4))]);
        assert_eq!(plan.wages_now, 1000);
        // At a women's club she signs, and he does not; its staff who are men come from women's clubs.
        let womens = |uid| ClubSummary { uid, women: true, ..club() };
        let clubs = ClubIndex::new(vec![womens(7), womens(8), ClubSummary { uid: 9, ..club() }]);
        let theirs = |uid, at| StaffSummary {
            club_uid: Some(at),
            woman: Some(false),
            ..ours(uid, 12, 1000, &[("physiotherapy", 19)])
        };
        let staff = [staff.to_vec(), vec![theirs(5, 8), theirs(6, 9)]].concat();
        let asked = BackroomRequest { employed: true, ..request(&[(12, 3)], 10_000) };
        let plan = backroom_plan(&womens(7), &clubs, &staff.iter().collect::<Vec<_>>(), &asked);
        assert_eq!(picks(&plan).iter().filter_map(|pick| pick.2).collect::<Vec<_>>(), [3, 5, 1]);
    }

    #[test]
    fn a_team_is_as_large_as_the_clubs_of_the_league_have_it() {
        let theirs = |uid, at: u32, job| StaffSummary { club_uid: Some(at), ..ours(uid, job, 1000, &[]) };
        let mut staff: Vec<StaffSummary> = (0..6).map(|n| theirs(10 + n, 8, 12)).collect();
        staff.extend((0..5).map(|n| theirs(20 + n, 9, 14)));
        staff.extend([theirs(30, 10, 14), ours(1, 26, 1000, &[]), ours(2, 26, 1000, &[])]);
        let other = |uid| ClubSummary { uid, ..club() };
        let clubs = ClubIndex::new(vec![club(), other(8), other(9), other(10)]);
        let usual = usual_places(&club(), &staff, &clubs);
        // Of two clubs with a staff to speak of, the higher of the middle two; its own two fitness coaches stay two.
        assert_eq!((usual[&12], usual[&14], usual[&26], usual[&22]), (6, 5, 2, 0));
    }
}
