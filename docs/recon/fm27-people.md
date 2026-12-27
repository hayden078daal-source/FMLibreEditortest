# FM27: whom people like, what they speak, what they plan and what they promise

Read and tried on Steam build 27314995 (Windows), on a West Ham save of July 2027, with the probe (`person`) and against
the game's own pages: a player's Personal page, its hover texts and Dynamics → Promises. Every value below was written,
seen on those pages, and still there after a save and a load.

A **person block** is the part players and staff share (`fm27-staff.md`): in a player's object, a member of staff's and a
human manager's alike.

## Clubs and people he likes or does not

A relation in the person's list (`fm27-nationality.md` has the list and its 16-byte entries):

| Relation (`+0x0B`) | Target (`+0x00`, its kind at `+0x0A`) |
| --- | --- |
| 1 | a favourite person (person block, 3) |
| 2 | a disliked person (person block, 3) |
| 3 | a favourite club (club, 1) |
| 4 | a disliked club (club, 1) |
| 10 | none: retired from international football |

- **Strength**: `u8` at `+0x0C`, 1 to 100. The Personal page lists the favoured clubs and people from 50 up; it has no
  list of the disliked ones.
- **Reason**: `i16` at `+0x08`, 0 for a dislike. For a club: 1 as a supporter, 2 as a player, 3 as a manager, 4 as a
  member of staff. For a person: 1 parent, 2 sibling, 3 child, 4 relative, 5 team-mate, 6 manager, 7 player, 8 staff,
  9 idol, 10 friend, 11 youth staff.
- **Origin**: `u8` at `+0x0D`, `0x4F` for one of the database, 0 for one the game made in the career, which fades. The
  editor writes `0x4F`, so that a tie it sets lasts; an undo puts the game's own byte back.
- Nobody of 78,569 people holds two likes or two dislikes of the same club or person. A liking is mirrored in the other
  person's list for about 70% of the friends and team-mates; the editor writes his side only.
- The most one person likes is 61 others, the most he dislikes 27.

### The relationship with the manager

The word beside **Relationship With You** is that same relation to the human manager's person block, with the reason 6:

| Strength | The game's word |
| --- | --- |
| liked, 76 and up | Very Close |
| liked, 51 to 75 | Close |
| liked, 11 to 50 | Acquaintance |
| up to 10 either way | none |
| disliked, 11 to 50 | Distant |
| disliked, 51 to 75 | Adversary |
| disliked, 76 and up | Rival |

### Retired from international football

Relation 10 has no target: `00 00 00 0A 64 FF 00 FF` from `+0x08`. The Personal page says "Retired from international
football" with it, and his country calls him up again without it.

## Languages

- **Native**: `u8` at person `+0x8C`, the row of the language in the game's table of 126 (`fm27-object-pools.md`), `0xFF`
  for that of the nation he is from.
- **The others**: a list of pointers at `+0xF0` to records of 16 bytes: a pointer to the `db::LANGUAGE` and, at `+0x08`,
  how well he speaks it, 1 to 10. The page says Fluent from 8, Good from 5 and Basic below.
- A language's name is an FM string at `+0x18`. The last five rows (121 to 125) are not languages people speak, and the
  editor leaves them out.

## The jobs he would like, and his coaching licence

- **Interest in jobs**: person `+0xD0` points at a record of 15 bytes, one per job, 1 to 20 each, in this order: manager,
  assistant, coach, physio, scout, goalkeeping coach, fitness coach, set piece coach, chairperson, director of football,
  head of youth development, loan manager, analyst, sports scientist, technical director. Everyone of 29 and up has it,
  and hardly anyone younger: the game makes it, and only then has "plans for the future".
- **Coaching licence**: `i8` at `+0x13C`: 1 Continental Pro, 2 Continental A, 3 B, 4 C, 5 National A, 6 B, 7 C, 0 and 8
  none, and the same below 0 while he studies for it. A player may be sent on a course while he has some interest in a
  coaching job, and not the highest licence yet.

## Promises

A promise is a record of `0x60` bytes, held by three lists of pointers: the giver's and the receiver's (person `+0xD8`
points at the list) and the one of every promise, at `+0xF8` of the game's `INTERACTION_MANAGER`. The save had 1,068.

| Offset | Holds |
| --- | --- |
| `+0x00` | `u32`, how many lists hold it: 3 |
| `+0x18` | the giver (person block): a manager for most |
| `+0x20` | the receiver |
| `+0x38`, `+0x3C` | the days it runs from and to |
| `+0x44` | `i32`, what the kind needs: a competition, a level of the facilities, a squad number |
| `+0x4E` | `u16`, the kind: what it is about (`promises.rs` groups the kinds by the game's own texts) |
| `+0x53` | `u8`, 1 once it is settled |
| `+0x56` | `u8`, the result: 1 kept, 2 and 3 not |

Tried in the game:

- **A later last day** (`+0x3C`): the Promises page counts the days left to the new one.
- **Kept** (`+0x53` and `+0x56` to 1): the page says "Succeeded" at once, and the player's complaint about it is gone the
  next day.
- **Taken away**: the pointer out of the three lists. The page drops it on the next day. The record itself stays, so an
  undo puts the pointers back.

A page of the game keeps what it showed for the day: a change shows after a day, or on a page not opened that day.

## People who left football

Once a save is loaded, a person who left football is a record of `0x30` bytes in his place, in the same table: his UID
where the others have it, and two names (`db::RETIRED_PERSON_NAME_POINTERS` at `+0x20` and `+0x28`, or
`db::RETIRED_PERSON_NAME_STRINGS`). 29,731 of the 116,097 people on this save. A tie or a promise may point at one, so a
person block is checked by its class before anything else of it is read.

## On the Mac

Read with the probe on Steam build 27314995 for Apple silicon, on a save of 19 July 2027. The game keeps all of the
above there, in records laid out as on Windows; two things about a person's object differ.

- **Where a person's fields are**: 0x30 earlier in the person block, which on Windows starts with the UID and the names
  and on the Mac ends with them.
- **What points at a person**: a tie, a promise or a contract leads to that last part, the one with his UID, `+0x110` in
  the person block; on Windows the block itself starts with it, so the two are one address.

| In the person block | Windows | Mac |
| --- | --- | --- |
| The language he grew up with | `+0x8C` | `+0x5C` |
| His interest in jobs | `+0xD0` | `+0xA0` |
| His promises | `+0xD8` | `+0xA8` |
| The languages he learned | `+0xF0` | `+0xC0` |
| His coaching licence | `+0x13C` | `+0x10C` |

Counted over the save's 40,312 players and 25,205 members of staff: the first language is that of the person's nation
(Spanish for 4,651 from Spain, French for 3,676 from France), all 27,620 records of the others lead to a language, 4,019
of the 4,049 players of 29 and up have an interest in jobs and 17 of the 16,107 younger ones, and the licences run from
-7 to 8. The `INTERACTION_MANAGER` had 876 promises at `+0xF8`, each also in the lists of the two people it names.

A favourite club, a favourite person, the relationship with the manager, a language, a retirement from international
football and a promise (its last day, kept, taken away) were each changed with the probe, read back and undone. Set for
Saka and left so, all but the promise were on his Personal page the next day, with the words above, and a save and a
load kept them. A broken promise that was made to count as kept was "Succeeded" on the Promises page at once.
