//! How good a member of staff is at what: the stars he would have for each kind of training, and how well he suits a
//! job. Both are the game's own measures (docs/recon/fm27-staff.md), worked out from his attributes as the game shows
//! them, 1 to 20.
//!
//! The stars are those of the game's Coach Assignments page for someone who takes one kind of training alone. The game
//! adds up nine times what the training is about, split between two attributes where it is about two, and twice each of
//! his determination, authority and motivating, which count for every training; every 30 points are another half star,
//! from one half to five. Measured on Steam 27314995 by some thirty changes of one attribute at a time. The game takes
//! stars away from someone who takes more than one kind, which this leaves out.
//!
//! How well he suits a job is the average of his attributes, each as often as the game's own table says for the job
//! (0x58ec810 on the same build, read by 0x3667530, which makes his ability for it of them).

use std::collections::BTreeMap;

/// Attributes and how much each counts.
type Weights = &'static [(&'static str, u32)];

/// The kinds of training, in the order of the game's page, each with what it is about.
pub const TRAINING: [(&str, Weights); 9] = [
    ("attacking_tactical", &[("attacking", 6), ("tactical", 3)]),
    ("attacking_technical", &[("attacking", 6), ("technical", 3)]),
    ("defending_tactical", &[("defending", 6), ("tactical", 3)]),
    ("defending_technical", &[("defending", 6), ("technical", 3)]),
    ("possession_tactical", &[("tactical", 6), ("possession", 3)]),
    ("possession_technical", &[("technical", 6), ("possession", 3)]),
    ("goalkeeping", &[("goalkeeping", 9)]),
    ("fitness", &[("fitness", 9)]),
    ("set_pieces", &[("set_pieces", 6), ("tactical_knowledge", 3)]),
];

/// The attributes that count for every kind of training, twice each.
const ALWAYS: [&str; 3] = ["determination", "authority", "motivating"];

/// The points of half a star, and the most half stars there are.
const HALF_STAR: u32 = 30;
const MOST_HALF_STARS: u32 = 10;

/// The most points a kind of training gives: every attribute at 20.
const MOST_POINTS: u32 = 300;

