# FM27: secondary nationalities and homegrown status

Notes behind editing a player's secondary nationalities and homegrown status. They were read
from the Mac Steam build, on the July 2026 save, against the game's own eligibility page
(**Personal › Nationality Information** and **Nation / Club Eligibility**), which the
maintainer shared for Kenan Yıldız, Jamal Musiala and Achraf Hakimi.

## The list of relations

A player's first nationality is his `nation` pointer. Everything else lives in one list: the
person's relations. The pointer at `+0x2C0` in the player object (macOS; in the person block,
`+0x300` on Windows by the usual 0x40) leads to a record that starts with a list
`(begin, end, capacity)` of 16-byte entries:

| Offset | Field |
| --- | --- |
| `+0x00` | pointer to the target: a nation, club, person or competition |
| `+0x08` | `u16`, a count some relations use |
| `+0x0A` | `u8`, the kind of target: 1 a club, 3 a person, 7 a competition, 8 a nation |
| `+0x0B` | `u8`, the kind of relation |
| `+0x0C` | `u8`, a value: a strength, or a homegrown rule |
| `+0x0D` | `u8`, a second level |
| `+0x0F` | always `0xFF` |

The relations that matter here:

| Relation | Target | Value | The game shows |
| --- | --- | --- | --- |
| 9 | nation | 100, then 80 | a secondary nationality |
| 70 | nation | the rule | Nation Eligibility: trained in the nation |
| 72 | club | the rule | Club Eligibility: trained at the club |
| 101 | nation | 15 or 100 | not named: a nation the rules on foreigners count for him; 5 of 50,290 players have one, Germany or Uruguay |
| 109 | nation | 0 (level 255; the count is the days it has left) | no work permit needed there |

The others include favoured clubs (3), disliked clubs (4), people (1, 2) and time spent in a
nation (124).

Relation 109 is how the game lets players of the European Union who were in the United Kingdom
before Brexit play there without a work permit. On the Game Pass save of July 2027, 72 players
had it for England and 2 for Scotland (Youri Tielemans, Timothy Castagne, Daniel Bachmann;
Kristoffer Ajer for Scotland), all with a count of 514 or 515, which goes down by one a day: it
read 835 and 836 on the save of September 2026. The editor gives the relation as the game does (value
0, level 255), with the count of the first player of the save who has one, so that it ends with
theirs, or ten years where no one has it. Players with an ordinary work permit, such as Lisandro
Martínez at Manchester United, have nothing of the kind in their list: see "Work permits" below.

On the Mac (Steam build 26340721, the Arsenal save of 5 July 2027) it is the same: 117 players
have it for England (Daniel Bachmann, Thomas Kaminski, Timothy Castagne) and 4 for Scotland
(Kristoffer Ajer), with counts of 543 to 545 at `+0x08`. Rodri (Spain, Barcelona), whose list was
full, was given England (543 days left), grown, and put back with the probe.

Homegrown rules, by the game's code, as the eligibility page names them:

| Code | Rule |
| --- | --- |
| 1 | Homegrown 15-21 |
| 2 | Homegrown 0-21 |
| 5 | Homegrown 15-21 (excluding loans) |
| 10 | Homegrown 0-19 (1 year) |

Codes 3, 6, 7, 8, 11 and 12 occur too; the page has no name for them. Counted over the 50,290 players of a save of
August 2027 (Steam build 27314995):

- Of 1 and 2 a player has one alone at a club or a nation: 1 where he meets both, 2 where he was there before 15 only.
- 5 is held at Italian clubs alone, by 475 players without 1 there, and many have 1 without 5: it is the rule of Serie A
  and Serie B on players from the club (`homegrown_players_15_21_ignore_loans_from_club_in_squad`), which 1 does not meet.
- 8 is held at Norwegian clubs alone: the Eliteserien's `homegrown_players_0_21_ignore_loans_from_club_in_squad`.
- 7 is held at Italian clubs, never beside 5; 10 at English ones; 3, 6, 11 and 12 in other nations.

So the editor counts a player for a rule by the codes that meet it (`Training` in `squad_limits.rs`): 1 for "15-21", 1 or
2 for "0-21", 5 for "15-21" without loans, 5 or 8 for "0-21" without loans. The page's
**Nationality Eligibility** (for example "Italy, 4 Years In Nation") is not stored: the game
works it out.

Checked against the page:
- Yıldız: Germany (9), Germany and Italy (70, rule 1), FC Bayern and Juventus (72, rule 1),
  Juventus again with rule 5.
- Musiala: England and Nigeria (9), Germany (70, rule 1), England (70, rule 2), Chelsea (72,
  rules 2 and 10), FC Bayern (72, rule 1).
- Hakimi: Spain (9 and 70), Real Madrid (72).

## Room

Out of a sample of 3,636 lists, 94% were exactly as long as their capacity, and most held
1 to 8 entries. Their blocks are too small for the allocator's known size classes, so an entry
can seldom be added without allocating, which the editor never does. Changing or removing an
entry always works.

