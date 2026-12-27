# FM27: the game's pools of objects, and signing a free agent

How the game keeps its contracts, and how the editor makes one for a free agent it signs. Read on the Windows Game
Pass build 0.9.2409.0, on a save of August 2027 played on for a few days (see `crates/fmlibre-core/src/object_pool.rs`
and `signing.rs`, the probe's `pools`, `instances --fields` and `move`).

## Free agents

A free agent has no team and no contract: both pointers of his player object are null (`+0x130`, `+0x330`), as the
editor leaves a player it releases. Nothing else points at him but the game's list of players: no list of free agents
was found. To sign one, the editor needs a contract for him, which the game keeps as an object of its own.

## The pools

The game keeps the objects of many of its classes in pools, statics of `game_plugin.dll`'s writable data. From where a
pool keeps the list of its chunks (`[pool]` in `layout.toml`):

| Offset | What |
|---|---|
| `+0x00` | the list `(begin, end, capacity)` of pointers to its chunks |
| `+0x18` | the first free slot, null when none is free; the first 8 bytes of each free slot point at the next, the last's at nothing |
| `+0x20` | `u32` slots free, then `u32` slots used |
| `+0x28` | `u32` bytes per slot, then `u32` slots of the first chunk |
| `+0x30` | `u32` slots of each later chunk, then `u32` 100 |

The first chunk is as large as the save loaded needed; each later one has a fixed number of slots (16 to 1,024). Before
`+0x00`, the contracts' pool and the one after it hold a code with its top bit set, a pointer and 0x1000.

**The scan.** Every 8-byte place of the plugin's writable data, but its large writable and executable section, read as
a pool: a list of 1 to 4,096 chunks, slots of 8 bytes to 1 MiB, free and used slots that add up to the chunks' slots, and
a first free slot just when some are free. That found 279 pools in 0.01 s. For each, the chain of free slots was
followed from the first: in all 279 it ran through exactly as many slots as the pool counts free, each a slot of one of
its chunks, and ended on null. Among them, by the class of the objects in their first chunk:

| Slot | Class | Slots | Free | Used |
|---|---|---|---|---|
| 200 | `db::FULL_CONTRACT` | 12,810 + 1,024 | 1,010 | 12,824 |
| 256 | `db::LOAN_CONTRACT` | 2 chunks, 183 | 121 | 62 |
| 104 | `db::B_CLUB_CONTRACT` | 71 | 0 | 71 |
| 40 | `db::BASIC_CONTRACT` | 1,577 | 0 | 1,577 |
| 32 | `db::FAILED_CONTRACT_NEGOTIATION_INFO` | 2 chunks, 291 | 123 | 168 |

Pools take slots back: the loan contracts' had 121 free, of loans that ended.

## The contracts' pool

At `game_plugin.dll+0x5672020` on this build (found by the scan each time; the place is not in the build profiles).
12,824 slots were used, as many as memory held `db::FULL_CONTRACT` objects (`instances`). The first chunk held 12,810 of
them one after another with no gap, the second the other 14 in its first 14 slots, and its 15th slot was the first
free one, each free slot pointing at the next. So the game had made 14 contracts since the load and let go of none.

What the 12,824 contracts hold, by 8-byte place (`instances db::FULL_CONTRACT --fields --span 0xd0`): `+0x08` (owner),
`+0x10` and `+0x18` (teams) always point into the heap; `+0x30` (unhappiness) does in 1,063; the clauses' list
(`+0x68`) is empty in 2,285, the competition bonuses' (`+0x80`) in 12,237; `+0x28` is zero in 11,392, small numbers in
1,273 and a pointer in 159; `+0x98` points somewhere in 204 and `+0xA0` in 43. The slot after the last contract of the
first chunk read 0, and the one after the 14th of the second pointed at the next slot.

Squad lists are not in pools. Arsenal's 25 player pointers sat in 200 bytes with another block right after them, as
the save laid them out when it was loaded; no pool's chunks held them.

## Signing

`Session::plan_signing` works out, and `apply_club_move` writes:
1. the pool: its first free slot becomes the next one, one slot fewer free and one more used, in one write of 16 bytes
   (`Process::write_static`, which writes only a module's writable data, and only at the statics of a pool the editor
   found);
2. the slot: a copy of the contract of the player of the club's senior team, under a plain contract with it, whose
   current ability is nearest the free agent's, among those whose squad status fits him: a goalkeeper's (15 to 18,
   20, 21) for a goalkeeper and an outfield player's otherwise (1 to 5, 7, 9), and for one of 21 or more no youngster's
   status (10, 11, 13) and no youth contract. With none fitting, the nearest of all, as Squad Player (Backup for a
   goalkeeper). The copy is his: owner, both teams the senior team, job 1, signed and joined on the game's date (the
   dates keep their flags), the end date given or 30 June at the end of next season, the wage given or the other's,
   no loyalty bonus, no squad number, off the transfer and loan lists, no unhappiness record, no clauses or
   competition bonuses, and zero at `+0x28`, `+0x98` and `+0xA0` (`cleared` in `layout.toml`). Its kind of contract,
   squad status and happiness are the other's;
