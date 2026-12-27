//! Whom the leagues of a nation take for a player of their own, and whom for a European.
//!
//! A squad rule on foreign players, or on those from outside the European Union, goes by two lists the game keeps of
//! each nation: the terms on which its leagues take a player for their own, and those on which they take him for a
//! European. A term names another nation, an agreement whose members it covers (the European Union, the European Free
//! Trade Association, or the one with the nations of Africa, the Caribbean and the Pacific, known by the town of
//! Cotonou), a continent or a region of the world, with the days it holds from and until. So Spain and France take a
//! Nigerian, a Moroccan and a Georgian for Europeans and Italy none of them; England takes a Scot and an Irishman for
//! its own.
//!
//! How the lists are asked is read from the game's code (Steam 27314995, `+0x123b5f0` and `+0x123b8f0`), as is that a
//! rule with an age in it (`non_eec_players_except_u23_in_squad`) leaves the Cotonou nations out. Counted so, every
//! squad the game had registered in LaLiga and Ligue 1 in July 2027 was within its limit.
//!
//! Everything here only reads memory.

use std::collections::HashMap;
use std::sync::Arc;

use fmlibre_mem::is_user_pointer;

use crate::date::FmDate;
use crate::profile::NationTermsLayout;
use crate::session::Session;
use crate::tables::heads;

/// The agreements that make a nation a European one, by the UIDs of the game's database: the European Union, the
/// European Economic Area and the European Free Trade Association.
const EUROPE: [u32; 3] = [1, 2, 6];

/// The agreement with the nations of Africa, the Caribbean and the Pacific.
const COTONOU: u32 = 3;

/// The United Kingdom's nations, and the two the game has for all of it: who is foreign there goes by their own terms
/// alone, whatever they take for European.
const BRITISH: [u32; 6] = [765, 785, 793, 801, 145_174, 219_003];

/// Whose nationality counts as a European one where the layout does not place the terms: the nations of the European
/// Union and of the European Economic Area, and Switzerland.
const EUROPEAN: [u32; 31] = [
    755, 757, 760, 761, 762, 763, 764, 766, 768, 769, 771, 772, 773, 774, 776, 777, 778, 779, 780, 782, 784, 786, 787,
    788, 789, 790, 794, 795, 796, 797, 798,
];

/// The most terms or agreements a nation is taken to have: France has 40 terms, a nation in the most agreements 3.
const MOST: u64 = 256;

/// What a nation's leagues take the people of one nation for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Standing {
    own: bool,
    european: bool,
    /// The same without the Cotonou agreement.
    european_but_cotonou: bool,
}

/// Whom the leagues of a nation take for a player of their own, and whom for a European, on the day they were read.
#[derive(Debug, Clone, Default)]
pub struct LeagueTerms {
    /// The nation, by UID.
    nation: u32,
    /// Whether any nationality counts as a European one there.
    europeans: bool,
    /// By the UID of each nation; none where the layout does not place the game's lists.
    standings: Option<HashMap<u32, Standing>>,
}

impl LeagueTerms {
    /// Whether these are the game's own, rather than what the editor takes a nation's leagues to go by without them.
    pub(crate) fn are_known(&self) -> bool {
        self.standings.is_some()
    }

    /// Whether the leagues tell Europeans from others at all: Türkiye's do not.
    pub fn tell_europeans(&self) -> bool {
        self.europeans
    }

    /// Whether a player of the nation `uid` is one of their own: he is foreign otherwise.
    pub fn is_own(&self, uid: u32) -> bool {
        match &self.standings {
            Some(standings) => uid == self.nation || standings.get(&uid).is_some_and(|standing| standing.own),
            None => uid == self.nation,
        }
    }

    /// Whether a player of the nation `uid` counts as a European; `cotonou` whether the nations of that agreement may.
    pub fn is_european(&self, uid: u32, cotonou: bool) -> bool {
        match &self.standings {
            Some(standings) => standings
                .get(&uid)
                .is_some_and(|standing| if cotonou { standing.european } else { standing.european_but_cotonou }),
            None => EUROPEAN.contains(&uid),
        }
    }

    /// The terms the leagues of `nation` have where the game's are not known.
    fn unknown(nation: u32) -> Self {
        Self { nation, europeans: EUROPEAN.contains(&nation), standings: None }
    }

