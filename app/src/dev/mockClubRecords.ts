// The made-up lists of the fixture clubs, as `club_sponsorships` and `club_records` read them and `change_club_record`
// changes them: deals, debts, affiliated clubs, objectives and kits. They are kept while the page is open.

import { dateFromNumber, numberFromDate } from "../editing";
import type {
  Affiliation,
  ClubKits,
  ClubRecordEdit,
  ClubRecordNote,
  ClubRecords,
  ClubSummary,
  Debt,
  FmDate,
  KitPart,
  Objective,
  Sponsorship,
} from "../types";

/** What a fixture club has, all of it. */
interface Held {
  deals: Sponsorship[];
  debts: Debt[];
  affiliations: Affiliation[];
  /** Null for a club without a vision. */
  objectives: Objective[] | null;
  kits: ClubKits;
}

let lastId = 1;
const newId = () => 0x2_0000_0000 + 0x40 * lastId++;

const day = (number: number): FmDate => dateFromNumber(number)!;

function deal(kind: number, start: number, end: number, perSeason: number, years: number, today: FmDate, percent = 0) {
  const names: Record<number, string> = {
    1: "Main Kit",
    3: "Stadium",
    4: "General",
    8: "Away Kit",
    11: "Back of Shirt",
    12: "Shorts",
    19: "Shirt Sleeve",
    22: "Kit Manufacturer",
  };
  return {
    id: newId(),
    kind,
    name: names[kind] ?? null,
    start: day(start),
    end: day(end),
    years,
    total: perSeason * years,
    perSeason,
    percent,
    rises: kind === 22,
    reputation: 6000,
    ended: end < numberFromDate(today),
  } satisfies Sponsorship;
}

const debt = (
  kind: number,
  original: number,
  left: number,
  payment: number,
  interest: number,
  start: number,
  end: number,
): Debt => ({
  id: newId(),
  kind,
  original,
  left,
  payment,
  interest,
  start: day(start),
  end: day(end),
  monthly: payment > 0,
});

/** A new objective: `about` is what it is of, and `rest` whatever is unlike a plain one of the board for this season. */
const objective = (
  kind: number,
  importance: number,
  about: Objective["target"] = null,
  rest: Partial<Objective> = {},
): Objective => ({
  id: newId(),
  kind,
  target: about,
  number: null,
  range: null,
  importance,
  supporters: false,
  culture: false,
  year: null,
  goals: [],
  ...rest,
});

/** The objectives a club can be given, as the core has them: the code, the least and the most of its number. */
const AGES: [number, number] = [16, 45];
const OFFERED: NonNullable<ClubRecords["vision"]>["offered"] = [
  ...[0x96, 0x97, 0x98, 0x99, 0x9a, 0x9b, 0x9c, 0x9d, 0x78, 0x66, 0x67, 0x6a].map((kind) => ({
    kind,
    range: null,
    culture: true,
  })),
  ...[0x68, 0x69, 0x6b].map((kind) => ({ kind, range: AGES, culture: true })),
  ...[0x51, 0x52, 0x53].map((kind) => ({ kind, range: AGES, culture: false })),
  { kind: 0x54, range: [1, 5], culture: false },
  ...[0x55, 0x2e, 0x2b, 0x2d, 0x50, 0x2f].map((kind) => ({ kind, range: null, culture: false })),
];

function kitParts(shirt: number, second: number): KitPart[] {
  const kits = [
    { main: shirt, second, number: 0xffffff, shorts: 0xffffff, socks: shirt },
    { main: 0xf2f2ee, second: shirt, number: shirt, shorts: 0x1d2a44, socks: 0xf2f2ee },
    { main: 0x18181c, second: 0xe0b03c, number: 0xe0b03c, shorts: 0x18181c, socks: 0x18181c },
  ];
  const keepers = [0x2f9e5a, 0xe37222, 0x8f8f98];
  return kits.flatMap((kit, at) => [
    { id: newId(), kit: at, goalkeeper: false, part: 1, main: kit.main, second: kit.second, number: kit.number },
    { id: newId(), kit: at, goalkeeper: false, part: 4, main: kit.shorts, second: kit.second, number: kit.number },
    { id: newId(), kit: at, goalkeeper: false, part: 5, main: kit.socks, second: kit.second, number: kit.number },
    ...[1, 4, 5].map((part) => ({
      id: newId(),
      kit: at,
      goalkeeper: true,
      part,
      main: keepers[at],
      second: 0x101014,
      number: 0xffffff,
    })),
  ]);
}

