# FM27: a club's plans, supporters, vision, affiliated clubs and kits

What the club profile shows and changes beside its debts ([fm27-club-debts.md](fm27-club-debts.md)) and its sponsorship
deals ([fm27-sponsorships.md](fm27-sponsorships.md)). Read on the Windows Steam build 27314995 (FM 27.2.1), in saves of
2027 to 2033, against the game's own pages and texts. The offsets are in `profiles/fm27/layout.toml` (`[club]`,
`[club.records]`, `[club_info]`, `[club_finance.plans]`); the code is in `crates/fmlibre-core/src`: `club_records.rs`
(the lists all of these are), `vision.rs`, `affiliates.rs`, `kits.rs`, `clubs.rs` and `edit.rs`. `fmlibre-probe
club-records [CLUB]` prints what a club has, or counts it over every club.

A page of the game keeps the text it showed for the day: a change shows on it the next day.

## The lists

Each list is a `(begin, end, capacity)` of pointers to records, each kind of record in a pool of its own
([fm27-object-pools.md](fm27-object-pools.md)), but for the objectives, each a block of the heap; none of these pools
gives its memory back once it is empty. No list has room to spare after a load, so one that gets a record is grown.

| List | Where | Record |
| --- | --- | --- |
| Sponsorship deals | club `+0x130`, a pointer to the list, null without deals | `0x18` bytes |
| Debts | club info `+0x50` | `0x1C` |
| Affiliated clubs | club `+0x118` | `0x38`, the same record in both clubs' lists |
| Objectives | the club's senior team `+0xA0`, `+0xC8`, `+0x78`, the vision's first list | an object, `0x40`, or `0x60` for a competition |
| Kit parts | the club's attendance record `+0x78` | `0x28` |

In a save of July 2027 with 29,737 clubs, 4,416 have 15,162 deals between them, 152 have 309 debts, 6,206 have 11,446
affiliated clubs, 205 have 2,951 objectives and 26,624 have 197,374 parts of kits.

## Prices and next season

In the full finance record (`db::CLUB_FINANCE`), which 386 clubs have:

| Offset | Type | What it holds |
| --- | --- | --- |
| `+0x1C` | `f32` | the price of a season ticket against what the game would ask: 1.0 at most clubs, and put back to it outside 0.29 to 3.0 (0.15 to 3.0 for women) |
| `+0x34` | `u8` | the owner's backing: 0 none, 1 Foreground, 2 Background, 3 Underwriter, 4 Underwriter (Expects Returns) |
| `+0x7CC` | `i32` pounds | next season's transfer budget; set at 315 clubs |
| `+0x7D0` | `u32` | the share of transfer revenue the manager gets, in percent |
| `+0x7D8` | `i32` pounds | what is already spent of next season's budget, 0 or less: the page shows the sum of the two, at least 0 |
| `+0x834` | `i32` pounds a week | next season's wage budget, -1 for one not announced, as it is at all 386 clubs |

The full record's round at the start of a month (`0x3a87180`) puts next season's wage budget back to -1 as long as the
season is not near its end (`0x3a89438`); after that, and from 101 days after the club's budgets were last set (the date
at `+0x87C`), it works one out for a club that has none (`0x3a89911`). 3,000,000 pounds a week written in July were gone
on 2 August, those written on 2 August stayed over the next days, a save and a load.

The game takes next season's wage budget where it is above 0: for contracts that begin near the end of the season
(`0x3a66bbe`), and it writes it together with this season's (`0x14b5932`, `0x14afd15`). 3,000,000 pounds written at West
Ham showed on the Wage Budget page a day later as "Next Season's Budget €3,492,303 p/w", at the save's rate of 1.1641.

The average ticket price is an `f32` in pounds in the same record.

## Supporters