On the Game Pass save of July 2027 (10,655 players, `fmlibre-probe relation-kinds`): 8,372
players were trained at a club (relation 72), whose club the editor can point elsewhere, and 662
lists had room for one more entry. Of the 2,283 players trained at no club, 58 had room, 778
favoured or disliked a club (relations 3 and 4), 463 only favoured or disliked people (1 and 2),
and 984 had none of those.

None of the 10,655 lists had room past its length: after a load, every list is exactly as long
as what it holds (`fmlibre-probe relation-kinds`). Their buffers have no header: buffers of 16
to 160 bytes sit side by side, their own size apart, in blocks the game's allocator carves from
large regions; above that, in the size classes `layout.toml` names (`relation-blocks`). So no
other list has a bigger block to lend.

The editor grows a full list (`plan_relation_add`): it writes the entries and the new
one into memory of its own (`own_memory.rs`), with room for three more, and points the list's
begin, end and capacity at it. The old buffer stays as it was; the undo points the list back at
it. The game reads the list where it points, and keeps it in the save, which it writes from the
entries; on loading, it makes the list again in its own memory.

On the Mac (Steam build 26340721, arm64, the Arsenal save of 5 July 2027) the lists are as full:
2,832 of the 30,797 players trained at a club had room for another tie. Their buffers come from
the game's allocator without a header there too (`relation-blocks`: 16 bytes apart for 16, 192
for 176, 640 for 544), which takes a block it lets go of into its class's list of free blocks
wherever it is (see the [Mac notes](fm27-steam-macos.md#its-classes-and-how-it-takes-a-block-back)).
So a full list grows the same way, into memory the editor takes there with `mach_vm_allocate`, in
a block of its capacity's class and no larger than 4,096 bytes: Rodri's list of 12 entries, given
a training at Manchester City, read 13 with room for 3 more (a block of 256), and was put back.

Relations to people are kept on both sides: Bukayo Saka's list holds Ezri Konsa (relation 1,
count 5, value 60), and Konsa's holds Saka with the same values. Such an entry points into the
person's object, not at its start: a player's at `+0x288` (plus his person block's shift:
`+0x380` for a player who is also staff), a member of staff's at `+0x100` (Saka's other one is
Mikel Arteta's).

## Who is foreign, and who counts as a European

A squad rule on foreign players, or on those from outside the European Union (`non_eec_players_in_squad`), goes by two
lists of the nation whose league it is, read from the game's code and data on Steam build 27314995 (`nation_terms.rs`):

| Offset in a `db::NATION` | Holds |
| --- | --- |
| `+0x90` | (begin, end, capacity) of pointers to the terms on which its leagues take a player for their own |
| `+0xA8` | the same for the players they take for Europeans |
| `+0xC0` | (begin, end, capacity) of the agreements the nation is in, entries of 16 bytes: the agreement, the day it joined at `+0x08` and the day it leaves at `+0x0C` |
| `+0xF0`, `+0xF8` | pointers to its continent and its region (`+0xF8`, `+0x100` on the Mac) |

A term has one of five pointers set: a nation (`+0x00`), a continent (`+0x08`), a nation left out of the rest
(`+0x10`), a region (`+0x18`) or an agreement (`+0x20`), whose members it covers. Its first and last day are at
`+0x28` and `+0x2C`, day 1 of 1900 for none. The agreements are the six objects of `db::AGREEMENT`: 1 the European
Union, 2 the European Economic Area, 3 the Organisation of African, Caribbean and Pacific States (known by the town of
Cotonou), 4 the overseas territories, 5 the Organization of Turkic States, 6 the European Free Trade Association.

| Nation | Counts as a European there |
| --- | --- |
| Italy, Austria, Belgium, the Netherlands, Switzerland and most others | EU and EFTA |
| Spain | those, the Cotonou nations, the Turkic states, Morocco, Algeria, Tunisia, Russia, Ukraine, Serbia, Bosnia, Montenegro, Albania, North Macedonia, Moldova, Georgia, Armenia, Andorra |
| France | much the same, and Oceania but Australia and New Zealand |
| Denmark, Hungary, Romania | EU, EFTA and the Cotonou nations (in Denmark the Faroe Islands too) |
| Finland | all of Europe, the Cotonou nations, Morocco, Algeria, Tunisia |
| Greece, Czechia | EU, EFTA and some neighbours, Türkiye among them |
| Germany | EU, EFTA, Australia, Canada, Israel, Japan, South Korea, New Zealand, the United States |
| Portugal | EU, EFTA, Brazil |
| Türkiye, and any other with no terms outside the EU and EFTA | nobody: its rules do not ask |

The Mac keeps the terms alike, but for the two pointers in the table. On a save of 19 July 2027 (Steam build 27314995,
Apple silicon) the nations had 66 terms for players of their own and 212 for Europeans, 18 of them Spain's.

A nation's own by such terms: England, Scotland, Wales, Northern Ireland and Ireland take each other's (a region), the
first four the overseas territories'; Bosnia its neighbours; Japan seven nations of Southeast Asia; Russia four. A nation
outside the EU and EFTA takes those it counts as Europeans for its own as well.

The game asks this of a player's first nationality and of his relations 9, 109 and 101 (`+0xffe9b0` for Europeans,
`+0xffbcb0` for foreigners). The kinds of rule with an age in them (`non_eec_players_except_u23_in_squad`,
`non_eec_over_20_…`, `u23_eec_…`) leave the Cotonou agreement out, the plain ones do not. In Türkiye a player with a
senior cap for another nation is foreign whatever his second nationality.

