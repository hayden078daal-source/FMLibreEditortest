// The browser preview's people (see people.rs and promises.rs of the app): whom a fixture player or member of staff
// likes and dislikes, what he speaks, the jobs he would like, and the promises between him and his manager.

import type {
  Bond,
  ClubSummary,
  FmDate,
  Language,
  LoggedChange,
  PersonDetails,
  PersonPromise,
  PlayerSummary,
  StaffSummary,
} from "../types";

/** The fixtures a person's ties are drawn from. */
export interface PeopleFixtures {
  players: PlayerSummary[];
  staff: StaffSummary[];
  clubs: ClubSummary[];
}

type Person = PlayerSummary | StaffSummary;

const LANGUAGES: readonly Language[] = [
  "Arabic", "Croatian", "Danish", "Dutch", "English", "French", "German", "Greek", "Italian", "Japanese", "Norwegian",
  "Polish", "Portuguese", "Romanian", "Russian", "Serbian", "Spanish", "Swedish", "Turkish", "Ukrainian",
].map((name, index) => ({ id: index + 1, name }));

export const listLanguages = (): Language[] => [...LANGUAGES];

const NATIVE: Readonly<Record<string, string>> = {
  Türkiye: "Turkish",
  Spain: "Spanish",
  Brazil: "Portuguese",
  France: "French",
  Germany: "German",
  Italy: "Italian",
  Sweden: "Swedish",
  Portugal: "Portuguese",
  Netherlands: "Dutch",
};

const JOBS = [
  "manager", "assistant", "coach", "physio", "scout", "goalkeeping_coach", "fitness_coach", "set_piece_coach",
  "chairperson", "director_of_football", "youth_development", "loan_manager", "analyst", "sports_scientist",
  "technical_director",
];

/** What has become of a promise, in the order of the numbers a change has for it. */
const STATES: readonly PersonPromise["state"][] = ["open", "kept", "broken"];

/** The age from which the fixture's players have plans for the time after, as the game's have. */
const PLANS_FROM = 29;

/** What the editor set of a person, by "entity:uid"; the rest are as `drawn` makes them up. */
const kept = new Map<string, PersonDetails>();

const keyOf = (entity: "player" | "staff", uid: number) => `${entity}:${uid}`;

function drawn(person: Person, entity: "player" | "staff", all: PeopleFixtures, today: FmDate): PersonDetails {
  const { uid } = person;
  const pick = <T,>(list: readonly T[], step: number): T => list[(uid * 7 + step * 13) % list.length];
  const club = (step: number, strength: number, reason: number): Bond => {
    const to = pick(all.clubs, step);
    return { kind: "club", id: to.uid * 10 + 1, uid: to.uid, name: to.name, strength, reason };
  };
  const other = (step: number, strength: number, reason: number): Bond => {
    const to = pick(all.players.filter((player) => player.uid !== uid), step);
    return { kind: "person", id: to.uid * 10 + 2, uid: to.uid, name: to.name, strength, reason };
  };
  const manager = all.staff.find((member) => member.isHuman);
  const bonds = [
    club(1, 90, 1),
    club(2, 65, 2),
    ...(uid % 4 === 0 ? [club(3, -70, 0)] : []),
    ...[8, 5, 10].slice(0, uid % 4).map((reason, index) => other(index, 80 - index * 15, reason)),
    ...(uid % 5 === 0 ? [other(5, -55, 0)] : []),
  ];
  const native = LANGUAGES.find((language) => language.name === NATIVE[person.nation ?? ""]) ?? LANGUAGES[4];
  const own = person.club !== null && manager !== undefined && person.club === manager.club && uid !== manager.uid;
  const promises: PersonPromise[] =
    own && manager
      ? [
          {
            id: uid * 100 + 1,
            about: "playing_time",
            competition: null,
            given: false,
            otherUid: manager.uid,
            other: manager.name,
            from: today,
            until: { ...today, year: today.year + 1 },
            state: "open",
          },
          ...(uid % 2 === 0
            ? [
                {
                  id: uid * 100 + 2,
                  about: "reach",
                  competition: "Champions Cup",
                  given: false,
                  otherUid: manager.uid,
                  other: manager.name,
                  from: { ...today, year: today.year - 1 },
                  until: today,
                  state: "broken" as const,
                },
              ]
            : []),
        ]
      : [];
  return {
    // No club or person twice, as in the game.
    bonds: bonds
      .filter((bond, index) => bonds.findIndex((b) => b.kind === bond.kind && b.uid === bond.uid) === index)
      .sort((a, b) => Math.abs(b.strength) - Math.abs(a.strength)),
    languages: [
      { ...native, level: null },
      ...LANGUAGES.filter((language) => language.id !== native.id && (uid + language.id) % 11 === 0).map(
        (language, index) => ({ ...language, level: [9, 6, 3][index % 3] }),
      ),
    ],
    internationalRetired: entity === "player" && uid % 17 === 0,
    coachingLicence: entity === "staff" ? 1 + (uid % 7) : (person.age ?? 0) >= PLANS_FROM ? [0, 0, 7, -7, 6][uid % 5] : 0,
    jobInterests:
      entity === "staff" || (person.age ?? 0) >= PLANS_FROM
        ? Object.fromEntries(JOBS.map((job, index) => [job, 1 + ((uid * 3 + index * 7) % 20)]))
        : null,
    promises,
    managers:
      manager && manager.uid !== uid
        ? [{ uid: manager.uid, name: manager.name, strength: own ? [82, 55, 20, -30][uid % 4] : 0 }]
        : [],
  };
}