In the club's info record: the season ticket holders (`u32`, `+0xC0`), the followers on social media (`u32`, `+0xF8`,
`0xFFFFFFFF` for none), the mix of supporters (six `u8` percentages from `+0x106`: hardcore, core, family, fair-weather,
corporate, casual, 100 together) and what they are like (six `u8`, 1 to 20, from `+0x114`: loyalty, passion, patience,
affluence, temperament, expectations). The Supporters page draws a mix of 144 % as it is and does nothing else about it.

## Club vision

The vision is a record with the club at `+0x30` (which the editor checks) and a date at `+0x38`; its first list holds
the objectives. An objective is an object of `db::CLUB_VISION_OBJECTIVE`, or with a competition for its target
`db::CLUB_COMPETITION_VISION_OBJECTIVE`:

| Offset | Type | What it holds |
| --- | --- | --- |
| `+0x08` | `u32` | what it is about: the sort in the high byte (`0x03` club, `0x05` continent, `0x09` nation, `0x0A` nationality, `0x19` competition), the row of that table below it; `0xFF7FFFFF` for nothing |
| `+0x10` | pointer | a record all of them share |
| `+0x20`, `+0x24` | dates | from, to |
| `+0x28` | `i32` | its number: an age, years, a place in the table from 0, a round; -1 for none |
| `+0x2C` | `u8` | what is asked |
| `+0x2D` | `u8` | how much it matters, 1 to 10, which the page words from "Favoured" to "Required" |
| `+0x30` | date | made on |
| `+0x38` | `u8` | who asks: 1 the board, 2 the supporters |
| `+0x3A` | `u8` | where it comes from |
| `+0x3B` | `u8` | its part of the page: 0 culture, 1 this season, 2 to 5 the seasons after, 6 past |

The codes from `0xFA` up are news of the club in the same list (a contract that runs out, a club for sale, facilities
that are done), which the editor leaves out. The 25 codes a club can be given are those whose text needs no target:

- culture: how the team plays (`0x96` to `0x9D`), its own youth (`0x78`), and whom the club signs: from the lower
  leagues (`0x66`), big names (`0x67`), players under an age for the first team or for the future (`0x68`, `0x69`), from
  domestic rivals (`0x6A`), nobody over an age (`0x6B`);
- contracts: for players over an age one, two or three years at most (`0x51` to `0x53`), some years at least for the
  first team (`0x54`);
- money: sign the young to sell them on (`0x2B`), sign to sell at a profit (`0x2D`), spend the transfer budget (`0x2E`),
  bring the wage budget down (`0x2F`), break even on transfers (`0x50`), sell before buying (`0x55`).

What is asked in a competition can be raised or lowered to another of its goals. In a league these are to win it
(`0x01`), to challenge for the title (`0x05`), the top half (`0x07`), mid-table (`0x20`) and to stay up (`0x24`), and
the number that goes with each is the worst place that will do, counted from 0, as clubs of leagues of 18, 20 and 24
teams have it.

A new objective is made after one the club has: the class pointer and the shared record are taken from it.

Seen at West Ham a day after the change: the title challenge asked for as "Required" instead of the top half; under
Culture "develop players using the club's youth system" as "Desired"; under Actionable Objectives the one-year contracts
for players over 28; and on the Supporters page "play defensively solid football" as "Preferred".

## Affiliated clubs

| Offset | Type | What it holds |
| --- | --- | --- |
| `+0x00`, `+0x08` | pointers | the main club, the affiliate |
| `+0x10` | `u32` pounds | what the main club pays each year |
| `+0x14` | bits | what the two agreed on |
| `+0x1C` | bits | what comes with it |
| `+0x20`, `+0x24` | dates | the start, the end (mostly none) |
| `+0x30` | `u8` | the sort of tie: 1 for a plain one (2,669 of them), 4 to 8 a B, C, second, third or II team, `0x12` a shared youth team, `0x18` and `0x19` the club's own sides |

