// What two clubs agree besides a transfer's fee: shares of the next sale, instalments, a buy-back price, a part of his
// wage and bonuses. As the dialogs take them, typed in; judged before they are sent; and in words, for a plan, the log
// and the list of the moves agreed. Shared by the transfer dialog and the dialog that changes a move agreed.

import { toPounds, toShown } from "./currency";
import { dateFromNumber, isoFromNumber, numberFromIso } from "./editing";
import { formatDate, formatMoney, formatWage } from "./format";
import { moveText as text, wageWithPeriod } from "./labels";
import { judgeFee, judgeWage } from "./moveTerms";
import type { BonusKind, Clauses, TransferBonus } from "./types";
import { wageToPounds, wageToShown } from "./wagePeriod";

/** How many months instalments can run (see `INSTALMENT_MONTHS` in `payment.rs`). */
export const INSTALMENT_MONTHS: readonly number[] = [12, 24, 36];

/** The most a share of the next sale can be, in percent; a bonus's count; and the bonuses of one transfer. */
export const MAX_NEXT_SALE = 50;
export const MAX_BONUS_COUNT = 250;
export const MAX_BONUSES = 20;

/** The bonuses paid after a count of something, and those for what the club does in a competition. */
export const COUNTED_BONUSES: readonly BonusKind[] = ["leagueAppearances", "eachAppearance", "leagueGoals", "caps"];
export const COMPETITION_BONUSES: readonly BonusKind[] = ["winning", "promotion", "survival"];

const isCounted = (kind: BonusKind) => COUNTED_BONUSES.includes(kind);

/** A bonus as it is typed in. */
export interface BonusDraft {
  /** What tells it from the others while they are typed in. */
  key: number;
  kind: BonusKind;
  /** In the chosen currency. */
  amount: string;
  count: string;
  /** The competition's UID; null until one is picked, for the club's first one. */
  competition: number | null;
  /** Its name, for one the club's competitions do not have. */
  competitionName?: string;
}

/** The clauses as they are typed in: amounts in the chosen currency, days as date inputs hold them. */
export interface ClausesDraft {
  sellOn: string;
  profitShare: string;
  instalments: string;
  months: number;
  /** In the chosen currency and wage period. */
  wageContribution: string;
  buyBack: string;
  buyBackFrom: string;
  buyBackUntil: string;
  bonuses: BonusDraft[];
  /** The number inputs that hold something that is no number, which their text does not say. */
  bad: readonly string[];
}

export const NO_CLAUSES: ClausesDraft = {
  sellOn: "",
  profitShare: "",
  instalments: "",
  months: 24,
  wageContribution: "",
  buyBack: "",
  buyBackFrom: "",
  buyBackUntil: "",
  bonuses: [],
  bad: [],
};

/** The clauses of a move agreed, for the dialog that changes it. */
export function draftOf(clauses: Clauses): ClausesDraft {
  const { sellOn, profitShare, instalments, wageContribution, buyBack, bonuses } = clauses;
  const typed = (value: number | undefined) => (value === undefined ? "" : String(value));
  return {
    ...NO_CLAUSES,
    sellOn: typed(sellOn),
    profitShare: typed(profitShare),
    instalments: instalments ? String(toShown(instalments.amount)) : "",
    months: instalments?.months ?? NO_CLAUSES.months,
    wageContribution: wageContribution === undefined ? "" : String(wageToShown(wageContribution)),
    buyBack: buyBack ? String(toShown(buyBack.fee)) : "",
    buyBackFrom: buyBack?.from === undefined ? "" : isoFromNumber(buyBack.from),
    buyBackUntil: buyBack?.until === undefined ? "" : isoFromNumber(buyBack.until),
    bonuses: (bonuses ?? []).map((bonus, key) => ({
      key,
      kind: bonus.for,
      amount: String(toShown(bonus.amount)),
      count: typed(bonus.count),
      competition: bonus.competition ?? null,
      ...(bonus.competitionName !== undefined && { competitionName: bonus.competitionName }),
    })),
  };
}

/** What the drafted clauses come to. */
export interface JudgedClauses {
  /** What to send; null while something cannot be sent. */
  clauses: Clauses | null;
  /** The inputs that hold what cannot be sent, by the draft's name or `bonus` and the bonus's key. */
  wrong: ReadonlySet<string>;
  /** How many of the terms under More terms are given: instalments, a buy-back price, a part of his wage, bonuses. */
  given: number;
}

/** The whole number an input holds from `least` to `most`; null for anything else. */
function countOf(value: string, least: number, most: number): number | null {
  const trimmed = value.trim();
  const count = Number(trimmed);
  return trimmed !== "" && Number.isInteger(count) && count >= least && count <= most ? count : null;
}