const held = new Map<number, Held>();

function recordsOf(club: ClubSummary, clubs: readonly ClubSummary[], today: FmDate): Held {
  const known = held.get(club.uid);
  if (known) {
    return known;
  }
  const at = clubs.indexOf(club);
  const others = clubs.filter((other) => other !== club && other.women === club.women);
  const league = { what: "competition" as const, uid: club.leagueUid, name: club.league };
  const tie = (n: number, main: boolean, kind: number, fee: number, benefits: number[]): Affiliation => {
    const other = others[(at * 3 + n) % others.length];
    return {
      id: newId(),
      club: other.uid,
      name: other.name,
      main,
      kind,
      fee,
      benefits,
      start: day(20250701),
      end: null,
    };
  };
  const made: Held = {
    // The first club's list of deals is empty, and only the best known clubs owe something.
    deals:
      at === 0
        ? []
        : [
            deal(22, 20210701, 20270630, 143_171, 6, today, 15),
            deal(17, 20250702, 20280630, 0, 3, today),
            deal(1, 20260601, 20270630, 257_709, 1, today),
            deal(11, 20260701, 20270630, 42_951, 1, today, 35),
            deal(12, 20250701, 20260630, 73_017, 1, today),
          ],
    debts:
      at < 3
        ? [
            debt(1, 89_000_000, 71_509_286, 1_193_770, 580, 20250801, 20350630),
            debt(16, 16_000_000, 13_192_947, 280_701, 0, 20250801, 20300630),
            debt(8, 20_000_000, 20_000_000, 0, 0, 20250801, 20570630),
          ]
        : [],
    affiliations: [
      tie(1, true, 0x40, 0, [2, 3]),
      tie(2, false, 0x400, 250_000, [2, 14, 17]),
      tie(3, false, 0x800, 0, [3]),
      ...(at < 3 ? [4, 5, 6, 7, 8].map((n) => tie(n, false, [0, 0x20, 0x4000, 0x80, 0x1000][n - 4], 0, [2])) : []),
    ],
    objectives:
      at < 12
        ? [
            objective(0x07, 9, league, { goals: [0x01, 0x05, 0x07, 0x20, 0x24] }),
            objective(
              0x0a,
              5,
              { what: "competition", uid: 501, name: "National Cup" },
              { goals: [0x01, 0x09, 0x0a, 0x21] },
            ),
            objective(0xb4, 3, { what: "club", uid: others[0].uid, name: others[0].name }, { supporters: true }),
            objective(0x51, 2, null, { number: 30, range: AGES }),
            objective(0x2c, 10),
            objective(0x96, 7, null, { culture: true, supporters: true }),
            objective(0x78, 5, null, { culture: true }),
            objective(0x69, 2, null, { culture: true, number: 21, range: AGES }),
            objective(0x05, 7, league, { year: 2028 }),
            objective(0x02, 7, { what: "competition", uid: 502, name: "Continental Champions Cup" }, { year: 2029 }),
          ]
        : null,
    kits: {
      colours: club.colours,
      parts: kitParts(club.colours?.background ?? 0x7a263a, club.colours?.foreground ?? 0x1bb1e7),
    },
  };
  held.set(club.uid, made);
  return made;
}

/** The deals of a fixture club. */
export const mockDeals = (club: ClubSummary, clubs: readonly ClubSummary[], today: FmDate) =>
  recordsOf(club, clubs, today).deals;

/** `club_records`. */
export function mockRecords(club: ClubSummary, clubs: readonly ClubSummary[], today: FmDate): ClubRecords {
  const { debts, affiliations, objectives, kits } = recordsOf(club, clubs, today);
  return structuredClone({ debts, affiliations, vision: objectives && { objectives, offered: OFFERED }, kits });
}