/// The jobs the game weighs the attributes for, by contract code; those it weighs the same way are together. The two of
/// a goalkeeping coach's ratings that the game keeps to itself are left out.
const JOBS: [(&[u8], Weights); 14] = [
    (
        &[16],
        &[
            ("judging_ability", 4),
            ("people_management", 4),
            ("motivating", 4),
            ("tactical_knowledge", 4),
            ("determination", 3),
            ("judging_potential", 3),
            ("attacking", 3),
            ("defending", 3),
            ("possession", 3),
            ("technical", 3),
            ("tactical", 3),
            ("negotiating", 3),
            ("judging_staff", 3),
        ],
    ),
    (
        &[20],
        &[
            ("judging_ability", 4),
            ("people_management", 4),
            ("motivating", 4),
            ("determination", 3),
            ("judging_potential", 3),
            ("tactical_knowledge", 3),
            ("attacking", 2),
            ("defending", 2),
            ("possession", 2),
            ("technical", 2),
            ("tactical", 2),
            ("negotiating", 1),
            ("judging_staff", 1),
        ],
    ),
    (
        &[2],
        &[
            ("attacking", 4),
            ("defending", 4),
            ("possession", 4),
            ("technical", 4),
            ("tactical", 4),
            ("judging_ability", 3),
            ("judging_potential", 3),
            ("determination", 2),
            ("motivating", 2),
            ("people_management", 1),
            ("tactical_knowledge", 1),
            ("fitness", 1),
            ("negotiating", 1),
            ("judging_staff", 1),
        ],
    ),
    (
        &[34],
        &[
            ("goalkeeping", 4),
            ("motivating", 3),
            ("determination", 2),
            ("judging_ability", 2),
            ("judging_potential", 2),
            ("people_management", 2),
            ("possession", 2),
            ("tactical_knowledge", 1),
        ],
    ),
    (&[26], &[("fitness", 4), ("motivating", 3), ("determination", 2), ("people_management", 2)]),
    (
        &[22],
        &[
            ("set_pieces", 4),
            ("determination", 2),
            ("motivating", 2),
            ("tactical", 2),
            ("people_management", 1),
            ("technical", 1),
        ],
    ),
    (&[60, 62, 58], &[("data_analysis", 4), ("judging_ability", 3), ("determination", 2), ("tactical_knowledge", 2)]),
    (
        &[12, 50],
        &[
            ("physiotherapy", 4),
            ("determination", 2),
            ("people_management", 2),
            ("motivating", 2),
            ("sports_science", 2),
            ("judging_staff", 2),
            ("negotiating", 1),
        ],
    ),
    (
        &[48, 40],
        &[
            ("sports_science", 4),
            ("determination", 2),
            ("people_management", 2),
            ("motivating", 2),
            ("physiotherapy", 2),
            ("fitness", 2),
        ],
    ),
    (
        &[14, 44],
        &[
            ("judging_ability", 4),
            ("judging_potential", 4),
            ("tactical_knowledge", 4),
            ("determination", 2),
            ("judging_staff", 2),
            ("negotiating", 1),
        ],
    ),
    (
        &[64],
        &[
            ("judging_ability", 4),
            ("judging_potential", 4),
            ("judging_staff", 3),
            ("determination", 2),
            ("people_management", 2),
            ("motivating", 2),
            ("attacking", 2),
            ("defending", 2),
            ("possession", 2),
            ("technical", 2),
            ("tactical", 2),
            ("negotiating", 2),
            ("tactical_knowledge", 1),
            ("fitness", 1),
        ],
    ),
    (
        &[86],
        &[
            ("judging_ability", 4),
            ("judging_potential", 4),
            ("people_management", 4),
            ("motivating", 3),
            ("determination", 2),
            ("tactical_knowledge", 2),
        ],
    ),
    (
        &[88],
        &[
            ("negotiating", 4),
            ("judging_staff", 4),
            ("judging_ability", 3),
            ("judging_potential", 3),
            ("people_management", 3),
            ("determination", 2),
            ("motivating", 2),
            ("attacking", 2),
            ("defending", 2),
            ("possession", 2),
            ("technical", 2),
            ("tactical", 2),
            ("tactical_knowledge", 1),
            ("fitness", 1),
        ],
    ),
    (
        &[10],
        &[
            ("judging_ability", 4),
            ("judging_potential", 4),
            ("people_management", 4),
            ("negotiating", 4),
            ("judging_staff", 4),
            ("determination", 2),
            ("motivating", 2),
            ("tactical_knowledge", 1),
        ],
    ),
];

/// How good someone is at the kind of training `kind`, 0 to 100: `shown` tells his attributes as the game shows them.
/// The game's points for it out of the most there are.
pub fn training_rating(kind: &str, shown: impl Fn(&str) -> u8) -> f32 {
    100.0 * training_points(kind, shown) as f32 / MOST_POINTS as f32
}

fn training_points(kind: &str, shown: impl Fn(&str) -> u8) -> u32 {
    let Some((_, about)) = TRAINING.iter().find(|(key, _)| *key == kind) else {
        return 0;
    };
    let own: u32 = about.iter().map(|&(key, weight)| weight * u32::from(shown(key))).sum();
    own + ALWAYS.iter().map(|key| 2 * u32::from(shown(key))).sum::<u32>()
}

/// The half stars, 1 to 10, that a `rating` of [`training_rating`] comes to.
pub fn half_stars(rating: f32) -> u8 {
    let points = (rating * MOST_POINTS as f32 / 100.0).round() as u32;
    (points / HALF_STAR + 1).min(MOST_HALF_STARS) as u8
}

/// The half stars, 1 to 10, someone has for each kind of [`TRAINING`] he takes alone: `shown` tells his attributes as
/// the game shows them, 1 to 20.
pub fn coaching_stars(shown: impl Fn(&str) -> u8) -> BTreeMap<&'static str, u8> {
    TRAINING.iter().map(|&(kind, _)| (kind, half_stars(training_rating(kind, &shown)))).collect()
}