/** `person` of the details of a fixture player or member of staff. */
export function personOf(
  entity: "player" | "staff",
  person: Person,
  all: PeopleFixtures,
  today: FmDate,
): PersonDetails {
  const key = keyOf(entity, person.uid);
  const own = kept.get(key) ?? drawn(person, entity, all, today);
  // A human manager's own profile lists every promise he gave.
  if ("isHuman" in person && person.isHuman && !kept.has(key)) {
    const players = all.players.filter((player) => player.club !== null && player.club === person.club).slice(0, 5);
    const promises = players
      .flatMap((player) => personOf("player", player, all, today).promises.map((promise) => ({ player, promise })))
      .map(({ player, promise }) => ({ ...promise, given: true, otherUid: player.uid, other: player.name }));
    return { ...own, promises };
  }
  return own;
}

/** What a change to a person logs: the field, its values and what it is about; and how to take it back. */
export interface PersonChange {
  field: string;
  old: number;
  new: number;
  person?: LoggedChange["person"];
  back: () => void;
}

/** Keeps `after` for the person, and gives what puts him back as he was. */
function keep(entity: "player" | "staff", uid: number, before: PersonDetails, after: PersonDetails): () => void {
  kept.set(keyOf(entity, uid), after);
  return () => void kept.set(keyOf(entity, uid), before);
}

/** `set_bond`; none where nothing would change. */
export function changeBond(
  entity: "player" | "staff",
  uid: number,
  before: PersonDetails,
  to: { kind: Bond["kind"]; id: number; uid: number; name: string },
  strength: number,
  reason: number,
): PersonChange | null {
  const manager = before.managers.find((m) => m.uid === to.uid);
  const old = manager?.strength ?? before.bonds.find((bond) => bond.id === to.id || bond.uid === to.uid);
  const was = typeof old === "number" ? old : (old?.strength ?? 0);
  if (was === strength && (typeof old === "number" || (old?.reason ?? 0) === reason)) {
    return null;
  }
  const others = before.bonds.filter((bond) => bond !== old);
  const bonds = strength === 0 || manager ? others : [...others, { ...to, strength, reason }];
  const after: PersonDetails = {
    ...before,
    bonds: bonds.sort((a, b) => Math.abs(b.strength) - Math.abs(a.strength)),
    managers: before.managers.map((m) => (m === manager ? { ...m, strength } : m)),
  };
  return {
    field: `bond.${to.kind}`,
    old: was,
    new: strength,
    person: { name: to.name, ...(strength > 0 && { reason }) },
    back: keep(entity, uid, before, after),
  };
}

/** `set_language`; none where nothing would change. */
export function changeLanguage(
  entity: "player" | "staff",
  uid: number,
  before: PersonDetails,
  id: number,
  level: number | null,
): PersonChange | null {
  const language = LANGUAGES.find((candidate) => candidate.id === id);
  const old = before.languages.find((spoken) => spoken.id === id);
  if (!language || (old?.level ?? null) === level) {
    return null;
  }
  const others = before.languages.filter((spoken) => spoken.id !== id);
  const after = { ...before, languages: level === null ? others : [...others, { ...language, level }] };
  return {
    field: "language",
    old: old?.level ?? 0,
    new: level ?? 0,
    person: { name: language.name },
    back: keep(entity, uid, before, after),
  };
}

/** `set_international_retirement`; none where nothing would change. */
export function changeInternational(uid: number, before: PersonDetails, retired: boolean): PersonChange | null {
  if (before.internationalRetired === retired) {
    return null;
  }
  return {
    field: "international.retired",
    old: Number(!retired),
    new: Number(retired),
    back: keep("player", uid, before, { ...before, internationalRetired: retired }),
  };
}

/** `change_promise`; `number` turns a date into the log's number, and `date` back. None for a promise there is not. */
export function changePromise(
  entity: "player" | "staff",
  uid: number,
  before: PersonDetails,
  id: number,
  edit: { until: number } | "keep" | "remove",
  number: (date: FmDate) => number,
  date: (value: number) => FmDate | null,
): PersonChange | null {
  const promise = before.promises.find((candidate) => candidate.id === id);
  if (!promise) {
    return null;
  }
  const until = typeof edit === "object" ? date(edit.until) : promise.until;
  const promises =
    edit === "remove"
      ? before.promises.filter((candidate) => candidate !== promise)
      : before.promises.map((candidate) =>
          candidate !== promise ? candidate : edit === "keep" ? { ...promise, state: "kept" as const } : { ...promise, until },
        );
  const [field, old, now] =
    edit === "remove"
      ? ["promise.held", STATES.indexOf(promise.state) + 1, 0]
      : edit === "keep"
        ? ["promise.kept", STATES.indexOf(promise.state), 1]
        : ["promise.until", promise.until ? number(promise.until) : 0, edit.until];
  return {
    field: field as string,
    old: old as number,
    new: now as number,
    person: { name: promise.competition, about: promise.about },
    back: keep(entity, uid, before, { ...before, promises }),
  };
}