/**
 * `change_club_record`: what the log has of it, and what undoes it. The numbers the real command works out of the terms
 * (a debt's payments, a deal's years) are only roughly those.
 */
export function changeRecord(
  club: ClubSummary,
  clubs: readonly ClubSummary[],
  today: FmDate,
  edit: ClubRecordEdit,
): { note: ClubRecordNote; back: () => void } {
  const has = recordsOf(club, clubs, today);
  const before = structuredClone(has);
  // Only the list the change is in goes back to what it was.
  const list = edit.list === "affiliates" ? "affiliations" : edit.list;
  const back = () => void held.set(club.uid, { ...recordsOf(club, clubs, today), [list]: before[list] });
  const swap = <T extends { id: number }>(
    list: T[],
    id: number | null,
    next: T | null,
  ): { before: T | null; after: T | null } => {
    const at = list.findIndex((one) => one.id === id);
    const was = at < 0 ? null : list[at];
    if (next === null) {
      list.splice(at, 1);
    } else if (at < 0) {
      list.push(next);
    } else {
      list[at] = next;
    }
    return { before: was, after: next };
  };
  const { id } = edit as { id: number | null };
  switch (edit.list) {
    case "deals": {
      const { terms } = edit;
      const was = has.deals.find((one) => one.id === id);
      const years = terms === null ? 0 : Math.max(1, Math.round((terms.end - terms.start) / 10_000));
      const next = terms && deal(terms.kind, terms.start, terms.end, terms.perSeason, years, today, was?.percent);
      return { note: { list: "deals", ...swap(has.deals, id, next && { ...next, id: id ?? next.id }) }, back };
    }
    case "debts": {
      const { terms } = edit;
      const was = has.debts.find((one) => one.id === id);
      const left = terms?.left ?? was?.left ?? 0;
      const next =
        terms &&
        debt(
          terms.kind,
          Math.max(was?.original ?? 0, left),
          left,
          Math.round(left / 48),
          terms.interest,
          numberFromDate(today),
          terms.end,
        );
      return {
        note: {
          list: "debts",
          ...swap(has.debts, id, next && { ...next, id: id ?? next.id, kind: was?.kind ?? next.kind }),
        },
        back,
      };
    }
    case "affiliates": {
      const was = has.affiliations.find((one) => one.id === id);
      const other = clubs.find((one) => one.uid === edit.other);
      const base = was ?? {
        id: newId(),
        club: other?.uid ?? 0,
        name: other?.name ?? null,
        main: edit.main ?? false,
        start: today,
        end: null,
      };
      return {
        note: { list: "affiliates", ...swap(has.affiliations, id, edit.terms && { ...base, ...edit.terms }) },
        back,
      };
    }
    case "objectives": {
      const list = (has.objectives ??= []);
      const { terms } = edit;
      const was = list.find((one) => one.id === id);
      const offered = OFFERED.find((one) => one.kind === terms?.kind);
      const next = terms && {
        ...(was ??
          objective(terms.kind, 1, null, {
            culture: offered?.culture,
            range: offered?.range ?? null,
            supporters: terms.supporters,
          })),
        kind: terms.kind,
        number: terms.number,
        importance: terms.importance,
      };
      return { note: { list: "objectives", ...swap(list, id, next) }, back };
    }
    case "kits": {
      const changed = edit.parts.map((part) => ({ ...has.kits.parts.find((one) => one.id === part.id)!, ...part }));
      const was = {
        colours: edit.colours && has.kits.colours,
        parts: has.kits.parts.filter((one) => edit.parts.some((part) => part.id === one.id)),
      };
      has.kits = {
        colours: edit.colours ?? has.kits.colours,
        parts: has.kits.parts.map((one) => changed.find((part) => part.id === one.id) ?? one),
      };
      if (edit.colours) {
        const old = club.colours;
        club.colours = edit.colours;
        return {
          note: { list: "kits", before: was, after: { colours: edit.colours, parts: changed } },
          back: () => {
            back();
            club.colours = old;
          },
        };
      }
      return { note: { list: "kits", before: was, after: { colours: null, parts: changed } }, back };
    }
  }
}