Counted so in July 2027, the squads the game had registered in LaLiga (at most 3) and Ligue 1 (at most 4) were within
their limits at all 38 clubs. By the EEA's nations and Switzerland alone, Real Madrid had 6, and 14 clubs of Ligue 1 were
over.

## Work permits

A player who needs a permit to play where he is and has none is marked "Wp" in the game and cannot be
picked. He has one when two things say so (Steam build 27314995, a save of July 2027):

- the flag `0x04` of the byte at `+0x2A0` in the player;
- a record in the transfer manager's list at `+0x718` (begin, end, capacity: pointers to blocks of 0x18
  bytes, sorted by the player's row in the game's table of people).

| Offset | The record holds |
| --- | --- |
| `+0x00` | pointer to the nation the permit is for |
| `+0x08` | `u32`, the player's row (`+0x290` in the player) |
| `+0x0C`, `+0x0E` | `u16`, the matches he has played and missed with it |
| `+0x10` | `u16`, the year it was given in |
| `+0x12` | the day it was given on, where it holds for a year; day 1 of 1900 for one without an end |
| `+0x16` | `u8`, 1 for one that holds for a year |

The save had 1,031 records for its players with the flag, 45 of them with a day (England's "ESC" places, such as Edvin
Austbø's), which a second list at `+0x778` holds as well. The flag alone is not enough: with it and no record the
game went on marking the player.

Who needs one follows from the game's own permits and the players who lack one. The nations that ask for permits are the
four of the United Kingdom, Ireland, Austria, Denmark, Norway, Switzerland, Australia and South Africa (New Zealand has a
few whose rule did not come out):

| Nation of the club | Who needs none |
| --- | --- |
| England, Scotland, Wales, Northern Ireland | those not foreign there (British, Irish, of the overseas territories), and those with relation 109 |
| Ireland | the British, and those who count as Europeans |
| Austria, Denmark, Norway, Switzerland | those who count as Europeans, without the Cotonou agreement |
| Australia, South Africa | their own players only |

A second nationality counts. The permit is for the club's own nation (`+0xE8` in the club), also for the Welsh clubs that
play in England. By this rule 895 players at such clubs had what they need and 8 did not.

The game gives a permit as it makes a transfer. A player the editor moves at once gets the same: the flag and a record
without an end, in a block of the game's own heap. Two players moved to West Ham without one (Merino and Endrick), given
one with the probe, were no longer marked on the game's page the next day.

On the Mac the flag is the same bit at `+0x3A0`: the game set it as it moved ten foreigners to clubs in England and
Scotland (see [the notes on transfers](fm27-transfers.md)). The list is at `+0x720` of the transfer manager and the
player's row at `+0x390`, right before his UID as on Windows; the records are laid out alike. On a save of 19 July 2027
(Steam build 27314995, Apple silicon) it held 1,248 records, for the 1,247 players with the flag and for nobody else, 45
of them with a day.

Some players of that save lack one, such as Baran Yıldız at Newcastle United and six of Austria Wien's women. The probe
gave each of these seven a permit, read it back and took it away again. Yıldız's, given once more, was still there a day
later and after a save and a load. An Intel Mac reads the permits but gives none: the editor takes no memory of the
game's heap there.

## Checked in the game

With the probe holding the changes (`tie-set` and `tie-add` with `--hold`), the game's page
showed each at once:
- Yıldız's secondary nationality changed from Germany to England;
- Türkiye added to Musiala's, as a third secondary nationality;
- Hakimi's training changed from Spain, 15-21 to England, 0-21.

On the Windows Steam and Game Pass builds the record is at `+0x300` in the player, 0x40 further than on macOS
like the rest of the person, and the entries are laid out alike: Yıldız, Musiala and Hakimi read
exactly as above. A changed, an added and a removed entry were each restored with the probe and
undone in the app, on both builds.

Not yet checked: what a competition's homegrown rules make of a changed entry over a game day.

## Also seen

- `+0x2C8` points at the player's city of birth, whose nation is at `+0x20` (Regensburg,
  Germany for Yıldız).
- The international data at `+0x118` (`INTERNATIONAL_PLAYER_DATA`) lists the other national
  teams a player has played for: Victor Moses, England; Mateo Retegui, Argentina.
- FM27 keeps a person's appearance as the match engine's 3D face values
  (`MATCH_PERSON_APPEARANCE_INPUT`), not as a few fields.