    /// The terms of `league` as `own` and `european` have it, for each of `nations`.
    fn of(league: &NationRow, own: &[Party], european: &[Party], nations: &[NationRow]) -> Self {
        let standings: HashMap<u32, Standing> = nations
            .iter()
            .map(|his| {
                let standing = Standing {
                    own: !is_foreign(league, own, european, his),
                    european: is_european(league, european, his, true),
                    european_but_cotonou: is_european(league, european, his, false),
                };
                (his.uid, standing)
            })
            .collect();
        let europeans = standings.values().any(|standing| standing.european);
        Self { nation: league.uid, europeans, standings: Some(standings) }
    }

    /// Terms that take the nations `own` for their own and `european` for Europeans.
    #[cfg(test)]
    pub(crate) fn test(nation: u32, own: &[u32], european: &[u32]) -> Self {
        let standing = |uid: &u32| {
            let european = european.contains(uid);
            (*uid, Standing { own: own.contains(uid), european, european_but_cotonou: european })
        };
        let standings = own.iter().chain(european).map(standing).collect();
        Self { nation, europeans: !european.is_empty(), standings: Some(standings) }
    }
}

/// A nation of the game's database, with what the terms of others go by.
#[derive(Debug, Clone, Default)]
struct NationRow {
    at: u64,
    uid: u32,
    continent: u64,
    region: u64,
    /// The agreements it is in today, by UID.
    agreements: Vec<u32>,
}

impl NationRow {
    fn in_europe(&self) -> bool {
        self.agreements.iter().any(|agreement| EUROPE.contains(agreement))
    }
}

/// Whom a term covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Party {
    /// The nation, continent or region at an address.
    Nation(u64),
    Continent(u64),
    Region(u64),
    /// All but the nation at an address.
    Except(u64),
    /// The members of an agreement.
    Members(u32),
}

impl Party {
    fn covers(self, nation: &NationRow) -> bool {
        match self {
            Party::Nation(at) => at == nation.at,
            Party::Continent(at) => at == nation.continent,
            Party::Region(at) => at == nation.region,
            Party::Members(agreement) => nation.agreements.contains(&agreement),
            Party::Except(_) => false,
        }
    }
}

/// Whether a player of `his` nation is foreign to the leagues of `league`, whose terms are `own` and `european`.
fn is_foreign(league: &NationRow, own: &[Party], european: &[Party], his: &NationRow) -> bool {
    if league.at == his.at {
        return false;
    }
    if own.contains(&Party::Except(his.at)) {
        return true;
    }
    if own.iter().any(|party| party.covers(his)) {
        return false;
    }
    // Outside the union, a nation that takes someone for European does not take him for foreign: Serbia an Italian.
    let as_european = !european.is_empty() && !league.in_europe() && !BRITISH.contains(&league.uid);
    !(as_european && is_european(league, european, his, true))
}

/// Whether a player of `his` nation counts as a European to the leagues of `league`, whose terms for it are `european`.
fn is_european(league: &NationRow, european: &[Party], his: &NationRow, cotonou: bool) -> bool {
    if league.at == his.at || european.is_empty() {
        return league.in_europe() && his.in_europe();
    }
    if european.contains(&Party::Except(his.at)) && !his.in_europe() {
        return false;
    }
    european.iter().any(|party| party.covers(his) && (cotonou || *party != Party::Members(COTONOU)))
}

/// Terms read, for a day of the game.
pub(crate) type TermsOnDay = (Option<FmDate>, HashMap<u32, Arc<LeagueTerms>>);

impl Session {
    /// Whom the leagues of the nation `nation`, by UID, take for their own and for Europeans today: read once a day of
    /// the game.
    pub fn league_terms(&self, nation: u32) -> Arc<LeagueTerms> {
        let today = self.game_date();
        let mut held = self.league_terms.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if held.0 != today {
            *held = (today, HashMap::new());
        }
        if let Some(terms) = held.1.get(&nation) {
            return Arc::clone(terms);
        }
        let terms = Arc::new(self.read_terms(nation, today).unwrap_or_else(|| LeagueTerms::unknown(nation)));
        held.1.insert(nation, Arc::clone(&terms));
        terms
    }

    fn read_terms(&self, nation: u32, today: Option<FmDate>) -> Option<LeagueTerms> {
        let p = self.layout.nation.terms.as_ref()?;
        let nations = self.nation_rows(p, today)?;
        let league = nations.iter().find(|row| row.uid == nation)?;
        let own = self.parties(p, league.at + p.own, today)?;
        let european = self.parties(p, league.at + p.european, today)?;
        Some(LeagueTerms::of(league, &own, &european, &nations))
    }

