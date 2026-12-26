// The browser preview's staff at work (see staff_style.rs, staff_ratings.rs, tendencies.rs, knowledge.rs and
// backroom.rs of the core): how a fixture member of staff works, how good he is at each kind of training and each job,
// what he tends to do, the nations he knows, and Best staff for a club. The figures are made up, near enough to the
// real ones to look at.

import { FORMATION_PLACES, MANAGER_TRAITS, SET_PIECES, STYLE_RATINGS, TENDENCIES, TRAINING } from "../staffStyle";
import type {
  Attribute,
  BackroomPick,
  BackroomPlace,
  BackroomPlan,
  BackroomRequest,
  Nation,
  NationKnowledge,
  StaffStyle,
  StaffSummary,
  Tendency,
} from "../types";
import type { PersonChange } from "./mockPeople";

const WITH_THE_BALL = [0x04, 0x1d, 0x1c, 0x03, 0x07, 0x16, 0x1b, 0x3e, 0x23, 0x1e, 0x3f, 0x40, 0x41, 0x45];
const WITHOUT_THE_BALL = [0x16, 0x04, 0x21, 0x20, 0x07, 0x1b, 0x3e, 0x1d, 0x1e, 0x23, 0x3f, 0x40, 0x45, 0x41];
const PREFERRED_JOBS = [
  0, 16, 20, 2, 34, 26, 22, 64, 62, 60, 50, 12, 40, 48, 38, 46, 44, 14, 58, 86, 88, 10, 6, 4, 70, 66,
];

const RATINGS: readonly string[] = [...STYLE_RATINGS.playing, ...STYLE_RATINGS.running, ...STYLE_RATINGS.board];
const FORMATION_FIELDS = [...FORMATION_PLACES, ...FORMATION_PLACES.map((place) => `${place}_out`)];

/** The fields of how a member of staff works, as the real table has them: each with its choices, if it has any. */
export const STYLE_FIELDS: readonly { key: string; min: number; max: number; choices: number[] | null }[] = [
  ...RATINGS.map((key) => ({ key: `style.${key}`, min: 1, max: 20, choices: null })),
  { key: "coaching_focus", min: 0, max: 9, choices: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9] },
  ...["first", "second"].map((key) => ({ key: `preferred_job.${key}`, min: 0, max: 88, choices: PREFERRED_JOBS })),
  ...FORMATION_FIELDS.map((key, index) => ({
    key: `formation.${key}`,
    min: 3,
    max: 0x45,
    choices: index < FORMATION_PLACES.length ? WITH_THE_BALL : WITHOUT_THE_BALL,
  })),
  ...SET_PIECES.map((key) => ({
    key: `set_piece.${key}`,
    min: 0,
    max: key === "delivery" ? 1 : 2,
    choices: key === "delivery" ? [0, 1] : [0, 1, 2],
  })),
  ...MANAGER_TRAITS.map((key) => ({ key: `manager.${key}`, min: 1, max: 100, choices: null })),
];

/** How the fixture member of staff `uid` works, as generated. */
export function styleOf(uid: number, human: boolean): StaffStyle {
  const drawn = (step: number, many: number) => (uid * 31 + step * 17 + ((uid >> 3) * step) % 7) % many;
  return {
    ratings: Object.fromEntries(RATINGS.map((key, index) => [key, human ? 0 : 4 + drawn(index, 14)])),
    coachingFocus: human ? 0 : drawn(3, 10),
    preferredJobs: [PREFERRED_JOBS[drawn(1, 8)], PREFERRED_JOBS[drawn(2, 12)]],
    formations: FORMATION_FIELDS.map((_, index) =>
      human ? 0 : (index < 4 ? WITH_THE_BALL : WITHOUT_THE_BALL)[drawn(index, 14)],
    ),
    setPieces: SET_PIECES.map((key, index) => (human ? 3 : drawn(index, key === "delivery" ? 2 : 3))),
  };
}

/** The seven traits of the human manager. */
export const managerTraitsOf = (uid: number): Record<string, number> =>
  Object.fromEntries(MANAGER_TRAITS.map((key, index) => [key, 25 + ((uid + index * 37) % 60)]));

/** Writes `value` into the place of `style` the field `group.name` stands for; false for a field that is not one. */
export function writeStyle(style: StaffStyle, group: string, name: string, value: number): boolean {
  switch (group) {
    case "style":
      style.ratings[name] = value;
      return true;
    case "coaching_focus":
      style.coachingFocus = value;
      return true;
    case "preferred_job":
      style.preferredJobs[name === "first" ? 0 : 1] = value;
      return true;
    case "formation":
      style.formations[FORMATION_FIELDS.indexOf(name)] = value;
      return true;
    case "set_piece":
      style.setPieces[SET_PIECES.findIndex((key) => key === name)] = value;
      return true;
    default:
      return false;
  }
}

