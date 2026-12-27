// The browser preview's squad lists, eligibility checks and transfer windows (see registration.rs and windows.rs of the
// app): two lists for a fixture club, a league's and a cup's, and the windows of a nation's top divisions.

import type {
  CompetitionRules,
  Eligibility,
  FmDate,
  LimitCount,
  PermitState,
  PlayerSummary,
  RegistrablePlayer,
  SquadList,
  SquadListsRead,
  TransferWindow,
  WindowsRead,
} from "../types";

/** The nation the fixture clubs' league is in. */
const HOME = "Türkiye";

const isForeign = (p: PlayerSummary) => p.nation !== HOME;
/** Whom the lists count as trained in the nation: two foreigners in five came as boys. */
const isHomegrown = (p: PlayerSummary) => !isForeign(p) || p.uid % 5 < 2;
/** The fixture nations inside the EU. */
const isEuropean = (p: PlayerSummary) => !["Türkiye", "Brazil"].includes(p.nation ?? "");

/** Whom a limit counts, by the game's name for its kind. */
const COUNTED: Readonly<Record<string, (p: PlayerSummary) => boolean>> = {
  all_foreign_players_in_squad: isForeign,
  foreign_over_24_players_in_squad: (p) => isForeign(p) && (p.age ?? 0) >= 24,
  under_23_national_players_in_squad: (p) => !isForeign(p) && (p.age ?? 0) < 23,
  all_foreign_players_in_match_squad: isForeign,
  goalkeepers_in_squad: (p) => p.positions[0] === "gk",
  domestic_goalkeepers_in_squad: (p) => !isForeign(p) && p.positions[0] === "gk",
  homegrown_players_15_21_from_nation: isHomegrown,
  homegrown_players_15_21_from_club: (p) => p.uid % 9 === 0,
};

/** The fixture players given a work permit through the editor, by UID, while that is not undone. */
export const permitsGiven = new Set<number>();

/** `permit` of a player's details: one in eleven lacks the work permit he needs, and one in eleven has one. */
export const permitOf = ({ uid, club }: PlayerSummary): PermitState | null => {
  if (!club) {
    return null;
  }
  return permitsGiven.has(uid) || uid % 11 === 5 ? "has" : uid % 11 === 3 && uid % 7 !== 1 ? "lacks" : "notNeeded";
};

interface MockList {
  kind: number;
  most: number;
  competitions: SquadList["competitions"];
  limits: Omit<LimitCount, "members">[];
}

/** What the limits of the fixture lists share, and those that go by age. */
const LIMIT = { scope: "squad", agesOn: null, yearOlder: false } as const;
const BY_AGE = { agesOn: { year: 2026, month: 12, day: 31 }, yearOlder: true } as const;

const LISTS: readonly MockList[] = [
  {
    kind: 8,
    most: 28,
    competitions: [{ uid: 130286, name: "Trendyol Süper Lig", shortName: "Süper Lig", nationUid: 799, nation: HOME }],
    limits: [
      { ...LIMIT, kind: 21, name: "all_foreign_players_in_squad", atMost: true, value: 14 },
      { ...LIMIT, ...BY_AGE, kind: 368, name: "foreign_over_24_players_in_squad", atMost: true, value: 18 },
      { ...LIMIT, kind: 87, name: "goalkeepers_in_squad", atMost: true, value: 3 },
      { ...LIMIT, ...BY_AGE, kind: 430, name: "under_23_national_players_in_squad", atMost: false, value: 4 },
      { ...LIMIT, kind: 88, name: "domestic_goalkeepers_in_squad", atMost: false, value: 2 },
    ],
  },
  {
    kind: 0,
    most: 25,
    competitions: [
      { uid: 1301394, name: "UEFA Champions League", shortName: "Champions League", nationUid: null, nation: null },
    ],
    limits: [
      { ...LIMIT, kind: 38, name: "homegrown_players_15_21_from_club", atMost: false, value: 4 },
      { ...LIMIT, kind: 39, name: "homegrown_players_15_21_from_nation", atMost: false, value: 8 },
    ],
  },
];

/** Who is on a club's lists, by club and kind; made when a club is first asked for: its best players. */
const registered = new Map<string, Set<number>>();

const onList = (players: readonly PlayerSummary[], club: number, { kind, most }: MockList) => {
  const key = `${club}:${kind}`;
  const known = registered.get(key);
  if (known !== undefined) {
    return known;
  }
  const best = players.filter((p) => p.clubUid === club).sort((a, b) => b.currentAbility - a.currentAbility);
  // The league's list is full; the cup's has two places left.
  const made = new Set(best.slice(0, kind === 8 ? most : most - 2).map(({ uid }) => uid));
  registered.set(key, made);
  return made;
};