    /// The nations of the game's database, with the agreements each is in on `today`.
    fn nation_rows(&self, p: &NationTermsLayout, today: Option<FmDate>) -> Option<Vec<NationRow>> {
        let uid = self.layout.nation.uid;
        let records = self.table("NATION")?;
        let head = [uid + 4, p.continent + 8, p.region + 8].into_iter().max()? as usize;
        let word = |bytes: &[u8], at: u64| u64::from_le_bytes(bytes[at as usize..][..8].try_into().expect("8 bytes"));
        let mut known: HashMap<u64, u32> = HashMap::new();
        let mut rows = Vec::with_capacity(records.len());
        for (bytes, &at) in heads(&self.process, &records, head).into_iter().zip(&records) {
            let Some(bytes) = bytes else {
                continue;
            };
            let mut agreements = Vec::new();
            for entry in self.entries(at + p.agreements, p.agreement_size)?.chunks_exact(p.agreement_size as usize) {
                let agreement = word(entry, 0);
                if is_user_pointer(agreement) && in_force(entry, p.agreement_from, p.agreement_until, today) {
                    let uid = match known.get(&agreement) {
                        Some(&uid) => uid,
                        None => {
                            *known.entry(agreement).or_insert(self.process.read_u32(agreement + p.agreement_uid).ok()?)
                        }
                    };
                    agreements.push(uid);
                }
            }
            let uid = u32::from_le_bytes(bytes[uid as usize..][..4].try_into().expect("4 bytes"));
            let (continent, region) = (word(&bytes, p.continent), word(&bytes, p.region));
            rows.push(NationRow { at, uid, continent, region, agreements });
        }
        Some(rows)
    }

    /// Whom the terms in force on `today` cover, of the list at `list`.
    fn parties(&self, p: &NationTermsLayout, list: u64, today: Option<FmDate>) -> Option<Vec<Party>> {
        let mut parties = Vec::new();
        for pointer in self.entries(list, 8)?.as_chunks::<8>().0 {
            let term = u64::from_le_bytes(*pointer);
            let bytes = self.process.read_bytes(term, p.term_size as usize).ok()?;
            if !in_force(&bytes, p.term_from, p.term_until, today) {
                continue;
            }
            let held = |at: u64| {
                let word = u64::from_le_bytes(bytes[at as usize..][..8].try_into().expect("8 bytes"));
                is_user_pointer(word).then_some(word)
            };
            // The first of them that is set is the one the game goes by.
            let party = held(p.term_nation)
                .map(Party::Nation)
                .or_else(|| held(p.term_continent).map(Party::Continent))
                .or_else(|| held(p.term_except).map(Party::Except))
                .or_else(|| held(p.term_region).map(Party::Region));
            parties.extend(match (party, held(p.term_agreement)) {
                (None, Some(agreement)) => {
                    Some(Party::Members(self.process.read_u32(agreement + p.agreement_uid).ok()?))
                }
                (party, _) => party,
            });
        }
        Some(parties)
    }

    /// The bytes of the list `(begin, end, capacity)` at `list`, of entries of `size` bytes.
    fn entries(&self, list: u64, size: u64) -> Option<Vec<u8>> {
        let (begin, end) = (self.process.read_u64(list).ok()?, self.process.read_u64(list + 8).ok()?);
        let bytes = end.checked_sub(begin)?;
        if bytes == 0 {
            return Some(Vec::new());
        }
        (is_user_pointer(begin) && bytes.is_multiple_of(size) && bytes / size <= MOST)
            .then(|| self.process.read_bytes(begin, bytes as usize).ok())
            .flatten()
    }
}