/** The value of the field `group.name` of `style`; undefined for a field that is not one of it. */
export function readStyle(style: StaffStyle, group: string, name: string): number | undefined {
  switch (group) {
    case "style":
      return style.ratings[name] || undefined;
    case "coaching_focus":
      return style.coachingFocus;
    case "preferred_job":
      return style.preferredJobs[name === "first" ? 0 : 1];
    case "formation":
      return style.formations[FORMATION_FIELDS.indexOf(name)];
    case "set_piece":
      return style.setPieces[SET_PIECES.findIndex((key) => key === name)];
    default:
      return undefined;
  }
}

type Attributes = Record<string, Attribute>;

const TRAINING_ATTRIBUTES: Readonly<Record<string, readonly string[]>> = {
  attacking_tactical: ["attacking", "tactical"],
  attacking_technical: ["attacking", "technical"],
  defending_tactical: ["defending", "tactical"],
  defending_technical: ["defending", "technical"],
  possession_tactical: ["possession", "tactical"],
  possession_technical: ["possession", "technical"],
  goalkeeping: ["goalkeeping", "goalkeeping"],
  fitness: ["fitness", "fitness"],
  set_pieces: ["set_pieces", "set_pieces"],
};

const mean = (attributes: Attributes, keys: readonly string[]): number =>
  keys.reduce((sum, key) => sum + (attributes[key]?.value ?? 1), 0) / keys.length;

/** How good he is at a kind of training, 0 to 100. */
const trainingRating = (attributes: Attributes, kind: string): number =>
  Math.round(5 * (0.35 * mean(attributes, ["determination", "authority", "motivating"]) + 0.65 * mean(attributes, TRAINING_ATTRIBUTES[kind])));

const halfStars = (rating: number): number => Math.max(1, Math.min(10, Math.floor(rating / 9)));

/** The half stars of every kind of training. */
export const coachingOf = (attributes: Attributes): Record<string, number> =>
  Object.fromEntries(TRAINING.map((kind) => [kind, halfStars(trainingRating(attributes, kind))]));

const JOB_ATTRIBUTES: Readonly<Record<number, readonly string[]>> = {
  16: ["tactical_knowledge", "motivating", "authority", "tactical", "people_management"],
  20: ["people_management", "motivating", "judging_ability", "tactical_knowledge"],
  2: ["attacking", "defending", "possession", "tactical", "technical"],
  34: ["goalkeeping", "authority", "determination"],
  26: ["fitness", "authority", "determination"],
  22: ["set_pieces", "tactical", "authority"],
  60: ["data_analysis", "tactical_knowledge"],
  12: ["physiotherapy", "determination"],
  48: ["sports_science", "determination"],
  14: ["judging_ability", "judging_potential", "tactical_knowledge"],
  58: ["data_analysis", "judging_ability", "judging_potential"],
  64: ["working_with_youngsters", "judging_potential", "people_management"],
  86: ["judging_potential", "negotiating"],
  10: ["negotiating", "judging_ability", "judging_staff"],
};

/** The jobs rated as the ones they are the head of. */
const HEAD_OF: Readonly<Record<number, number>> = { 62: 60, 50: 12, 40: 48, 44: 14, 88: 10 };

const jobRating = (attributes: Attributes, job: number): number =>
  Math.round(5 * mean(attributes, JOB_ATTRIBUTES[HEAD_OF[job] ?? job] ?? ["determination"]));

/** The jobs by how well his attributes suit them, the best first. */
export const suitsOf = (attributes: Attributes): [number, number][] =>
  Object.keys(JOB_ATTRIBUTES)
    .map((job): [number, number] => [Number(job), jobRating(attributes, Number(job))])
    .sort((a, b) => b[1] - a[1]);

// Tendencies and nations -------------------------------------------------------------------------------------------

const ALL_TENDENCIES: readonly number[] = Object.values(TENDENCIES).flat();

/** What the editor set of a member of staff, by UID; the rest are as made up. */
const tendencies = new Map<number, Tendency[]>();
const knowledge = new Map<number, NationKnowledge[]>();

export const tendenciesOf = (uid: number): Tendency[] =>
  tendencies.get(uid) ??
  ALL_TENDENCIES.filter((id) => (uid + id * 5) % 6 === 0).map((id) => ({ id, value: 1 + ((uid * 3 + id * 11) % 20) }));

/** `set_tendency`; none where nothing would change. */
export function changeTendency(uid: number, { id, value }: Tendency): PersonChange | null {
  const before = tendenciesOf(uid);
  const old = before.find((one) => one.id === id)?.value ?? 0;
  if (old === value) {
    return null;
  }
  const others = before.filter((one) => one.id !== id);
  tendencies.set(uid, value === 0 ? others : [...others, { id, value }]);
  return { field: `tendency.${id}`, old, new: value, back: () => void tendencies.set(uid, before) };
}

