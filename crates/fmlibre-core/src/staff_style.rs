//! How a member of staff works: the football he plays and how he runs a team, the formations he prefers, what he wants of
//! set pieces, what he coaches most, and the jobs he would like; and the seven traits the game keeps of a human manager.
//!
//! All of it is bytes of his object, which the game's own code names (docs/recon/fm27-staff.md). His profile in the game
//! shows the first formation with the ball and without it and his set pieces; the ratings it keeps to itself, as it does a
//! player's hidden attributes. A human manager has the traits instead: his ratings and formations stand at nothing, as
//! the tactic he sets says how he plays.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::profile::StaffStyleLayout;
use crate::session::Session;
use crate::staff::StaffSummary;
use crate::staff_move::{DIRECTOR_OF_FOOTBALL, MANAGER};

/// The ratings of how he works, 1 to 20, in the order to show them: the football he plays, and how he runs a team.
pub const STYLE_GROUPS: &[(&str, &[&str])] = &[
    (
        "football",
        &[
            "attacking",
            "directness",
            "tempo",
            "width",
            "depth",
            "pressing",
            "marking",
            "offside",
            "sitting_back",
            "free_roles",
            "fluidity",
            "flexibility",
            "playmaker",
            "substitutions",
            "squad_rotation",
        ],
    ),
    (
        "running",
        &[
            "buying_players",
            "business",
            "resources",
            "interference",
            "patience",
            "mind_games",
            "hard_training",
            "coaching_technique",
        ],
    ),
];

/// The last code of what someone coaches most: 0 nothing, 1 everything, 2 goalkeeping, 3 fitness, 4 attacking,
/// 5 defending, 6 tactics, 7 technique, 8 possession and 9 set pieces.
pub const MOST_FOCUS: u8 = 9;

/// The formations he prefers, in the order the game keeps them: those with the ball, then those without it.
pub const PREFERRED_FORMATIONS: [&str; 8] =
    ["first", "second", "defensive", "attacking", "first_out", "second_out", "defensive_out", "attacking_out"];

/// The codes of the formations the game's staff prefer with the ball and without it. By the names it gives them:
/// 0x03 4-4-2, 0x04 4-3-3 DM Wide, 0x07 4-4-2 Diamond Narrow, 0x16 4-4-2 2DM, 0x1B 4-3-2-1 DM AM Narrow, 0x1C 4-2-4 DM
/// Wide, 0x1D 4-2-3-1 DM AM Wide, 0x1E 5-3-2 DM WB, 0x20 4-1-4-1 DM, 0x21 4-4-1-1 2DM, 0x23 5-2-3 DM Wide, 0x3E 4-2-2-2
/// DM AM Narrow, 0x3F 5-2-2-1 DM AM, 0x40 5-2-1-2 DM AM, 0x41 3-2-5 DM 2AM Wide and 0x45 5-3-2 DM Narrow. 0x44, held by
/// a handful, has the name of 0x23 and is not offered.
const WITH_THE_BALL: [i64; 14] = [0x04, 0x1D, 0x1C, 0x03, 0x07, 0x16, 0x1B, 0x3E, 0x23, 0x1E, 0x3F, 0x40, 0x41, 0x45];
const WITHOUT_THE_BALL: [i64; 14] =
    [0x16, 0x04, 0x21, 0x20, 0x07, 0x1B, 0x3E, 0x1D, 0x1E, 0x23, 0x3F, 0x40, 0x45, 0x41];

/// What he wants of set pieces, in the order the game keeps them: how the ball is delivered (0 inswinging, 1
/// outswinging), which posts are defended (0 neither, 1 the near one, 2 both), where the delivery goes (0 the near post,
/// 1 the middle, 2 the far post), the marking (0 zonal, 1 balanced, 2 tight), how many attack (0 few, against the break,
/// 1 balanced, 2 many) and defend one (0 many, 1 balanced, 2 few, for the counter attack), and the defensive line (0
/// high, 1 balanced, 2 in the box).
pub const SET_PIECES: [&str; 7] = ["delivery", "posts", "target", "marking", "attackers", "defenders", "line"];

/// What the game says of a human manager, 0 to 100, in the order it keeps it.
pub const MANAGER_TRAITS: [&str; 7] =
    ["finances", "discipline", "loyalty", "consistency", "domestic_players", "hands_on", "media"];

/// The jobs a member of staff can like best, by their contract codes; 0 for none.
pub const PREFERRED_JOBS: [u8; 26] = [
    0,
    MANAGER,
    20, // Assistant Coach
    2,  // Coach
    34, // Goalkeeping Coach
    26, // Fitness Coach
    22, // Set Piece Coach
    64, // Head of Youth Development
    62, // Head Performance Analyst
    60, // Performance Analyst
    50, // Head Physio
    12, // Physio
    40, // Head of Sports Science
    48, // Sports Scientist
    38, // Chief Doctor
    46, // Doctor
    44, // Chief Scout
    14, // Scout
    58, // Recruitment Analyst
    86, // Loan Manager
    88, // Technical Director
    DIRECTOR_OF_FOOTBALL,
    6,  // Director
    4,  // Chairperson
    70, // President
    66, // Owner
];