/// Whether what `bytes` hold is in force on `today`, by the days at `from` and `until`: a day that is not set ends
/// nothing.
fn in_force(bytes: &[u8], from: u64, until: u64, today: Option<FmDate>) -> bool {
    let day = |at: u64| {
        let half = |at: usize| u16::from_le_bytes(bytes[at..at + 2].try_into().expect("2 bytes"));
        FmDate::from_raw(half(at as usize), half(at as usize + 2))
    };
    today
        .is_none_or(|today| day(from).is_none_or(|from| from <= today) && day(until).is_none_or(|until| today <= until))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPAIN: u32 = 796;
    const ITALY: u32 = 776;
    const ENGLAND: u32 = 765;
    const SCOTLAND: u32 = 793;
    const SERBIA: u32 = 802;
    const NIGERIA: u32 = 38;
    const MOROCCO: u32 = 34;
    const BRAZIL: u32 = 1651;

    /// Seven nations: in the union, on the British Isles (region 1), in the Cotonou agreement, and in none.
    fn nations() -> Vec<NationRow> {
        let row = |uid: u32, region: u64, agreements: &[u32]| NationRow {
            at: u64::from(uid),
            uid,
            continent: 9,
            region,
            agreements: agreements.to_vec(),
        };
        vec![
            row(SPAIN, 2, &[1, 2]),
            row(ITALY, 2, &[1, 2]),
            row(ENGLAND, 1, &[]),
            row(SCOTLAND, 1, &[]),
            row(SERBIA, 3, &[]),
            row(NIGERIA, 4, &[3]),
            row(MOROCCO, 5, &[]),
            row(BRAZIL, 6, &[]),
        ]
    }

    fn terms(nation: u32, own: &[Party], european: &[Party]) -> LeagueTerms {
        let nations = nations();
        let league = nations.iter().find(|row| row.uid == nation).expect("one of them");
        LeagueTerms::of(league, own, european, &nations)
    }

    #[test]
    fn spain_takes_more_for_europeans_than_italy_does() {
        let morocco = Party::Nation(u64::from(MOROCCO));
        let spain = terms(SPAIN, &[], &[Party::Members(6), Party::Members(COTONOU), Party::Members(1), morocco]);
        assert!([SPAIN, ITALY, NIGERIA, MOROCCO].iter().all(|&uid| spain.is_european(uid, true)));
        assert!(![BRAZIL, ENGLAND].iter().any(|&uid| spain.is_european(uid, true)));
        // A rule with an age in it leaves the Cotonou nations out, not one Spain names itself.
        assert!(!spain.is_european(NIGERIA, false) && spain.is_european(MOROCCO, false));
        // All of them are foreign there but its own.
        assert!(spain.is_own(SPAIN) && !spain.is_own(ITALY) && spain.tell_europeans());

        let italy = terms(ITALY, &[], &[Party::Members(6), Party::Members(1)]);
        assert!(italy.is_european(SPAIN, true) && !italy.is_european(NIGERIA, true));
        assert!(!italy.is_european(MOROCCO, true));
    }

    #[test]
    fn who_is_not_foreign_by_a_nations_terms() {
        // England's own are those of its region; that it knows Europeans changes nothing for them.
        let england = terms(ENGLAND, &[Party::Region(1), Party::Members(4)], &[Party::Members(1)]);
        assert!(england.is_own(SCOTLAND) && !england.is_own(ITALY) && england.is_european(ITALY, true));
        // Serbia is not in the union: whom it takes for European is not foreign to it.
        let serbia = terms(SERBIA, &[], &[Party::Members(1)]);
        assert!(serbia.is_own(ITALY) && !serbia.is_own(BRAZIL));
        // Without terms only the nation's own are, and nobody is told for a European.
        let brazil = terms(BRAZIL, &[], &[]);
        assert!(brazil.is_own(BRAZIL) && !brazil.is_own(ITALY) && !brazil.tell_europeans());
        // One a term leaves out stays out, whatever the others say.
        let but_scots = terms(ENGLAND, &[Party::Region(1), Party::Except(u64::from(SCOTLAND))], &[]);
        assert!(!but_scots.is_own(SCOTLAND));
    }

    #[test]
    fn without_the_games_terms_the_union_is_the_editors() {
        let spain = LeagueTerms::unknown(SPAIN);
        assert!(!spain.are_known() && spain.tell_europeans());
        assert!(spain.is_european(ITALY, true) && !spain.is_european(NIGERIA, true));
        assert!(spain.is_own(SPAIN) && !spain.is_own(ITALY));
        assert!(!LeagueTerms::unknown(BRAZIL).tell_europeans());
    }

    #[test]
    fn a_term_holds_between_its_days() {
        let today = FmDate::from_number(20270712);
        let held = |from: (u16, u16), until: (u16, u16)| {
            let bytes: Vec<u8> =
                [from.0, from.1, until.0, until.1].iter().flat_map(|half| half.to_le_bytes()).collect();
            in_force(&bytes, 0, 4, today)
        };
        const NONE: (u16, u16) = (1, 1900);
        assert!(held(NONE, NONE));
        // Ukraine's until 30 June 2025, Albania's from 1 July 2022, and the first and the last day of one.
        assert!(!held(NONE, (181, 2025)));
        assert!(held((182, 2022), NONE));
        assert!(held((193, 2027), (193, 2027)));
        assert!(!held((194, 2027), NONE));
    }
}