The game picks one text for `+0x14`, the first of these bits that is set: `0x40000`, `0x20`, `0x10`, `0x40`, `0x200`,
`0x1000`, `0x100` or `0x800`, `0x400`, `0x80`, `0x4000`, `0x8000`, `0x10000`, `0x20000`, and "mutually beneficial" for
none of them. Bit `0x1` is set in nearly all. `AFFILIATIONS` and `BENEFITS` in `affiliates.rs` say what each stands for.

**The list of them all.** The game keeps every affiliation in one more list, 8,721 of them in this save: a pointer in
the struct whose first 24 pointers are the tables of its database (`[database]`), `0x850` from its start
(`game_plugin.dll` `+0x58D9E18`; the table of clubs is the third pointer). It writes a save from that list and gives the
clubs theirs when the save is loaded: affiliations added to and taken from the clubs' lists alone were undone by a save
and a load. It pays the yearly fees by it too, on the first of the month an affiliation began in, from the next year on
(`0x1c3fce4`). A new record is made in the pool's first free slot, then goes to the end of both clubs' lists
(`0x116aa20`) and of this one (`0xb25540`, `0xb254a0`); one that ends leaves the three in the same order (`0xbb36d0`).
The editor does the same.

The editor leaves out a club's ties to sides of its own. Göztepe as West Ham's affiliate showed on the Affiliates page
the next day with its text, its start, the yearly fee and its benefits, and Manchester City as West Ham's main club.

## Kits

A part of a kit: five colours of four bytes (blue, green, red, `0xFF`), the second one `+0x00`, the main one `+0x04`,
the trim `+0x08`, the number `+0x0C` and its outline `+0x10`; the pattern (`u32`, `+0x14`), a year (`u16`, `+0x20`, 0
for any season), the kit (`+0x22`: 0 home, 1 away, 2 third), the part (low four bits of `+0x23`: 1 shirt, 4 shorts, 5
socks, 2 and 3 the colours the game's lists draw a club in) and whether it is an outfield player's (`+0x25`: 1) or the
goalkeeper's (0).

644 parts at 66 clubs are for the year 2026; 63 of these clubs have parts for any season too. The club's own two colours
are in the same record (`+0xA0`, `+0xA8`).

The Club Profile page draws changed kits at once and the club's pages take its new colours. A club whose official kits
the game has goes on wearing those. A save keeps the upper five bits of each channel of a kit's colour, `#FFFFFF` coming
back as `#F8F8F8`, so that is what the editor writes; the club's own two are kept whole.

## On the Mac

Read with the probe on Steam build 27314995 for Apple silicon, on a save of 19 July 2027. The lists, the records in
them, the prices, the supporters and next season's money stand where Windows has them, but for two:

| Where | Windows | Mac |
| --- | --- | --- |
| The day an objective was made on, in its record | `+0x30` | `+0x2E`, right after how much it matters |
| The list of every affiliation, from the pointer to the table of clubs | `+0x840` | `+0x8F8` (`+0x580F8C0` in the Apple silicon half) |

Over the save's 23,606 clubs the probe read 11,316 affiliated clubs of 6,106, 303 debts of 192, 3,401 objectives of 248,
158,394 parts of kits of 21,062 and 14,665 deals of 4,285, and no club's lists failed to read. The list of every
affiliation held 8,637, the same as the clubs' own lists between them.

`tools/smoke`'s `clublists` with `--writes`, run through a local test hook, added, changed and took away a debt, a deal,
an affiliate, an objective and a kit's colours, read back by the probe and undone each time.

Changed at Arsenal and left so, the game's pages showed them the next day: the debt and the deal under Finances, Göztepe
among the affiliates with its fee and what comes with it, "Play defensively solid football" as "Required", and the new
colours of the home shirt. A save and a load kept them.

## Not done

- A new owner, or a club put up for sale.
- The season ticket waiting list and the supporters' influence on the board, which the Supporters page shows: no place
  in memory was found for either.
- Kit patterns: the number is known, not what each looks like.
- Objectives with a target (beat a rival, sign players of a nation): shown, and taken away, but not added.
