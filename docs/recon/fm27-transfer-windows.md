# FM27: transfer windows

Notes for #313, which asks for transfer windows that can be opened at any time, so that clubs buy and sell in the game
itself. Read and tried on Steam build 27314995 (Windows), on saves of June 2027 and of October to December 2033, with
the probe (`windows`); the way the game asks for a window was first read on Game Pass 0.9.2562.0.

## In short

The game keeps no state "open". It works out whether a club is in a window from the days of its nation's windows, each
time it asks, so a day changed there opens a window or closes it at once. The days are made when a save is loaded, from
records the save keeps, so the editor writes them in both places (`crates/fmlibre-core/src/windows.rs`).

## The windows as played

A competition's rule group leads to its nation's rules as played (`+0x1E0`), those to an object for the windows
(`+0x78`), which has a list of pointers to them at `+0x90` and the year the season began in at `+0x1C8` (`u16`). A window
(`[windows]` in the layout):

| Offset | Type | Holds |
| --- | --- | --- |
| `+0x20` | 8 × 6 bytes | its days, below |
| `+0x70` | `i32` | the UID of the one competition it is for, −1 for any |
| `+0x7A`, `+0x7C` | `u16` | the first and the last season it is good for, 1900 for any |
| `+0x80` | `u8` | its place in the nation's list `trwi`; 255 for one the game made itself |
| `+0x82` | `u8` | what it is for: 1 transfers, 9 players without a club |
| `+0x83`, `+0x84` | `i8` | the highest and the lowest level of the divisions it is for, 0 for the top one, −1 for any |

A day is a `u16` to count from 1 January, used where the day of the month is 0 (Finland's), the day of the month at
`+0x02`, the month at `+0x04` and the season's year at `+0x05`, an `i8` (0 the year the season began in, 1 the one after,
−1 the one before: Chile's first window opens on 5 December before its season). The first of the eight is the day the
window opens this season and the fourth the day it closes; the second, third and eighth open it in the seasons to come,
the fifth, sixth and seventh close it.

On the save of December 2033 the top divisions of every nation had 1,029 windows, all of whose days could be read. The
ones numbered 255 are the game's own: UEFA's, and one for the Club World Cup.

## The records they are made from

The record all the rule files of a nation make together (the container of its men's teams `+0x570`, see
`fm27-league-rules.md`) and each of the files themselves (`+0x588`) hold `trwi` (`transfer_windows`), a list of records:

| Key | What it holds |
| --- | --- |
| `stdt`, `endt` | the first and last day, each a record of `dyom` (day of the month), `mont`, `year` (2000 or 2001, the season's first or second year) and `dyow` |
| `hidl`, `lwdl` | the highest and lowest division level the window is for; missing for any |
| `wnty` | 1 or missing for transfers, 9 for players without a club |
| `sdfd`, `edfd` | a competition's date to take the first or the last day from instead: England's summer window opens and closes with the Premier League's `summ` `open` and `summ` `clos` |
| `wnCT` | the time it closes, 2000 to 2300 |
| `desc`, `id`, `styr` | a name ("EFL Summer Window"; `summ`, `wint`, `free`) and the first year it is good for |

A `dyow` with a number moves the day to that weekday, on the day or before it. This season's two days come from the
record made together, the other six from the file's.

England has four windows: summer (15 June to 1 September, levels 0 to 3), two in January (level 0; levels 1 to 3) and
one for its non-league levels. Italy has four: summer, winter and two for players without a club.

## What a change writes

- The days as played: this season's two, and with "the seasons after too" the other six as well.
- The same day, month and year in the record made together, and for the seasons after in the files' records.
- Where a day is taken from a competition (`sdfd`, `edfd`) or moved to a weekday (`dyow`), that entry's key is changed
  to one the game does not know (`sdfx`, `edfx`, `dyox`), so the day in the record counts. The game keeps the entry.

A window is for every division of its nation between two levels, so a change is one for all of them. The days may lie
from the first day of the year the season began in to the season's last day, the day before the nation's next turn
(`season_update_day`): the game makes the windows of the season after it anew. Of 870 windows of August 2027 only the
Republic of Ireland's of the winter closed after the turn.

## Tried in the game

- **At once:** the first day of Italy's summer window moved from 29 June to 18 June 2027 opened it: the tile Transfer
  Window of the Recruitment page and the page itself followed on the same day.
- **The game's own clubs trade in it:** on 22 November 2033 Italy's and Spain's winter windows opened from 1 November by
  the editor. By 6 December clubs there had signed players from others (Rodrygo from Inter to Napoli, Bradley Burrowes
  from Aston Villa to AC Milan, Lovro Bači from Hoffenheim to Barcelona); in Germany, whose windows were left as they
  were, clubs had only moved players between their own teams.
- **Save and load:** the days were the same after it, as were England's, which had been taken from the Premier League's.
- **A new season:** a change for one season is gone at the turn, and one for the seasons after stays: LaLiga's winter
  window, given 2 January to 28 June, had those days in the new season and in the one after it.

The calendar the game makes of the windows (entries of 16 bytes with a day, a time and the window's number, two seasons
ahead) is made at a load. It leads to the news of a deadline day, not to whether a window is open: until the save is
loaded again, the news keep to the old days.

## On the Mac

Read with the probe on Steam build 27314995 for Apple silicon, on a save of 19 July 2027: 453 windows of 86 nations,
laid out as on Windows, England's and Italy's with the days above. What leads to them sits further on in three places: a
rule group's rules of its nation at `+0x1F0`, the season's year at `+0x1E0` of what holds the windows (2027 for 76 of
the nations), and the two records of a nation's container at `+0x578` and `+0x590` (`fm27-league-rules.md`, "On the
Mac").

The Premier League's summer window was made to close on 10 September, and then, with the seasons after it, to run from
10 June to 12 September. Each change was read back and undone with the probe. With 10 September for its last day, the
league's page said on 20 July that 52 days were left, and a save and a load kept it.

## How the game asks

The rule `CLUB_IS_IN_TRANSFER_WINDOW` takes the club's first team. Its league (`+0x50`, a `db::COMP`) leads to the
nation, the nation's container (`+0x108`, or `+0x110` for women) and the rules as played, and one long function finds the
window and its days for the level, the kind and the day.

Two things there look like switches and are not:

- **A team's `+0x2F` must never be written.** It says that the team is a national one, which is always in a window. Set
  for a club's team it stopped the game at the next page.
- A byte among the plugin's statics turns the windows off for the whole game. The page then reads "Restricted, −100
  days left": the game has no days to go by.

When a save is loaded, the game moves a day that falls on a weekend to the Monday after it in some nations: England's
last day (`WdDa` 1) set to Sunday 5 September 2027 was read as the 6th after a load, and Norway's first (`WdDa`, `WbDl`)
of Saturday 30 January 2027 as 1 February.

## Not known yet

- What `snst`, `snen`, `snrd`, `Ufss`, `WdDa`, `WbDl` and `WcSu` in a window's record are for.
- What the kinds 7 and 17 of a window are.
