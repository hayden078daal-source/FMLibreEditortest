//! The tables of the game's database: every record of a kind, by its row.
//!
//! The game keeps the records of each kind (the competitions, the languages, the nations) in a table, an object of the
//! class `db::DATABASE_TABLE<db::COMP>` that a static of the plugin points at. The table leads to a list of pointers to
//! the records, each at its row: the number other records name it by. The records themselves lie in the order the game
//! had room for them, which is that of their rows in the first save a game loads and any other after a second: where
//! one is says nothing of where the next is, so the editor asks the table.
//!
//! Read on Steam 27314995: 24 tables, among them 8,331 competitions, 126 languages and 251 nations.

use fmlibre_mem::{Process, is_user_pointer};

use crate::locate::{objects_of, statics_at};
use crate::session::Session;

/// The most records a table is taken to hold: the longest, of teams, holds 75,396.
const MOST_RECORDS: u64 = 1 << 18;

/// Records no further apart than this are read together, in pieces of up to [`PIECE`] bytes.
const NEAR: u64 = 0x1000;
const PIECE: u64 = 1 << 20;

impl Session {
    /// Where the records of a kind are, by their rows: `record` is the class in the namespace `db` (`COMP`). None where
    /// the layout does not place the tables, or the game keeps no such table; a row without a record holds 0.
    pub(crate) fn table(&self, record: &str) -> Option<Vec<u64>> {
        let list_at = self.layout.database.as_ref()?.table_records;
        let tables = objects_of(self, &format!("?$DATABASE_TABLE@V{record}@db@@@db"));
        tables.into_iter().find_map(|table| {
            let list = self.process.read_u64(table + list_at).ok().filter(|&list| is_user_pointer(list))?;
            let (begin, end) = (self.process.read_u64(list).ok()?, self.process.read_u64(list + 8).ok()?);
            let bytes = end.checked_sub(begin).filter(|&bytes| is_user_pointer(begin) && bytes.is_multiple_of(8))?;
            if bytes == 0 || bytes / 8 > MOST_RECORDS {
                return None;
            }
            let records = self.process.read_bytes(begin, bytes as usize).ok()?;
            Some(records.as_chunks::<8>().0.iter().map(|word| u64::from_le_bytes(*word)).collect())
        })
    }

    /// The places `beside` bytes past where the plugin points at the table of clubs. The statics of the tables are the
    /// start of one struct, the game's database, which goes on with its other lists.
    pub(crate) fn beside_the_clubs_table(&self, beside: u64) -> Vec<u64> {
        let tables = objects_of(self, "?$DATABASE_TABLE@VCLUB@db@@@db");
        tables.into_iter().flat_map(|table| statics_at(self, table)).map(|at| at + beside).collect()
    }
}

/// The first `len` bytes of each of `records`, as [`Session::table`] gives them: those near one another read together.
/// None for a row without a record, or one that cannot be read.
pub(crate) fn heads(process: &Process, records: &[u64], len: usize) -> Vec<Option<Vec<u8>>> {
    let mut order: Vec<usize> = (0..records.len()).filter(|&row| is_user_pointer(records[row])).collect();
    order.sort_unstable_by_key(|&row| records[row]);
    let mut found = vec![None; records.len()];
    let mut from = 0;
    while from < order.len() {
        let first = records[order[from]];
        let run = run_of(order[from..].iter().map(|&row| records[row]));
        let last = records[order[from + run - 1]];
        let bytes = process.read_bytes(first, (last - first) as usize + len).ok();
        for &row in &order[from..from + run] {
            let at = (records[row] - first) as usize;
            found[row] = match &bytes {
                Some(bytes) => Some(bytes[at..at + len].to_vec()),
                None => process.read_bytes(records[row], len).ok(),
            };
        }
        from += run;
    }
    found
}

/// How many of `records`, in the order of their addresses, are read together from the first on.
fn run_of(records: impl Iterator<Item = u64>) -> usize {
    let mut records = records.peekable();
    let first = records.peek().copied().unwrap_or(0);
    let mut before = first;
    let mut run = 0;
    for at in records {
        if at - before > NEAR || at - first > PIECE {
            break;
        }
        before = at;
        run += 1;
    }
    run
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_near_one_another_are_read_together() {
        let run = |records: &[u64]| run_of(records.iter().copied());
        assert_eq!(run(&[0x1000, 0x11B0, 0x1360]), 3);
        // A gap longer than a page ends the piece, and so does its longest length.
        assert_eq!(run(&[0x1000, 0x11B0, 0x9000]), 2);
        let long: Vec<u64> = (0..5000).map(|record| 0x1000 + record * 0x1B0).collect();
        assert_eq!(run(&long) as u64, PIECE / 0x1B0 + 1);
        assert_eq!((run(&[]), run(&[0x1000])), (0, 1));
    }

    /// Records read together are each what is at their own place, whatever their order.
    #[test]
    fn the_heads_come_in_the_order_of_the_rows() {
        let process = Process::open_read(std::process::id()).expect("the test's own process");
        let held: Vec<[u64; 4]> = (0..40u64).map(|row| [row * 3, row, 7, 9]).collect();
        let mut records: Vec<u64> = held.iter().map(|record| record.as_ptr() as u64).collect();
        records.reverse();
        records.insert(5, 0);
        let heads = heads(&process, &records, 16);
        let first = |head: &Option<Vec<u8>>| head.as_ref().map(|h| u64::from_le_bytes(h[..8].try_into().unwrap()));
        assert_eq!(heads.len(), 41);
        assert_eq!((first(&heads[0]), first(&heads[40]), first(&heads[5])), (Some(39 * 3), Some(0), None));
    }
}
