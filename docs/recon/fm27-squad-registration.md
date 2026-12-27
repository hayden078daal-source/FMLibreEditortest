# FM27: registering players for a competition on any day

Notes for #312, which asks for a way to register a player in a competition's squad outside the registration period: one
signed after the deadline cannot play until the next. Read and tried on Steam build 27314995 (Windows), on saves of
June 2027 (West Ham) and of October and November 2033 (Slovan Bratislava), with the probe (`registrations`).

## In short

A player's registration is an entry of his own list of relations (`fm27-nationality.md` has the list): a team, the
relation 25, and the kind of list. The game looks for that entry when it asks whether he may play, so the editor
registers him by adding one, and takes him off by removing it, on any day (`crates/fmlibre-core/src/registration.rs`).

## The entry

16 bytes, as every relation:

| Offset | Holds |
| --- | --- |
| `+0x00` | pointer to the team (`db::TEAM`), not the club |
| `+0x08` | `u16`, 0 |
| `+0x0A` | `u8`, 4: the target is a team |
| `+0x0B` | `u8`, 25: registered |
| `+0x0C` | `u8`, the kind of list |
| `+0x0D` | 0, 0, and `0xFF` at `+0x0F` |

A player has an entry for each kind of list he is on. The list is grown in memory of the editor's own when it is full, as
for a nationality.

## The kinds of list

A competition's set of fixture rules (`fm27-league-rules.md`) says whether clubs register a squad for it: the kind of
list is a byte at `+0xF1`, the most players a byte at `+0xF0` (99 for no limit). Competitions of one kind share a list:
the Champions, Europa and Conference League have one, a nation's league another.

The rule `max_squad_size` of the same set says how many as well, for every club or, with a condition, for some (Major
League Soccer's). Of the 145 competitions with a list, 94 have the same number in both; the byte is 99 in 11 leagues
whose rule names one (Belgium 25, Norway 30, League One and League Two 22), and 40 have no such rule for every club. The
editor goes by the rule, which can be changed, and by the byte where there is none.

| Kind | Competitions | Most players |
| --- | --- | --- |
| 0 | UEFA's three club competitions | 25 |
| 2 | Copa Libertadores, Copa Sudamericana | 50 |
| 3 | AFC Champions League Elite | 35 |
| 4 | Major League Soccer | 30 |
| 8 | national leagues, 118 competitions | 25 in England, Spain and Italy, 28 in Türkiye, 99 in France and Germany |
| 13 | A-League | |
| 22, 28 | Brazil's state championships; its cup | |
| 23 | North American Champions Cup | 35 |
| 27 | Club World Cup | |
| 43 | UEFA Women's Champions League | |
| 11, 255 | none: the squads of national teams, and no list at all | |

9, 10, 15, 18, 21, 44 to 49 and 51 are others by continent. Entries of kind 19 belong to friendlies and of 21 to teams
under 20: the editor leaves what it finds no competition for out of its lists.

Which lists a team has is worked out from the competitions it has matches in, the club's league, and what its players
are registered for. Checked with the game's registration page for West Ham, and by the numbers for Slovan, Real Madrid,
Manchester City, LAFC (its league's list 26 of 30, the Champions Cup's 21 of 35) and Malmö.

## Tried in the game

On the save of Slovan Bratislava in November 2033, with the Champions League's registration closed:

- Jon Balda, registered by the editor, was shown as registered on the game's page after a day, could be picked, and
  played the match at Newcastle on 22 November.
- A 26th player, Dávid Balog, was registered over the limit of 25 the same way: the game showed him as registered and
  did nothing else about the number.
- Both were kept by a save and a load.

A page of the game keeps what it was built with during the day: a change shows there once a day has passed.

## On the Mac

Read with the probe on Steam build 27314995 for Apple silicon, on a save of 19 July 2027. The entry is the same, in the
list a player's `+0x2C0` leads to, and a set of fixture rules has the kind of list and the most players where Windows
has them (`+0xF1`, `+0xF0`): 8 and 25 for the Premier League, 8 and 28 for Türkiye's top division, 4 and 30 for Major
League Soccer. Arsenal had 21 players on its league's list and Liverpool 24. Saka was taken off Arsenal's and put back,
and Ethan Nwaneri registered and taken off again. Done once more and left so, it was on the game's registration page the
next day, and a save and a load kept it.

## Who needs no registering

The game's page says who may play without: "Players of the age of 20 or younger on 1/1/2033 who have been at the club
for 2 years do not have to be registered. Unregistered goalkeepers are allowed to play if two registered goalkeepers
are injured." In the Premier League it is an age alone. The game works this out for each player in one long function
(`+0x1cba3b0`), which was not decoded: the editor shows who is on a list and says that young players may not need one.

## The days a competition takes squads

UEFA's set has a table of entries of 0x40 bytes at `+0x18`, one for each day squads are registered by
(`fm27-league-rules.md`, "Competitions of no nation"). In one, the competition's UID is at `+0x14`, the day at `+0x08`,
counted from 1 January of the season's year (188, 202, 216, 230, and 408 for 12 February), and the most players at
`+0x26`; the last has 3 at `+0x27` and `+0x28`, for the three newcomers of February. The editor does not change them.

## Work permits

In eleven nations a player may be registered and still not play for want of a work permit: `fm27-nationality.md` has
where the game keeps it. The registration dialog says so beside him.

## What the game has of its own

The game has an action that lets a club register its squad at any time
(`TEAM_CONTAINER_ALLOW_SQUAD_REGISTRATION_ANYTIME_ACTION`), with bit 0 of the human manager's `+0x3FD`. It belongs to the
in-game editor sold with the game, and the editor neither switches it on nor needs it.

## Not known yet

- How the function that says who needs no registering counts a player's years at the club.
- What the game's own clubs do with a player the editor registered for them when they next register a squad.
- Which of the two numbers the game's own registration page goes by where the rule on a squad's size was changed.
