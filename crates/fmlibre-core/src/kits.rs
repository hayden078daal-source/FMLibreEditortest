//! What a club plays in, and its own two colours, which the game writes its name in and on.
//!
//! The record a club points at as a team container keeps a list of pointers to records of 0x28 bytes (see
//! `club_records.rs`), one for each part of each kit: the shirt, the shorts and the socks of the home, the away and the
//! third kit, an outfield player's and a goalkeeper's, and two more for each kit that say what the game writes numbers
//! and names in on its lists. Each holds five colours, laid out as the club's own two are: the second one, which a
//! pattern is drawn in, the main one, the trim, the number and its outline; then the pattern, the season it is for (0
//! for any) and which part of which kit it is. All 286,645 records of the 26,624 clubs of a save that have kits were
//! like that (docs/recon/fm27-club-records.md). The game draws a changed colour as soon as it shows the kit again; a
//! club with an official kit, a picture of its own, keeps wearing that.
//!
//! Colours are changed where they are. What had the same colour as the one changed goes along with it: a trim in the
//! shirt's colour, the numbers on the game's lists. 66 clubs have a kit for the season their career began in besides the
//! one for any: both get the colours, so that it does not matter which of them the game takes. A save keeps the upper
//! five bits of each channel of a kit's colour (white comes back as F8F8F8), so those are what is written; the club's
//! own two are kept whole.

use serde::{Deserialize, Serialize};

use crate::club_records::{ClubList, ClubRecordSet, Held, put, u16_in, word_patches};
use crate::clubs::{ClubColours, attendance_record, colour_of, read_colours};
use crate::date::FmDate;
use crate::edit::Target;
use crate::session::Session;
use crate::transfer::{MoveError, Patches};

/// The five colours of a record, each of 4 bytes, and the places of those the editor sets.
const COLOURS: usize = 5;
const SECOND: usize = 0;
const MAIN: usize = 1;
const NUMBER: usize = 3;

/// Where a record has the season it is for, its kit, its part, how many-th of several alike it is, and its side.
const YEAR: usize = 0x20;
const KIT: usize = 0x22;
const PART: usize = 0x23;
const NTH: usize = 0x24;
const OUTFIELD: usize = 0x25;

/// The kits: home, away and third.
const KITS: u8 = 3;

/// The parts of a kit, by the low four bits of their number: the shirt, the two of the game's lists, the shorts and the
/// socks.
const SHIRT: u8 = 1;
const LISTS: [u8; 2] = [2, 3];
const SHORTS: u8 = 4;
const SOCKS: u8 = 5;

/// A part of a kit as the app shows it; colours are 0xRRGGBB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KitPart {
    pub id: u64,
    /// 0 the home kit, 1 the away one, 2 the third.
    pub kit: u8,
    /// A goalkeeper's.
    pub goalkeeper: bool,
    /// 1 the shirt, 4 the shorts, 5 the socks.
    pub part: u8,
    pub main: u32,
    pub second: u32,
    /// The number on a shirt.
    pub number: u32,
}

/// A club's kits and its own two colours.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClubKits {
    pub colours: Option<ClubColours>,
    pub parts: Vec<KitPart>,
}

/// The colours a part of a kit is to have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KitColours {
    pub id: u64,
    pub main: u32,
    pub second: u32,
    pub number: u32,
}

/// The new colours of a club and its kits: only those that change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KitEdit {
    pub colours: Option<ClubColours>,
    pub parts: Vec<KitColours>,
}

/// The colour at `place` of a record.
fn colour_in(bytes: &[u8], place: usize) -> Option<u32> {
    colour_of(bytes[4 * place..4 * place + 4].try_into().expect("4 bytes"))
}

fn part_of(bytes: &[u8]) -> u8 {
    bytes[PART] & 0x0F
}

/// Whether two records are of the same side's same kit.
fn same_kit(a: &[u8], b: &[u8]) -> bool {
    a[KIT] == b[KIT] && (a[OUTFIELD] == 0) == (b[OUTFIELD] == 0)
}

/// Whether the record reads as a part of a kit.
fn is_part(bytes: &[u8]) -> bool {
    bytes[KIT] < KITS && (0..COLOURS).all(|place| colour_in(bytes, place).is_some())
}

