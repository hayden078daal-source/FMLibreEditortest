# FM27: transfer offers, and contracts that are not in force yet

Where the game keeps a bid for a player, the contract he is offered, and a move agreed for a later day. RootTourist
worked it out on the Windows Steam build 26340721 (#81), following eleven players day by day in a VfB Stuttgart save
of July 2028 against the game's screens, and one transfer from the bid to the move. heval99 read it on a second save
of 169,023 players (#117). It was read again on the Windows Game Pass build 0.9.2435.0, on a save of 12 January 2028:
633 offers and 1,045 entries, joined to each other and to the players' running contracts.

The editor arranges transfers and loans this way (`arranged.rs`; see [Arranging a transfer](fm27-transfers.md) and
`fm27-loans.md`), with what the clubs agree besides the fee (`payment.rs`, [below](#how-the-fee-is-paid)), and lists,
changes and calls off the moves agreed (`pending.rs`, [below](#changing-a-move-agreed-and-calling-it-off)). The first
readings were made before any of it was written to.

## A contract that is not in force yet

Every contract offered or agreed is an object of its own: a `db::FULL_CONTRACT`, or a `db::LOAN_CONTRACT` for a loan,
laid out as a running contract (the player's person block at `+0x08`, the team at `+0x10`, the wage at `+0x20`, the
start at `+0x44`, the end at `+0x48`, the squad status at `+0x54`, the kind at `+0xC3`). The player points only at
his running one (`+0x330`). `fmlibre-probe instances db::FULL_CONTRACT --holds <his person block> --span 0x10` finds
them all.

Jordy Makengo of Freiburg had three on the Game Pass save: his running contract (43,188 a week, since 19.2.2027, to
30.6.2031), the one Stuttgart offered him after Freiburg took their bid of 11,096,419 (44,082 a week, from 9.1.2028 to
30.6.2031), and a new one from Freiburg (51,138 a week, from 10.1.2028 to 30.6.2032).

## The entries

Each such contract is held by an entry of `0x48` bytes. The entries lie one after another in one run of memory.

| Offset | Type | What it holds |
| --- | --- | --- |
| `+0x00` | `u32` | 1 in every entry |
| `+0x10` | pointer | the contract; null in many entries (360 of the 1,045 on Game Pass), which are to be left out |
| `+0x20` | pointer | set only when the human manager's club is the one the player would join (RootTourist); set in none with a contract on Game Pass |
| `+0x28` | `i32` | the number of the transfer offer it came from (`FULL_TRANSFER_OFFER +0x5C`); -1 for a contract at his own club |
| `+0x3E` | `u8` | state: 1 offered, 2 agreed and waiting for its day, 3 turned down or lost, 4 called off |
| `+0x3F` | `u8` | 1 in every entry |
| `+0x40` | `u8` | the work permit: 0 not settled (while offered, and once lost), 1 none needed, 2 granted (23 agreed entries; see `fm27-transfers.md`) |
| `+0x41` | `u8` | kind (below) |

The kinds, with the 685 entries that have a contract on Game Pass:

| `+0x41` | What it is | Entries | What they hold |
| --- | --- | --- | --- |
| 8 | a contract at his own club: a renewal, a youngster's first professional contract | 396 | all with his own club, none with an offer's number |
| 7 | a move without a fee | 103 | all with another club; the offer has no selling team in any, a fee in one |
| 2 | a transfer | 31 | all with another club; the offer has a selling team, and a fee in 25 |
| 1 | a loan, and also a transfer | 104 | 20 loan contracts; 83 full contracts with another club, Makengo's among them |
| 6 | not clear | 51 | 20 with his own club and no number, 17 with another club, 14 for players without a club |

- RootTourist had 1 as a loan and 2 as a transfer with a fee. On Game Pass 1 is on bids with a fee too, so a loan is
  told by the class of the contract, not by the kind. What separates 1 from 2 is not known.
- Kind 6 is from heval99: 980 entries on his save, 657 of them without a contract; the rest mostly non-contract
  terms (kind of contract 4, a wage of £0 to £800, often no end date) and a move to another club (303 of 323). On Game
  Pass 195 of 246 have no contract, and the others are full-time as often as non-contract.
- The entries without a contract are all in state 2, of kinds 6, 1, 2 and 7.

The contracts of the entries in state 2 start in the future: 453 of 454 on Game Pass start after the game's date.

## What happens, day by day

From RootTourist's eleven players:

1. A new offer (a renewal, a transfer or a loan) shows up as an object only after the next day is processed, in
   state 1.
2. A bid to the human manager's club is not a contract while he decides.
3. When an offer is accepted, the offered contract itself becomes the running one: the player points at it, its
   start is rewritten to the day it is completed, the entry is gone and so is the old contract. Seen on two renewals,
   two transfers and two loans, the object at the same address before and after.
4. Offers that lost stay in memory in state 3: six for one player, two for another.
5. A transfer agreed for a later day waits in state 2 with its start already the day of the move. Two players moved
   on that day and then had one contract, with the wage and dates of the state 2 object.

So a player has a move agreed for a later day when an entry in state 2 of a kind other than 8 holds a contract of
his: the new club is the contract's team, the day its start, the wage its wage. State 2 with kind 8 is an agreed
contract at his own club.

## The transfer offer

Class `FULL_TRANSFER_OFFER` (no `db::`), `0xD0` bytes apart; its vtable is `game_plugin.dll+0x4f3b2e8` on Steam
26340721 and `+0x4c26c48` on Game Pass 0.9.2435.0. RootTourist's save held about 4,650 to 4,900, heval99's 10,893,
the Game Pass one 633. `fmlibre-probe instances FULL_TRANSFER_OFFER --holds <person block> --span 0x40` finds the bids
for one player.

| Offset | Type | What it holds |
| --- | --- | --- |
| `+0x08` | `u32` | 1; 2 on some finished offers (RootTourist: after completion; 27 on Game Pass, in states 15 and 20) |
| `+0x38` | pointer | the player's person block |
| `+0x40`, `+0x48` | pointers | the buying team, twice (the same in 606 of the 633) |
| `+0x50` | pointer | the selling team; null for a player without a club (331) |
| `+0x58` | `u32` pounds | the fee paid up front |
| `+0x5C` | `u32` | the offer's number: its place in the manager's list of offers, counted from 0. The entry of its contract holds it at `+0x28` |
| `+0x60` | `u32` | a count of the offers made in the save: 1 for one of 30 November 2024, 3,887 for the newest |
| `+0x6C` | date | the day after `+0x70` on open offers, a week after it on accepted ones, unset on most finished ones |
| `+0x70` | date | RootTourist: the day of acceptance, then the day of the move; open offers already hold the day they were made |
| `+0x74` | date | the day the offer was made |
| `+0x78` | date | a later day, often a month after the offer |
| `+0x8D` | `u8` | state (below) |
| `+0xA8` | pointer | how the fee is paid (below); null for most offers without a fee |

The number at `+0x5C` is a place, not a count: as the game fills the places of offers it let go of, numbers come back
(the newest offer on Game Pass is 536, one of September 2027 is 1,596), so an entry is matched to its offer by the
number and the player together. That way 206 of the Game Pass entries found their offer.

| `+0x8D` | What it is | On Game Pass | The entry of its contract |
| --- | --- | --- | --- |
| 0 | open: the selling club has not answered | 5 | none yet |
| 2 | turned down by the club, or lost | 48 | |
| 8 | accepted by the club; the player has the contract to answer | 12 | state 1 (11 matched) |
| 19 | agreed with the player, waiting for the day of the move | 51 | state 2 (51) |
| 15 | not named before: the contract came to nothing | 143 | state 3 (141) |
| 20 | completed | 370 | gone (one left, in state 3) |
| 16 | agreed, then called off, on the day at `+0x70` | 2 | state 4 (2) |
| 3 | a loan that came to its end | 2 | state 3 |

## The loan offer

Class `LOAN_OFFER` (no `db::`), `0x128` bytes apart in a pool of its own; 597 of the 12,154 offers in the manager's
list on Game Pass 0.9.2562.0 (save of 4 August 2027), with transfer offers (9,824), moves to a B team (1,590), trades,
trials and an enquiry. Up to its state and kind it is laid out as a transfer offer, with `+0x86` 1 in every one; its fee
`+0x58` is the monthly fee. `+0xA8` is not a pointer here. Its own part, from the 29 offers in state 8 and the loan
contracts they offered (`[transfers.loan]` in `layout.toml`):

| Offset | Type | What it holds |
| --- | --- | --- |
| `+0xB0`, `+0xC8` | lists | values, and pointers to `db::AWARD`s: conditions on the future fee; empty in most |
| `+0xE0` | pointer | a `db::COMP` the future fee turns on (the loan contract keeps its number at `+0xC4`); null in most |
| `+0xE8` | pointer | the add-ons, a record of lists as a transfer's payment record (amount, count, mark); copied into the loan contract's `+0x68` |
| `+0xF8` | `u32` | the flags, as the loan contract's `+0xB0` |
| `+0x100`, `+0x108` | `i32` | pounds a week of his wage the club he joins pays |
| `+0x104` | `i32` | the monthly fee when he is not used |
| `+0x10C` | `u32` | how long it runs: `0x1000` a season, `0x10`, `0x20`, `0x40` some months, `0x4000` more than a season; the loan contract's `+0xE8` |
| `+0x110` | `i32` | the future fee, -1 for none (the loan contract's `+0xC0`) |
| `+0x124` | `u8` | the kind of the future fee, which the game copies into the loan contract's `+0xF7`: 0xFF none, 0xFE an option to buy, others a mandatory fee (read on Steam 26797085; see `fm27-loans.md`) |
| `+0x114` | `i32` | -1 in all but one (482,245, the loan contract's `+0xC8`) |
| `+0x120`, `+0x122` | `u16` | the part of his wage the club he joins pays, in percent (100, 90, 80; 0 where no wage is paid) |

A loan agreed for a later day is kept as a transfer is: the offer in state 19, an entry of kind 1 and the move due.
The game's own completed loans with a mandatory future fee keep their entry, in state 2, holding a full contract with the
club the player is on loan at, from the loan's last day: the one he signs when the fee is paid. Those with an option to
buy keep none. See `fm27-loans.md` for what the
game made of the loans the editor arranged.

The Mac Steam build 26797085 (Apple silicon) lays the loan offer out alike (`10LOAN_OFFER`, `0x128` bytes): see
`fm27-loans.md`, Arranging a loan on the Mac.

## How the fee is paid

The fee at `+0x58` is paid on the day of the move. What else the clubs agreed is in the record behind `+0xA8`: `0xD0`
bytes of the game's heap, null where there is nothing else (`[transfers.payment]` in `layout.toml`). RootTourist found
its first three lists; the rest was read on Steam 27314995, on a save of October 2033, from the 1,333 records of the
game's own offers, and named by what the game keeps of each after the move (`db::APPEARANCE_MONEY_INFO`,
`db::PLAYER_BUY_BACK_INFO`, `db::COMPETITION_BONUS_INFO`, `db::AWARD_BONUS_INFO`). Every list is
`(begin, end, capacity)`; the entries are read as long as the list, so a bonus may come several times:

| Offset | In the game | Entry | What it holds |
| --- | --- | --- | --- |
| `+0x00` | Instalments | 12 bytes | `u32` pounds in all, `u8` the months it is paid over, a `u8` mark, and at `+0x08` a `u8`, the months between two parts |
| `+0x18` | After League Appearances | 8 bytes | `u32` pounds, `u8` how many, a `u8` mark |
| `+0x30` | After International Appearances | 8 bytes | the same |
| `+0x48` | Per League Appearance | 8 bytes | the same: paid each time, up to that many |
| `+0x60` | After League Goals | 8 bytes | the same |
| `+0x78` | Buy Back Price | 16 bytes | `u32` pounds, `u8` 0xFF, and the first and last day it holds (day 1 of 1900 for none: any day) |
| `+0x90` | Winning, Promotion, Avoiding relegation | 32 bytes, as a contract's | `u8` at `+0x10` what for (0 winning, 3 promotion, 6 staying up), `u32` at `+0x14` the competition's place, `u32` pounds at `+0x18` |
| `+0xA8` | a bonus for an award | 16 bytes | pointer to the award, `u32` pounds |
| `+0xC0` | Wage Contribution | `u32` | pounds a week of his wage the selling club goes on paying |
| `+0xC4`, `+0xC5` | Percentage of next sale, of the profit on it | `u8` | percent ([below](#sell-on-clauses)) |

- **Instalments** are paid on top of the fee, one plan per offer: 36 months yearly, 24 yearly or half-yearly, 12
  half-yearly. RootTourist's case: 31,859,970 over 24 months, which the game shows as "£32,000,000 over 2 Instalments
  (12 monthly)" in the bid and as £15.93M a payment after the move.
- **The competition's place** is its number in the game's table of competitions (`db::COMP` `+0x08`; see "The
  database's tables" in `fm27-object-pools.md`), not its UID: 7 for the Premier League, 637 for the Champions League.
- **The mark** is 0 or 1 on an open or accepted offer and `0x7F` on a finished one (states 2 and 20). The amounts
  of RootTourist's bid with `0x7F` did not match its screen, so a finished offer's amounts may not be what was
  offered.
- The amounts are exact pounds, and the screen rounds them (a fee of 35,046,002 shows as £35M): looking for the
  number the screen shows does not find the bid.

The editor writes all of them but the award's (`make_payment`): the record and each list are blocks of the game's heap
of the size the game asks for, and the clauses the editor does not name go over from the record they replace. Checked on
the same build: transfers arranged with every clause for 15 to 17 October 2033 were made by the game on their days, and
the game took each clause into its own records, as it does for its own transfers: the appearance money and goals, the
bonuses for a competition, the buy-back price with its days, the plan of instalments, and the wage contribution as a
block of two clubs, the player, the pounds a week and the day it ends.

### On the Mac

Read on Steam 27314995, Apple silicon, on a save of 5 October 2026: 374 of 6,232 transfer offers have a record, `0xC8`
bytes long, with the same lists at the same places; so do 758 of 7,547 on a save of 19 July 2027. Two kinds of entry
differ:

- One of the instalments takes 8 bytes: `u32` pounds in all, `u8` the months it is paid over, and at `+0x05` a `u8`, the
  months between two parts (164 plans, and 410 on the later save: 36 months yearly, 24 yearly or half-yearly, 12
  half-yearly).
- One of a buy-back price takes 16 as on Windows, but its days are at `+0x06` and `+0x0A`, right after the mark.

The byte after a bonus's count is no mark here but what was there before (0, 6 or 12). The lists were named by what the
game keeps of the 191 of these moves it had made:

| Record | Kept by the game as |
| --- | --- |
| Bonuses at `+0x18`, `+0x30`, `+0x48`, `+0x60` | `db::APPEARANCE_MONEY_INFO` of the player, with the same amount and count (226 of 227): its `+0x20` is 0, 1, 2 and 3 in turn |
| Buy-back price (2) | `db::PLAYER_BUY_BACK_INFO` with the same amount and days |
| Bonuses for a competition (6) | `db::COMPETITION_BONUS_INFO` with the same amount, place and `u8` of what for |
| Bonus for an award (1) | `db::AWARD_BONUS_INFO` with the same award and amount |
| Instalments (90) | the two clubs, the pounds a month, and the months between two parts |
| Wage contribution (9) | the two clubs, the player's row, the pounds a week, and the day it ends |

The game took what the editor wrote too, in three transfers from Sevilla to Fulham it made on 6 and 9 October 2026: a
share of the next sale and one of the profit, instalments over 24 and 36 months, a bonus of each kind for appearances,
caps and goals, one for winning the Premier League and one for staying up in it, a wage contribution, and a buy-back
price with days and one without. A buy-back price with its days where Windows has them was dropped without a word.

Cody Gakpo's transfer from Liverpool to Arsenal on 20 July 2027, with every kind of clause at once, is on the game's
Finances › Clauses page with all ten of them: the instalments as two halves, each July until 2029, the buy-back price
from 20 July 2028 to 20 July 2029, the wage contribution until his contract ends. After another save was loaded in the
same run of the game, Miloš Kerkez went from Liverpool to Manchester United with bonuses for two competitions.

**The kind does not tell a loan.** 6,092 of these transfer offers have the kind of a loan (1) at `+0x86` (6,860 on the
later save), 38 of them agreed for a later day, with a fee, clauses and a full contract. What a loan offer holds past
`0xD0` is the next offer's there. So the editor goes by the class, `LOAN_OFFER` or `FULL_TRANSFER_OFFER`, and by the kind
only where the class is not found.

## When the move is completed

From RootTourist's one case, Bilal El Khannouss from Stuttgart to Al Ittihad: the contract Al Ittihad offered is his
running contract, its start rewritten from the day of the offer to the day of the move, and Stuttgart's is gone. The
offer stays in memory in state 20; a bid from Brighton that was turned down keeps state 2. His transfer value
(`player +0x234`) was set on acceptance to 66,906,004: the fee and the instalments (66,905,972), within 32.

## Changing a move agreed, and calling it off

The transfer manager lists the moves due, each with the player, the day and the number of its offer. On the save of
October 2033 the game had 132 of its own, for days from 10 November 2033 to 25 December 2034, among them free moves at
the end of a contract (offer kind 8, with no fee).

- **The day** is in the move due, in the offer (`+0x70`) and in the contract he is to have (its start, and the day he
  joined). A day must be after the game's date, and while he is under contract with the club he leaves.
- **The fee** is in the offer; a loan's monthly fee also in the loan contract. **The wage and the end** are in the
  contract.
- **What else the clubs agree** goes into a new payment record, which the offer then points at.
- **Calling a move off** leaves it as the game leaves one it calls off: the offer in state 16 with the day at `+0x70`,
  his entry in state 4, and the move out of the list of those due.

Each is undone by writing the old bytes back, until the day. Checked on Steam 27314995: moves the editor arranged and
the game's own, with the day, the fee, the wage and the clauses changed, were made on the new day on the new terms, and
Nico Williams, called off, stayed at his club. Michael Olise's to Barcelona, agreed with one set of clauses and given
another before its day, left Barcelona with the new ones: 20 % of his next sale (`db::NEXT_SALE_PERCENTAGE_INFO`),
£1,000,000 after 50 league appearances and a buy-back price of £150,000,000.

## Sell-on clauses

#310 asks for a sell-on percentage (and a percentage of the profit) in the Transfer dialog. A player's contract can hold
both as clauses (kinds 8 and 9, `fm27-contracts.md`): 2,655 contracts had a kind 8 on the Game Pass save of June 2032
(0.9.2562.0), Erling Haaland's at Barcelona among them, 15 % (condition 15). The club that sold him last, which such a
clause would pay, is not in the clause: the player keeps his last club at `+0x390` (Haaland's: Hull City, left on 1
July 2029).

Tried on that save: Haaland's move from Barcelona to Bayern München for £40,000,000, arranged by the editor (`arrange
29179241 915 --fee 40000000`), made by the game on 18 June 2032. Barcelona's Players Sold for the month rose by the whole
£40,000,000 and Bayern's Transfer Expenditure by as much; Hull City was paid nothing. So the clause in the contract does
not by itself make the game pay a share: a sale the editor arranges pays none (as a move the editor makes at once pays
no fee at all), and a clause written into a contract would not either.

The game keeps what it owes on a later sale in the offer that made the move, not in the contract. Its rule
`IS_SELL_ON_CLAUSE_PRESENT_IN_TRANSFER_OFFER` (its test at `game_plugin+0x3a0e0a0`) asks the offer for two numbers by
its virtual functions at `+0x280` and `+0x288`, which read the `u8` at `+0xC4` and the one at `+0xC5` of the offer's
payment record (`+0xA8`, through its function at `+0x238`): the percentage of the next sale, and the percentage of the
profit on it. On the save of June 2032, 433 of the game's 3,236 offers had a payment record (0xD0 bytes of the heap) and
140 of those a share, 5 to 30 %; the record of a free move with a 30 % share is all zeros but that byte.

Tried on 14 June 2032: Elliot Anderson arranged by the editor from Manchester City to Real Madrid for £30,000,000, with
the offer's payment record a zeroed block of the game's heap whose `+0xC4` was 25. The game made the move on its day
and kept the record on the made offer (state 20); his new contract got no clause. Then Anderson arranged from Real
Madrid to Bayern for £40,000,000, an ordinary arranged sale: Manchester City's Players Sold rose by £10,000,000, 25 %,
Real Madrid's Transfer Expenditure by £12,000,000 (that share and £2,000,000, 5 % for solidarity) beside the fee it got,
and Bayern paid £40,000,000. So a share given to an arranged transfer is paid by the game itself on the next sale, which
is how the Transfer dialog sets one (#310). Haaland's 15 % clause paid nothing because his move to Barcelona came with
the database, through no offer the game keeps.

The percentage of the profit (`+0xC5`), tried on 25 June: Rayan Cherki arranged from Manchester City to Real Madrid
for £10,000,000 with a record whose `+0xC5` was 50, then sold on to Bayern for £30,000,000. Manchester City received
£10,000,000, half of the £20,000,000 over the fee Real Madrid had paid (and £450,000 of solidarity).

`db::EXTRA_TRANSFER_PAYMENT_INFO` was read later on the same build (a save of 5 June 2032): each object's list points at
16-byte entries, a pointer to a club, a `u32` player UID and a `u32` amount in pounds; 4,407 entries in the 1,073 lists,
for 3,692 players. The club is the one the player plays for now (Aarón Anselmino's entry names Atlético de Madrid with
£17,000,000, Alan Taratufolo's Aston Villa with £36,933,898, both in one list with a player of Brentford), the amounts
run up to £185M (three of 0, four of -1), and the objects sit in a hash table rather than in a club. Erling Haaland, whose contract
holds the 15% clause, has no entry: these are not the sell-on clauses, and look more like what clubs still owe for
players they bought (instalments or add-ons). What they are was not settled.

## Not known yet

- What holds the run of entries. They were found from the one pointer to a contract known to be an offer, then
  followed in both directions.
- Kind 1 against kind 2, and kind 6. The offer's `+0x6C` and `+0x78`, and its `+0x30` (mostly `0x10000000`,
  `0x10000040` or `0x40`).
- Where the solidarity payments are kept.
- A bid to the human manager's club while he decides: RootTourist found no contract for it, and thought of
  `db::TRANSFER_INFO` or `db::EXTRA_TRANSFER_PAYMENT_INFO` for the fee.
- The kinds of contract 9 and 13, which only contracts not yet in force hold (see `fm27-contracts.md`).