/// How a member of staff works, as his profile shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StaffStyle {
    /// The ratings of [`STYLE_GROUPS`], 1 to 20.
    pub ratings: BTreeMap<String, u8>,
    /// What he coaches most, up to [`MOST_FOCUS`].
    pub coaching_focus: u8,
    /// The jobs he would like best and next best, by their contract codes; 0 for none.
    pub preferred_jobs: [u8; 2],
    /// The codes of the formations he prefers, in [`PREFERRED_FORMATIONS`] order; 0 for none.
    pub formations: [u8; 8],
    /// What he wants of set pieces, in [`SET_PIECES`] order.
    pub set_pieces: [u8; 7],
}

/// The codes the formation at `place` of [`PREFERRED_FORMATIONS`] takes.
pub(crate) fn formation_codes(place: usize) -> &'static [i64] {
    if place < 4 { &WITH_THE_BALL } else { &WITHOUT_THE_BALL }
}

/// The codes the wish at `place` of [`SET_PIECES`] takes.
pub(crate) fn set_piece_codes(place: usize) -> &'static [i64] {
    if place == 0 { &[0, 1] } else { &[0, 1, 2] }
}

impl Session {
    /// How `member` works; None for a human manager, and where the layout does not place it.
    pub fn staff_style(&self, member: &StaffSummary) -> fmlibre_mem::Result<Option<StaffStyle>> {
        let Some(style) = self.layout.staff.style.as_ref().filter(|_| !member.is_human) else {
            return Ok(None);
        };
        let bytes = self.process.read_bytes(member.address, self.layout.staff.person_block as usize)?;
        Ok(Some(style_in(style, &bytes)))
    }

    /// The game's word on the human manager `member`, by [`MANAGER_TRAITS`] key; None for anyone else, and where the
    /// layout does not place it.
    pub fn manager_traits(&self, member: &StaffSummary) -> fmlibre_mem::Result<Option<BTreeMap<&'static str, u8>>> {
        let Some(style) = self.layout.staff.style.as_ref().filter(|_| member.is_human) else {
            return Ok(None);
        };
        let held = self.process.read_bytes(member.address + style.manager_traits, MANAGER_TRAITS.len())?;
        Ok(Some(MANAGER_TRAITS.into_iter().zip(held).collect()))
    }
}

/// How the member of staff whose object starts with `bytes` works.
fn style_in(style: &StaffStyleLayout, bytes: &[u8]) -> StaffStyle {
    let at = |offset: u64| bytes[offset as usize];
    StaffStyle {
        ratings: style.ratings.iter().map(|(key, &offset)| (key.clone(), at(offset))).collect(),
        coaching_focus: at(style.coaching_focus),
        preferred_jobs: [at(style.preferred_job), at(style.second_job)],
        formations: std::array::from_fn(|place| at(style.formations + place as u64)),
        set_pieces: std::array::from_fn(|place| at(style.set_pieces + place as u64)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layout_places_every_rating_before_the_person_block() {
        let staff = crate::profile::windows_layout().staff;
        let style = staff.style.expect("the Windows layout places the style");
        let mut grouped: Vec<&str> = STYLE_GROUPS.iter().flat_map(|(_, keys)| keys.iter().copied()).collect();
        grouped.sort_unstable();
        assert_eq!(grouped, style.ratings.keys().map(String::as_str).collect::<Vec<_>>());
        // The game keeps them in one run, and none is an attribute's byte.
        for offset in style.ratings.values() {
            assert!((0x10..0x2A).contains(offset), "{offset:#x}");
            assert!(!staff.attributes.values().chain(staff.ratings.values()).any(|other| other == offset));
        }
        for offset in [style.formations + 8, style.set_pieces + 7, style.coaching_focus, style.second_job] {
            assert!(offset <= staff.person_block, "{offset:#x} does not move with the person block");
        }
    }

    #[test]
    fn a_style_reads_where_the_game_keeps_it() {
        let layout = crate::profile::windows_layout().staff;
        let style = layout.style.as_ref().expect("the Windows layout places the style");
        // Pep Guardiola on the save of July 2027: patient short passing, a high line and much pressing.
        let mut bytes = vec![0u8; layout.person_block as usize];
        for (offset, value) in [(0x10, 15), (0x13, 5), (0x1A, 19), (0x23, 6), (0x25, 19), (0x27, 16)] {
            bytes[offset] = value;
        }
        bytes[0xDE..0xF5].copy_from_slice(&[
            0x10, 0x04, 0x1D, 0x04, 0x04, 0x20, 0x16, 0x16, 0x16, 0x10, 0xFF, 0x07, 0x01, 0x01, 0x03, 0xB4, 0x01, 0x01,
            0x02, 0x02, 0x02, 0x00, 0x00,
        ]);
        let read = style_in(style, &bytes);
        for (key, value) in [("attacking", 15), ("directness", 5), ("pressing", 19), ("depth", 6), ("flexibility", 19)]
        {
            assert_eq!(read.ratings[key], value, "{key}");
        }
        assert_eq!((read.coaching_focus, read.preferred_jobs), (7, [16, 16]));
        assert_eq!(read.formations, [0x04, 0x1D, 0x04, 0x04, 0x20, 0x16, 0x16, 0x16]);
        assert_eq!(read.set_pieces, [1, 1, 2, 2, 2, 0, 0]);
    }

    #[test]
    fn a_formation_is_offered_once_and_a_job_by_a_name() {
        for codes in [WITH_THE_BALL, WITHOUT_THE_BALL] {
            let once: std::collections::BTreeSet<i64> = codes.into_iter().collect();
            assert_eq!(once.len(), codes.len());
        }
        for job in PREFERRED_JOBS.into_iter().skip(1) {
            assert!(crate::job_name(job).is_some(), "{job}");
        }
    }
}