export function knowledgeOf(uid: number, own: { uid: number; name: string } | null, nations: readonly Nation[]) {
  const held = knowledge.get(uid);
  if (held) {
    return held;
  }
  const known: NationKnowledge[] = own ? [{ ...own, women: false, level: 100 }] : [];
  nations.forEach((nation, index) => {
    if (nation.uid !== null && nation.uid !== own?.uid && (uid + index * 7) % 5 === 0) {
      known.push({ uid: nation.uid, name: nation.name, women: index % 6 === 5, level: 5 + ((uid + index * 23) % 90) });
    }
  });
  return known.sort((a, b) => b.level - a.level);
}

/** `set_nation_knowledge`; none where nothing would change. */
export function changeKnowledge(
  uid: number,
  before: NationKnowledge[],
  nation: { uid: number; name: string },
  women: boolean | null,
  level: number | null,
): PersonChange | null {
  const kind = women ?? before.filter((one) => one.women).length * 2 > before.length;
  const same = (one: NationKnowledge) => one.uid === nation.uid && one.women === kind;
  const old = before.find(same)?.level ?? null;
  if (old === level) {
    return null;
  }
  const others = before.filter((one) => !same(one));
  const after = level === null ? others : [...others, { ...nation, women: kind, level }];
  knowledge.set(uid, after.sort((a, b) => b.level - a.level));
  return {
    field: "knowledge",
    old: old ?? 0,
    new: level ?? 0,
    person: { name: nation.name, ...(kind && { about: "women" }) },
    back: () => void knowledge.set(uid, before),
  };
}

// Best staff --------------------------------------------------------------------------------------------------------

/** The jobs a team is made of, in the order to show them, with the most of each a club has. */
export const BACKROOM_JOBS: readonly (readonly [number, number])[] = [
  [20, 6], [2, 12], [34, 4], [26, 6], [22, 2], [62, 1], [60, 10], [50, 1], [12, 12], [40, 1], [48, 10], [44, 1],
  [14, 30], [58, 10], [64, 1], [86, 1], [88, 1], [10, 1],
];

const SHARES = [["attacking_tactical", "attacking_technical"], ["defending_tactical", "defending_technical"], ["possession_tactical", "possession_technical"]];

const trainingOf = (job: number, place: number): string[] =>
  job === 2 ? SHARES[place % SHARES.length] : ({ 34: ["goalkeeping"], 26: ["fitness"], 22: ["set_pieces"] }[job] ?? []);

/** What the fixture's staff are paid, and how good they are, for `planBackroom`. */
export interface BackroomFixtures {
  staff: readonly StaffSummary[];
  attributes: (member: StaffSummary) => Attributes;
  wage: (member: StaffSummary) => number;
  woman: (uid: number) => boolean;
}

/** `plan_backroom`: for every place the best one the wages still hold, the club's own first where he is as good. */
export function planBackroom(
  club: { uid: number; women: boolean },
  request: BackroomRequest,
  { staff, attributes, wage, woman }: BackroomFixtures,
): BackroomPlan {
  const without = new Set(request.without);
  const own = staff.filter((one) => one.clubUid === club.uid && !one.isHuman);
  const pick = (member: StaffSummary, job: number, training: string[]): BackroomPick => {
    const held = attributes(member);
    const rating =
      training.length > 0
        ? Math.round(training.reduce((sum, kind) => sum + trainingRating(held, kind), 0) / training.length)
        : jobRating(held, job);
    return {
      uid: member.uid,
      name: member.name,
      age: member.age,
      nationUid: member.nationUid,
      club: member.club,
      clubUid: member.clubUid,
      rating,
      halfStars: training.length > 0 ? halfStars(rating) : null,
      wage: wage(member),
    };
  };
  const taken = new Set<number>();
  const places: BackroomPlace[] = [];
  const asked = new Set(Object.keys(request.places).map(Number));
  const current = own.filter((one) => one.job !== null && asked.has(one.job));
  let bill = 0;
  for (const [job] of BACKROOM_JOBS) {
    const holders = current.filter((one) => one.job === job);
    const count = request.places[job] ?? 0;
    for (let place = 0; place < Math.max(count, holders.length); place += 1) {
      const training = trainingOf(job, place);
      const now = holders[place] ? pick(holders[place], job, training) : null;
      const free = staff.filter(
        (one) =>
          !one.isHuman &&
          !taken.has(one.uid) &&
          !without.has(one.uid) &&
          woman(one.uid) === club.women &&
          (one.clubUid === null || (request.employed && one.clubUid !== club.uid && one.job === job)),
      );
      const candidates = [...(now ? [now] : []), ...free.map((one) => pick(one, job, training))]
        .filter((one) => bill + one.wage <= request.wages)
        .sort((a, b) => b.rating + (b === now ? 2 : 0) - a.rating - (a === now ? 2 : 0));
      const suggested = place < count ? (candidates[0] ?? null) : null;
      if (suggested) {
        taken.add(suggested.uid);
        bill += suggested.wage;
      }
      if (now || suggested) {
        places.push({ job, training, now, suggested });
      }
    }
  }
  return { places, wagesNow: current.reduce((sum, one) => sum + wage(one), 0), wages: bill };
}