/** Judges the drafted clauses; a bonus for a competition is for `firstCompetition` until another is picked. */
export function judgeClauses(draft: ClausesDraft, firstCompetition: number | null): JudgedClauses {
  const wrong = new Set<string>(draft.bad);
  const clauses: Clauses = {};
  let given = 0;
  // An amount of the chosen currency, in pounds; undefined for none.
  const amount = (name: string, value: string): number | undefined => {
    const verdict = judgeFee(value);
    if (verdict.status === "invalid") {
      wrong.add(name);
    }
    return verdict.status === "changed" ? toPounds(verdict.value) : undefined;
  };
  for (const share of ["sellOn", "profitShare"] as const) {
    if (draft[share] !== "") {
      const percent = countOf(draft[share], 1, MAX_NEXT_SALE);
      if (percent === null) {
        wrong.add(share);
      } else {
        clauses[share] = percent;
      }
    }
  }
  const instalments = amount("instalments", draft.instalments);
  if (instalments !== undefined) {
    clauses.instalments = { amount: instalments, months: draft.months };
    given += 1;
  }
  const wage = judgeWage(draft.wageContribution, null);
  if (wage.status === "invalid") {
    wrong.add("wageContribution");
  } else if (wage.status === "changed" && wage.value > 0) {
    clauses.wageContribution = wageToPounds(wage.value);
    given += 1;
  }
  const buyBack = amount("buyBack", draft.buyBack);
  if (buyBack !== undefined) {
    const from = numberFromIso(draft.buyBackFrom);
    const until = numberFromIso(draft.buyBackUntil);
    // Two days, or none: a half given window is not one.
    if (draft.buyBackFrom === "" && draft.buyBackUntil === "") {
      clauses.buyBack = { fee: buyBack };
    } else if (from !== null && until !== null && from <= until) {
      clauses.buyBack = { fee: buyBack, from, until };
    } else {
      wrong.add("buyBackDays");
    }
    given += 1;
  }
  const bonuses: TransferBonus[] = [];
  let unfinished = false;
  for (const bonus of draft.bonuses) {
    const name = `bonus${bonus.key}`;
    const pounds = amount(name, bonus.amount);
    const competition = bonus.competition ?? firstCompetition;
    const count = isCounted(bonus.kind) ? countOf(bonus.count, 1, MAX_BONUS_COUNT) : undefined;
    if (count === null && bonus.count !== "") {
      wrong.add(`${name}Count`);
    }
    if (pounds === undefined || count === null || (count === undefined && competition === null)) {
      unfinished = true;
    } else if (count !== undefined) {
      bonuses.push({ amount: pounds, for: bonus.kind, count });
    } else if (competition !== null) {
      bonuses.push({ amount: pounds, for: bonus.kind, competition });
    }
    given += 1;
  }
  if (bonuses.length > 0) {
    clauses.bonuses = bonuses;
  }
  return { clauses: wrong.size > 0 || unfinished ? null : clauses, wrong, given };
}

/** A bonus in words: "£2M after 20 league goals". */
function bonusLine(bonus: TransferBonus): string {
  const amount = formatMoney(bonus.amount);
  const say = text.bonusLine[bonus.for];
  return isCounted(bonus.for)
    ? (say as (amount: string, count: number) => string)(amount, bonus.count ?? 0)
    : (say as (amount: string, competition: string) => string)(amount, bonus.competitionName ?? text.bonusUnknown);
}

/** What the clubs agree besides the fee, a line each. */
export function clauseLines(clauses: Clauses): string[] {
  const { sellOn, profitShare, instalments, wageContribution, buyBack, bonuses } = clauses;
  const lines: string[] = [];
  if (instalments) {
    lines.push(text.instalmentsLine(formatMoney(instalments.amount), instalments.months));
  }
  if (sellOn !== undefined) {
    lines.push(text.sellOnSummary(sellOn));
  }
  if (profitShare !== undefined) {
    lines.push(text.profitShareSummary(profitShare));
  }
  if (buyBack) {
    const day = (value: number | undefined) => (value === undefined ? null : formatDate(dateFromNumber(value)));
    lines.push(text.buyBackLine(formatMoney(buyBack.fee), day(buyBack.from), day(buyBack.until)));
  }
  if (wageContribution !== undefined) {
    lines.push(text.wageContributionLine(wageWithPeriod(formatWage(wageContribution))));
  }
  return [...lines, ...(bonuses ?? []).map(bonusLine)];
}