/** `squad_lists`. */
export function squadLists(players: readonly PlayerSummary[], club: { uid: number; name: string }): SquadListsRead {
  const own = players.filter((p) => p.clubUid === club.uid);
  const rows: RegistrablePlayer[] = own.map((p, at) => ({
    ...p,
    team: at % 6 === 5 ? 1 : 0,
    onLoan: at % 11 === 7,
    lacksPermit: permitOf(p) === "lacks",
  }));
  return {
    unavailable: null,
    club: club.name,
    teams: [
      { index: 0, kind: 0, ageLimit: null },
      { index: 1, kind: 11, ageLimit: 19 },
    ],
    players: rows,
    lists: LISTS.map((list) => ({
      team: 0,
      kind: list.kind,
      most: list.most,
      competitions: list.competitions,
      registered: [...onList(players, club.uid, list)],
      limits: list.limits.map((limit) => {
        const members = own.filter(COUNTED[limit.name]).map(({ uid }) => uid);
        // The fixture club has more foreigners than the real league lets in: its limit is as many as it has registered.
        const now = members.filter((uid) => onList(players, club.uid, list).has(uid)).length;
        return { ...limit, value: limit.kind === 21 ? now : limit.value, members };
      }),
    })),
  };
}

/** Puts a player on a list or takes him off it: the list's competitions, or null when he was as wanted already. */
export function setRegistered(
  players: readonly PlayerSummary[],
  club: number,
  kind: number,
  uid: number,
  wanted: boolean,
): string[] | null {
  const list = LISTS.find((one) => one.kind === kind);
  if (list === undefined) {
    return null;
  }
  const now = onList(players, club, list);
  if (now.has(uid) === wanted) {
    return null;
  }
  if (wanted) {
    now.add(uid);
  } else {
    now.delete(uid);
  }
  return list.competitions.map(({ name }) => name);
}

/** `player_eligibility`. */
export function eligibility(player: PlayerSummary, rules: CompetitionRules): Eligibility {
  const scopeOf = (name: string) =>
    name.endsWith("_in_match_squad") ? ("matchSquad" as const) : name.endsWith("_in_11") ? ("eleven" as const) : ("squad" as const);
  return {
    competition: { uid: rules.uid, name: rules.name, nationUid: rules.nationUid, nation: rules.nation },
    foreign: rules.nation === null ? null : player.nation !== rules.nation,
    // Türkiye's leagues make no difference between Europeans and others.
    european: rules.nation === null || rules.nation === "Türkiye" ? null : isEuropean(player),
    permit: rules.nation === null ? null : permitOf(player),
    limits: rules.current.flatMap(({ kind, name, compare, value }) => {
      const counts = name === null ? undefined : COUNTED[name];
      return name === null || counts === undefined
        ? []
        : [
            {
              ...(/(over|under)_\d+_/.test(name) ? BY_AGE : LIMIT),
              kind,
              name,
              scope: scopeOf(name),
              atMost: compare < 0,
              value,
              counts: counts(player),
            },
          ];
    }),
  };
}

const day = (year: number, month: number, date: number): FmDate => ({ year, month, day: date });
const after = (date: FmDate | null, years: number) => date && { ...date, year: date.year + years };
const numberOf = (date: FmDate) => date.year * 10_000 + date.month * 100 + date.day;

const windowOf = (index: number, opens: FmDate, closes: FmDate, rest: Partial<TransferWindow> = {}): TransferWindow => ({
  index,
  kind: "transfers",
  highestLevel: 0,
  lowestLevel: 3,
  opens,
  closes,
  nextOpens: after(opens, 1),
  nextCloses: after(closes, 1),
  open: false,
  changeable: true,
  first: day(2026, 6, 20),
  last: day(2027, 6, 19),
  ...rest,
});

/** The windows of the fixtures' nations: every division of one has the same. The summer's is open on the mock's day. */
const windowsNow: TransferWindow[] = [
  windowOf(0, day(2026, 7, 1), day(2026, 9, 11), { open: true }),
  windowOf(1, day(2027, 1, 11), day(2027, 2, 9)),
  windowOf(2, day(2026, 7, 1), day(2027, 2, 9), { kind: "freeAgents", open: true }),
  windowOf(3, day(2027, 6, 1), day(2027, 6, 10), { changeable: false, nextOpens: null, nextCloses: null }),
];

/** `transfer_windows`. */
export const mockWindows = (): WindowsRead => ({ unavailable: null, windows: structuredClone(windowsNow) });

/** Gives a window other days, `today` telling whether it is open; answers what puts its old ones back. */
export function setWindow(index: number, opens: FmDate, closes: FmDate, later: boolean, today: FmDate) {
  const window = windowsNow.find((one) => one.index === index);
  if (window === undefined) {
    return null;
  }
  const before = { ...window };
  const isOpen = (from: FmDate, to: FmDate) => numberOf(from) <= numberOf(today) && numberOf(today) <= numberOf(to);
  Object.assign(window, {
    opens,
    closes,
    ...(later && { nextOpens: after(opens, 1), nextCloses: after(closes, 1) }),
    open: isOpen(opens, closes),
  });
  return { before, back: () => void Object.assign(window, before) };
}