fn kit_part(held: &Held) -> Option<KitPart> {
    let bytes = &held.bytes;
    Some(KitPart {
        id: held.at,
        kit: bytes[KIT],
        goalkeeper: bytes[OUTFIELD] == 0,
        part: part_of(bytes),
        main: colour_in(bytes, MAIN)?,
        second: colour_in(bytes, SECOND)?,
        number: colour_in(bytes, NUMBER)?,
    })
}

/// The year the season of `today` began in, as the game writes it on a kit for one season.
fn season_of(today: FmDate) -> u16 {
    if today.month >= 7 { today.year } else { today.year - 1 }
}

/// The parts of the kits, each once: the first of several alike, and the one for the season being played, when there is
/// one, before the one for any.
fn shown_parts(held: &[Held], today: Option<FmDate>) -> Vec<KitPart> {
    let season = today.map(season_of);
    let order = |held: &Held| {
        let year = u16_in(&held.bytes, YEAR);
        (if Some(year) == season { 0 } else { 1 + u8::from(year != 0) }, held.bytes[NTH])
    };
    let mut shown: Vec<&Held> = Vec::new();
    for one in held.iter().filter(|held| [SHIRT, SHORTS, SOCKS].contains(&part_of(&held.bytes))) {
        let alike =
            |other: &&mut &Held| same_kit(&one.bytes, &other.bytes) && part_of(&one.bytes) == part_of(&other.bytes);
        match shown.iter_mut().find(alike) {
            Some(other) if order(one) < order(other) => *other = one,
            Some(_) => {}
            None => shown.push(one),
        }
    }
    let mut parts: Vec<KitPart> = shown.into_iter().filter(|held| is_part(&held.bytes)).filter_map(kit_part).collect();
    parts.sort_by_key(|part| (part.goalkeeper, part.kit, part.part));
    parts
}

/// The four bytes of a colour, as the game keeps it.
fn bytes_of(colour: u32) -> [u8; 4] {
    let [_, red, green, blue] = colour.to_be_bytes();
    [blue, green, red, 0xFF]
}

/// What a save keeps of a kit's colour.
fn kept(colour: u32) -> u32 {
    colour & 0xF8_F8F8
}

/// The writes that give the parts `edits` name their colours, and what had the old ones the new.
fn kit_patches(held: &[Held], edits: &[KitColours]) -> Result<Patches, MoveError> {
    let mut after: Vec<Vec<u8>> = held.iter().map(|held| held.bytes.clone()).collect();
    for edit in edits {
        let of = held.iter().find(|held| held.at == edit.id).ok_or(MoveError::GoneRecord)?;
        let was = kit_part(of).filter(|_| is_part(&of.bytes)).ok_or(MoveError::GoneRecord)?;
        let turned =
            [(MAIN, was.main, edit.main), (SECOND, was.second, edit.second), (NUMBER, was.number, edit.number)];
        if turned.iter().any(|&(_, _, colour)| colour > 0xFF_FFFF) {
            return Err(MoveError::BadRecord);
        }
        let turned = turned.map(|(place, was, colour)| (place, was, if colour == was { was } else { kept(colour) }));
        for (other, bytes) in held.iter().zip(&mut after) {
            let part = part_of(&other.bytes);
            let goes_along = part == was.part || (was.part == SHIRT && LISTS.contains(&part));
            if !goes_along || !same_kit(&of.bytes, &other.bytes) || !is_part(&other.bytes) {
                continue;
            }
            for place in 0..COLOURS {
                let old = colour_in(&other.bytes, place);
                if let Some((_, _, new)) = turned.iter().find(|(_, was, _)| Some(*was) == old) {
                    put(bytes, 4 * place, bytes_of(*new));
                }
            }
            // The part itself has what was asked, for whichever season, also where two of its colours were the same.
            if part == was.part && other.bytes[NTH] == of.bytes[NTH] {
                for (place, _, colour) in turned {
                    put(bytes, 4 * place, bytes_of(colour));
                }
            }
        }
    }
    let mut patches = Patches::default();
    for (held, after) in held.iter().zip(&after) {
        word_patches(held.at, &held.bytes, after, &mut patches);
    }
    Ok(patches)
}