/// How well someone suits the job with contract code `job`, 0 to 100, by the game's own weights: `shown` tells his
/// attributes as the game shows them, 1 to 20. None for a job the game does not weigh, such as the board's or a
/// doctor's.
pub fn job_rating(job: u8, shown: impl Fn(&str) -> u8) -> Option<f32> {
    let (_, weights) = JOBS.iter().find(|(jobs, _)| jobs.contains(&job))?;
    let (mut sum, mut total) = (0, 0);
    for &(key, weight) in *weights {
        sum += weight * u32::from(shown(key));
        total += weight;
    }
    Some(5.0 * sum as f32 / total as f32)
}

/// Whether the game asks the same of someone in the jobs `a` and `b`, such as a physio and the head of them.
pub(crate) fn alike(a: u8, b: u8) -> bool {
    a == b || JOBS.iter().any(|(jobs, _)| jobs.contains(&a) && jobs.contains(&b))
}

/// The jobs someone suits, with how well, 0 to 100, the best first: one of those the game weighs the same way.
pub fn job_ratings(shown: impl Fn(&str) -> u8) -> Vec<(u8, u8)> {
    let mut ratings: Vec<(u8, u8)> =
        JOBS.iter().filter_map(|(jobs, _)| Some((jobs[0], job_rating(jobs[0], &shown)?.round() as u8))).collect();
    ratings.sort_by_key(|&(_, rating)| std::cmp::Reverse(rating));
    ratings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::STAFF_ATTRIBUTE_GROUPS;

    #[test]
    fn the_stars_are_the_game_s() {
        // As measured in the game: 241 points were four and a half stars, 179 three.
        let stars = |points: u32| half_stars(100.0 * points as f32 / MOST_POINTS as f32);
        assert_eq!((stars(241), stars(179)), (9, 6));
        assert_eq!([0, 29, 30, 239, 240, 269, 270, MOST_POINTS].map(stars), [1, 1, 2, 8, 9, 9, 10, 10]);
        // Fitness is all of it: 9 × 17, and twice 15, 14 and 12 make 235, four stars.
        let shown = |key: &str| match key {
            "fitness" => 17,
            "determination" => 15,
            "authority" => 14,
            "motivating" => 12,
            _ => 1,
        };
        let stars = coaching_stars(shown);
        assert_eq!((stars["fitness"], stars["goalkeeping"], stars.len()), (8, 4, 9));
        assert_eq!(training_rating("fitness", |_| 20), 100.0);
    }

    #[test]
    fn a_job_is_rated_by_what_the_game_asks_of_it() {
        assert_eq!(job_rating(16, |_| 20), Some(100.0));
        assert_eq!(job_rating(46, |_| 20), None, "a doctor's");
        // A physio of 18 for physiotherapy and 10 for the rest: (4 × 18 + 11 × 10) / 15 × 5.
        let physio = |key: &str| if key == "physiotherapy" { 18 } else { 10 };
        assert_eq!(job_rating(12, physio).map(f32::round), Some(61.0));
        assert_eq!(job_rating(12, physio), job_rating(50, physio));
        assert_eq!(job_ratings(physio)[0], (12, 61));
        assert!(alike(14, 44) && alike(2, 2) && !alike(2, 20));
    }

    #[test]
    fn every_measure_is_of_attributes_the_editor_knows() {
        let known: Vec<&str> = STAFF_ATTRIBUTE_GROUPS.iter().flat_map(|(_, keys)| keys.iter().copied()).collect();
        for (kind, about) in TRAINING {
            assert_eq!(about.iter().map(|(_, weight)| weight).sum::<u32>(), 9, "{kind}");
            assert!(about.iter().all(|(key, _)| known.contains(key)), "{kind}");
        }
        assert!(ALWAYS.iter().all(|key| known.contains(key)));
        for (jobs, weights) in JOBS {
            assert!(jobs.iter().all(|&job| crate::post_of(job).is_some()), "{jobs:?}");
            assert!(weights.iter().all(|(key, _)| known.contains(key)), "{jobs:?}");
        }
    }
}