3. the player's contract, so that no list holds him without one;
4. the senior team's list: the player in its first free slot, or, when its block is full (as every one is after a
   load), a list grown into memory the editor takes, with room for three more (see `own_memory.rs`);
5. the player's team.

The undo writes it all back: the player a free agent, the list in its old buffer, the slot a free one with its pointer
to the next, first in the chain again, and the pool's counts. It is refused once the game has made or let go of a
contract (the pool's first free slot or counts have changed). The game should be paused while the editor writes: a
contract the game made at the same moment would take the same slot.

**With no slot free**, as from the first load after the game starts until it makes a contract itself, the contract goes
into a block of the game's heap, as an arranged transfer's does (see `heap.rs`), and the pool stays as it was. The undo
leaves the block as it is, with nothing pointing at it.

Seen on Game Pass 0.9.2701.0, on a save of 21 July 2027 whose 62,474 slots were all used: Jack Grealish signed for
Arsenal, Mateo Kovačić for Real Madrid, Ferland Mendy for Manchester City, Jürgen Klopp for Inter, and Thomas Tuchel and
Carlo Ancelotti for Real Madrid. The game showed Grealish at Arsenal under his contract, and took a chunk of 1,024 more
slots for its own contracts that day. On 24 July it made the transfers arranged for Grealish and Kovačić, and let go of
the contracts they had: their two blocks then held contracts the game had made for others, and the chain of free slots
ran through as many as the pool counted. So the game puts a contract it lets go of into the chain wherever it is, and
hands its block out again. Saved, and loaded again, all six were at their clubs under their contracts, in slots of the
pool, and `heap-check` found the heap whole. The pool does not count the blocks from the heap among its used slots.

While the first free slot is such a block, which is none of the pool's own, the editor leaves it to the game, and takes
a block of the heap again.

A full squad list is grown the same way for a transfer and a swap now. Where the editor cannot grow it, the dialog
still offers to make room.

## The database's tables

The records of the game's database are named by their rows in many places: a competition in a bonus of a transfer, a
language, a nation. For each kind the game keeps a table, an object of the class `db::DATABASE_TABLE<db::COMP>` that a
static of the plugin points at (Steam 27314995: `+0x58D95C8` to `+0x58D9680`). Its `+0x80` (`[database]` in
`layout.toml`) points at a list `(begin, end, capacity)` of pointers to the records, one per row, and a record holds its
row at `+0x08` and its UID at `+0x0C`. On a save of October 2033, by the class of the record:

| Records | Class | Records | Class |
|---|---|---|---|
| 193,987 | `PERSON` | 1,681 | `DERBY` |
| 75,396 | `TEAM_BASE` | 924 | `PLAYER_TYPE` |
| 66,254 | `REMOVED_RECORD` | 502 | `NATIONAL_TEAM_CONTAINER` |
| 58,475 | `CITY` | 454 | `MEDIA_SOURCE` |
| 34,638 | `CLUB` | 398 | `WEATHER` |
| 29,308 | `STADIUM` | 288 | `STAGE_NAME` |
| 8,331 | `COMP` | 251 | `NATION` |
| 6,552 | `FIXTURE_NAME` | 173 | `CURRENCY_RECORD` |
| 3,902 | `AWARD` | 136 | `INJURY` |
| 2,532 | `LOCAL_REGION` | 126 | `LANGUAGE` |

and 39 `STADIUM_CHANGE`, 28 `REGION`, 7 `CONTINENT` and 6 `AGREEMENT`.

The records lie in the order the game had room for them. In the first save a game loads that is the order of their rows,
0x1B0 bytes apart for competitions; in a save loaded after another they lie anywhere, so counting from the first one
finds the wrong record. The editor asks the table (`crates/fmlibre-core/src/tables.rs`).

The same build on the Mac (Apple silicon) keeps the same 24 tables side by side (`game_plugin+0x580EFB8` to
`+0x580F070`), of the class `N2db14DATABASE_TABLEINS_4COMPEEE`, and points at the list from `+0x88`. On a save of 5
October 2026 every record of each held the row it was at: 8,217 competitions, 7 the Premier League and 637 the Champions
League as on Windows.

## On the Mac

The Mac Steam build (26340721, arm64) keeps its pools the same way, laid out as on Windows (`[pool]` in
`layout-macos.toml`). On the Arsenal save of 5 July 2027, `pools --walk` found 279 in the plugin's data, every chain
of free slots as counted. The contracts' pool sits at `game_plugin+0x56AFE10`, with 200-byte slots: a first chunk of
48,700 and a second of 1,024, 48,949 used and 775 free, as the game had made contracts since the save was loaded. The
contracts are laid out as on Windows too: of the 48,949, `+0x98` holds a pointer in 375 and `+0xA0` in 336, and `+0x28`
none, so `[contract] cleared` is the same. `+0xA8` looks like a pointer in a few (`0x00000073_0000051A`), but holds two
`u32`s.

`Process::write_static` on macOS writes only within a module's segment mapped writable and not executable (the
plugin's `__DATA`), in pages the game can write now, never `__DATA_CONST`, its code or the heap.

With the probe, Jack Grealish (a free agent, CA 145) was signed for Liverpool, whose squad list of 32 was full: five
writes, the list grown into memory of the editor's own, a contract of £150,000 a week to 30 June 2029, Fringe Player,
no squad number; moved back, the pool read 775 free and 48,949 used again.

## Checked

With the probe on Game Pass 0.9.2409.0, each signing undone and the pool read back as before (1,010 free, the chain as
counted):

| Who | To | Contract | Squad list |
|---|---|---|---|
| Brahim Díaz (CA 145) | Arsenal | £140,000 a week (an outfield player's), to 30 June 2029, Squad Player | 25 → 26, grown (room for 32) |
| Brahim Díaz | Juventus, £50,000 a week to 30 June 2030 | as given, Regular Starter | grown |
| Onuralp Balcıoğlu (16) | Beşiktaş (a human manager's) | £401 a week, Youngster | had room |
| Stanley Nwabali (goalkeeper) | Arsenal, Beşiktaş | £40,000 and £10,608 a week, Backup | grown, had room |
| Gabriel (a transfer) | Arsenal → Juventus | his own | grown |

Before the squad statuses were matched, Díaz was modelled on Kepa Arrizabalaga, the nearest in ability, whose status
is Domestic Cup Goalkeeper (17).

Not checked yet: the game playing on, saving, loading and quitting with a signed player; the game letting go of such
a contract (it is one of its own, so it goes back to the pool as any other); the game growing a squad list the editor
grew; Steam; the Intel half of the Mac build, where the pools have not been looked for.