impl Session {
    /// The kits of the club and its own two colours: None where the layout does not place them, or the club has none.
    pub fn club_kits(&self, club: &Target) -> Result<Option<ClubKits>, MoveError> {
        if self.layout.club.records.is_none() {
            return Ok(None);
        }
        let Some(record) = attendance_record(&self.process, &self.layout, club.address) else {
            return Ok(None);
        };
        let held = self.held_records(ClubList::Kits, club)?;
        let parts = shown_parts(&held, self.game_date());
        let colours = read_colours(&self.process, &self.layout, record);
        Ok((!parts.is_empty() || colours.is_some()).then_some(ClubKits { colours, parts }))
    }

    /// Gives the club's kits, and the club itself, the colours of `edit`.
    pub fn set_club_kits(&self, club: &Target, edit: &KitEdit) -> Result<ClubRecordSet, MoveError> {
        let held = self.held_records(ClubList::Kits, club)?;
        let mut patches = kit_patches(&held, &edit.parts)?;
        if let Some(colours) = edit.colours {
            self.colour_patches(club, colours, &mut patches)?;
        }
        self.change_records(ClubList::Kits, 0, patches)
    }

    /// The writes that give the club its own two colours.
    fn colour_patches(&self, club: &Target, colours: ClubColours, patches: &mut Patches) -> Result<(), MoveError> {
        let c = &self.layout.club;
        let (foreground, background) = c.foreground_colour.zip(c.background_colour).ok_or(MoveError::NoPeople)?;
        let record = attendance_record(&self.process, &self.layout, club.address).ok_or(MoveError::NoPeople)?;
        read_colours(&self.process, &self.layout, record).ok_or(MoveError::NoPeople)?;
        for (at, colour) in [(foreground, colours.foreground), (background, colours.background)] {
            if colour > 0xFF_FFFF {
                return Err(MoveError::BadRecord);
            }
            patches.push(record + at, self.process.read_bytes(record + at, 4)?, bytes_of(colour));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLARET: u32 = 0x40_0020;
    const SKY: u32 = 0x20_A0C0;
    const WHITE: u32 = 0xF8_F8F8;

    /// A record of a kit's part: second, main, trim, number, outline.
    fn part(at: u64, colours: [u32; 5], [kit, part, nth, outfield]: [u8; 4], year: u16) -> Held {
        let mut bytes = vec![0; ClubList::Kits.size()];
        for (place, colour) in colours.into_iter().enumerate() {
            put(&mut bytes, 4 * place, bytes_of(colour));
        }
        put(&mut bytes, YEAR, year.to_le_bytes());
        bytes[KIT..=OUTFIELD].copy_from_slice(&[kit, part, nth, outfield]);
        Held { at, bytes }
    }

    /// West Ham's home kit: a claret shirt with sky blue sleeves and white numbers, white shorts, or sky blue ones, and
    /// white socks.
    fn west_ham() -> Vec<Held> {
        vec![
            part(0x100, [SKY, CLARET, CLARET, WHITE, CLARET], [0, SHIRT, 0, 1], 0),
            part(0x200, [SKY, CLARET, CLARET, 0, 0], [0, 3, 0, 1], 0),
            part(0x300, [WHITE, CLARET, SKY, WHITE, 0], [0, 2, 0, 1], 0),
            part(0x400, [0x38_9848, 0x38_9848, 0x38_9848, WHITE, 0], [0, SHIRT, 0, 0], 0),
            part(0x500, [0x70_3040, SKY, SKY, 0, 0], [0, SHORTS, 2, 1], 0),
            part(0x600, [0x70_3040, WHITE, WHITE, 0, 0], [0, SHORTS, 0, 1], 0),
            part(0x700, [0x98_B0D0, WHITE, 0x70_3040, 0, 0], [0, SOCKS, 0, 1], 0),
            part(0x800, [CLARET, WHITE, WHITE, CLARET, WHITE], [1, SHIRT | 0x20, 0, 1], 0),
        ]
    }

    /// The five colours of the record at `id` once `patches` are written.
    fn colours_after(held: &[Held], patches: &Patches, id: u64) -> Vec<u32> {
        let mut bytes = held.iter().find(|held| held.at == id).expect("a record").bytes.clone();
        for patch in patches.0.iter().filter(|patch| (id..id + 0x28).contains(&patch.address)) {
            let at = (patch.address - id) as usize;
            bytes[at..at + patch.after.len()].copy_from_slice(&patch.after);
        }
        (0..COLOURS).map(|place| colour_in(&bytes, place).expect("a colour")).collect()
    }

    #[test]
    fn a_colour_is_kept_as_the_game_keeps_it() {
        assert_eq!(bytes_of(0x20A0C0), [0xC0, 0xA0, 0x20, 0xFF]);
        assert_eq!(colour_in(&west_ham()[0].bytes, SECOND), Some(SKY));
    }

    #[test]
    fn each_part_is_shown_once() {
        let today = FmDate { year: 2027, month: 6, day: 30 };
        let parts = shown_parts(&west_ham(), Some(today));
        let keys: Vec<_> = parts.iter().map(|part| (part.id, part.kit, part.goalkeeper, part.part)).collect();
        assert_eq!(
            keys,
            [
                (0x100, 0, false, 1),
                (0x600, 0, false, 4),
                (0x700, 0, false, 5),
                (0x800, 1, false, 1),
                (0x400, 0, true, 1)
            ]
        );
        assert_eq!((parts[0].main, parts[0].second, parts[0].number), (CLARET, SKY, WHITE));
        // One for the season being played comes before the one for any, and that before one for another season.
        let years = [part(1, [0; 5], [0, 1, 0, 1], 2026), part(2, [0; 5], [0, 1, 1, 1], 0)];
        assert_eq!(shown_parts(&years, Some(today))[0].id, 1);
        assert_eq!(shown_parts(&years, Some(FmDate { month: 7, ..today }))[0].id, 2);
        assert_eq!(shown_parts(&years, None)[0].id, 2);
    }

    #[test]
    fn what_had_the_old_colour_goes_along() {
        let held = west_ham();
        let red = 0xC0_1010;
        let edit = KitColours { id: 0x100, main: red | 0x03_0705, second: SKY, number: WHITE };
        let patches = kit_patches(&held, &[edit]).unwrap();
        // The trim and the number's outline were claret too, and so were the lists' colours.
        assert_eq!(colours_after(&held, &patches, 0x100), [SKY, red, red, WHITE, red]);
        assert_eq!(colours_after(&held, &patches, 0x200), [SKY, red, red, 0, 0]);
        assert_eq!(colours_after(&held, &patches, 0x300), [WHITE, red, SKY, WHITE, 0]);
        // Nothing of the goalkeeper's shirt, the shorts, the socks or the away kit.
        assert!(patches.0.iter().all(|patch| patch.address < 0x400));
        // Nothing to change writes nothing, and neither does what a save would not keep.
        let same = KitColours { id: 0x100, main: CLARET, second: SKY, number: WHITE };
        assert!(kit_patches(&held, &[same]).unwrap().0.is_empty());
        assert!(kit_patches(&held, &[KitColours { number: 0xFF_FFFF, ..same }]).unwrap().0.is_empty());
        for bad in [KitColours { id: 0x999, ..same }, KitColours { main: 0x100_0000, ..same }] {
            assert!(kit_patches(&held, &[bad]).is_err());
        }
    }

    #[test]
    fn a_plain_shirt_gets_two_colours_in_every_season() {
        let green = 0x10_6010;
        let held = [part(0x100, [WHITE; 5], [0, 1, 0, 1], 0), part(0x200, [green; 5], [0, 1, 0, 1], 2026)];
        let edit = KitColours { id: 0x100, main: CLARET, second: SKY, number: 0 };
        let patches = kit_patches(&held, &[edit]).unwrap();
        assert_eq!(colours_after(&held, &patches, 0x100), [SKY, CLARET, CLARET, 0, CLARET]);
        assert_eq!(colours_after(&held, &patches, 0x200), [SKY, CLARET, green, 0, green]);
    }
}
