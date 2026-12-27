// The words of what a club keeps in lists of its own (see `ClubRecords`): the name of one thing and what it comes to in a
// line, as its group in the club's profile and the log of changes both say it. No React here.

import { cssColour } from "./clubColours";
import { formatDate, formatMoney, formatPercent } from "./format";
import { clubRecordText as text, profileText, sponsorshipsText } from "./labels";
import type { Affiliation, ClubKits, ClubRecordNote, Debt, KitPart, Objective, Sponsorship } from "./types";

/** `parts` in a line, the ones there are. */
export const inLine = (...parts: readonly (string | false | null | undefined)[]): string =>
  parts.filter((part) => part).join(" · ");

/** The parts of a kit, by the game's code. */
export const SHIRT = 1;
export const SHORTS = 4;
export const SOCKS = 5;

/** What a deal pays each season: many keep only what they are worth in all. */
export const seasonAmount = ({
  perSeason,
  total,
  years,
}: Pick<Sponsorship, "perSeason" | "total" | "years">): number =>
  perSeason > 0 ? perSeason : Math.floor(total / Math.max(1, years ?? 1));

/** What the game calls a kind of deal; `name` is what the editor's own side calls it, for a kind without words here. */
export const dealName = (kind: number, name: string | null = null): string =>
  text.deals.kinds[kind] ?? name ?? sponsorshipsText.unnamed(kind);

export const debtName = (kind: number): string => text.debts.kinds[kind] ?? text.debts.kinds[0];

/** What two clubs agreed on; anything the game has no words for is good for both of them, as it says itself. */
export const agreedOn = (kind: number): string => text.ties.kinds[kind] ?? text.ties.kinds[0];

/** How much an objective matters: the levels the dialog sets, the most first, each the least of what it is called. */
export const IMPORTANCES: readonly { least: number; level: number; word: string }[] = [
  { least: 9, level: 10, word: text.vision.importances.required },
  { least: 7, level: 7, word: text.vision.importances.desired },
  { least: 4, level: 5, word: text.vision.importances.preferred },
  { least: 0, level: 2, word: text.vision.importances.favoured },
];

/** The one of `IMPORTANCES` an objective has. */
export const importanceOf = (importance: number) =>
  IMPORTANCES.find(({ least }) => importance >= least) ?? IMPORTANCES[IMPORTANCES.length - 1];

/** What an objective asks, with its number, which the words have a "#" for; an ellipsis for one still to be typed. */
export const goalText = (kind: number, number: number | null): string =>
  (text.vision.goals[kind] ?? text.vision.unnamed(kind)).replace("#", number === null ? "…" : String(number));

/** The interest of a year: "5.8%". */
export const interestText = (interest: number): string => formatPercent(interest / 100, { maximumFractionDigits: 2 });

function dealLine(deal: Sponsorship): string {
  return inLine(
    dealName(deal.kind, deal.name),
    text.perSeason(formatMoney(seasonAmount(deal))),
    deal.end && text.until(formatDate(deal.end)),
  );
}

function debtLine(debt: Debt): string {
  return inLine(
    debtName(debt.kind),
    formatMoney(debt.left),
    debt.interest > 0 && text.debts.interestShare(interestText(debt.interest)),
    debt.end && text.until(formatDate(debt.end)),
  );
}

const tieLine = (tie: Affiliation): string =>
  inLine(agreedOn(tie.kind), tie.fee > 0 && text.perYear(formatMoney(tie.fee)));

const objectiveLine = (objective: Objective): string =>
  inLine(goalText(objective.kind, objective.number), importanceOf(objective.importance).word);

/** The part of the kit: "Home · Goalkeeper · Shorts". */
function partName({ kit, goalkeeper, part }: KitPart): string {
  const { names, goalkeeper: keeper, parts } = text.kits;
  return inLine(
    names[kit],
    goalkeeper && keeper,
    part === SHORTS ? parts.shorts : part === SOCKS ? parts.socks : parts.shirt,
  );
}

/** The colours of `kits` in a row: the club's own two, then those of each part. */
const coloursOf = (kits: ClubKits | null): string[] =>
  [
    ...(kits?.colours ? [kits.colours.background, kits.colours.foreground] : []),
    ...(kits?.parts ?? []).flatMap(({ part, main, second, number }) =>
      part === SHIRT ? [main, second, number] : [main, second],
    ),
  ].map(cssColour);

/** The colours that changed, as they were and as they are, each side's with a space between (see `ChangesView`). */
function kitSides(before: ClubKits | null, after: ClubKits | null): { from: string; to: string } {
  const [were, are] = [coloursOf(before), coloursOf(after)];
  const changed = (some: string[], others: string[]) => some.filter((one, at) => one !== others[at]).join(" ");
  return { from: changed(were, are), to: changed(are, were) };
}

/** The two sides of a change of one of the lists, "None" for something that was not there or no longer is. */
export function recordSides(note: ClubRecordNote): { from: string; to: string } {
  const say = <T>(line: (one: T) => string, before: T | null, after: T | null) => {
    const side = (one: T | null) => (one === null ? profileText.none : line(one));
    return { from: side(before), to: side(after) };
  };
  switch (note.list) {
    case "deals":
      return say(dealLine, note.before, note.after);
    case "debts":
      return say(debtLine, note.before, note.after);
    case "affiliates":
      return say(tieLine, note.before, note.after);
    case "objectives":
      return say(objectiveLine, note.before, note.after);
    case "kits":
      return kitSides(note.before, note.after);
  }
}

/**
 * What such a change is about, for the notes under it: the other club, an objective's target and who asks for it, the
 * parts of the kits, the money of a new debt.
 */
export function recordNotes(note: ClubRecordNote): string[] {
  switch (note.list) {
    case "debts":
      return note.paid === undefined ? [] : [text.debts.paidIn(formatMoney(note.paid))];
    case "affiliates": {
      const tie = note.after ?? note.before;
      return tie === null ? [] : [inLine(tie.name ?? String(tie.club), tie.main && text.ties.main)];
    }
    case "objectives": {
      const objective = note.after ?? note.before;
      return [inLine(objective?.target?.name, objective?.supporters && text.vision.supporters)].filter(Boolean);
    }
    case "kits":
      return [...(note.after?.colours ? [text.kits.club] : []), ...(note.after?.parts ?? []).map(partName)];
    default:
      return [];
  }
}
