// What a club keeps in lists of its own (see `ClubRecords`): reading them, changing one thing of them, and what the
// dialogs can give it, the same as the editor's core takes (club_records.rs and the modules beside it).

import { useEffect, useState } from "react";
import { call } from "./api";
import { dateFromNumber, plusDays } from "./editing";
import { describeError } from "./format";
import type { ApplyReport, ClubRecordEdit, ClubRecords } from "./types";

/** The kinds of a new deal, in the order of the select. */
export const NEW_DEALS: readonly number[] = [1, 22, 8, 9, 19, 11, 12, 13, 3, 15, 14, 7, 16, 5, 4];
/** Pounds. */
export const MOST_PER_SEASON = 500_000_000;

/** The kinds of a new debt: those that are paid back month by month. */
export const NEW_DEBTS: readonly number[] = [1, 16, 2, 12, 0, 15];
/** Pounds, and hundredths of a percent a year. */
export const MOST_OWED = 2_000_000_000;
export const MOST_INTEREST = 5_000;

/** What two clubs can agree on, 0 for nothing in particular, and what can come with it. */
export const AFFILIATIONS: readonly number[] = [
  0, 0x40, 0x20, 0x400, 0x800, 0x10, 0x4_0000, 0x1000, 0x4000, 0x8000, 0x200, 0x80, 0x1_0000, 0x2_0000,
];
export const BENEFITS: readonly number[] = [2, 17, 3, 19, 20, 4, 5, 16, 14, 13];
/** Pounds a year. */
export const MOST_PAID = 500_000_000;

/** Changes a list of the club `club`; the change is in the log and can be undone. */
export async function changeClubRecord(club: number, edit: ClubRecordEdit): Promise<void> {
  const { failed } = await call<ApplyReport>("change_club_record", { club, edit });
  if (failed.length > 0) {
    throw failed[0].error;
  }
}

export type ReadRecords = { records: ClubRecords } | { error: string };

/** The lists of the club `club`, read again whenever the data is; null until the first answer. */
export function useClubRecords(club: number, version: number): ReadRecords | null {
  const [read, setRead] = useState<ReadRecords | null>(null);
  useEffect(() => {
    let alive = true;
    call<ClubRecords>("club_records", { club }).then(
      (records) => alive && setRead({ records }),
      (e) => alive && setRead({ error: describeError(e) }),
    );
    return () => {
      alive = false;
    };
  }, [club, version]);
  return read;
}

// The days here are numbers like 20290630, as everywhere the editor sends one.

/** The end of June `seasons` seasons after the one of `today`: when a new deal or debt ends unless a day is picked. */
export function endOfSeason(today: number, seasons: number): number {
  const summer = Math.floor(today / 10_000) + (today % 10_000 >= 701 ? 1 : 0);
  return (summer + seasons - 1) * 10_000 + 630;
}

const daysBetween = (from: number, to: number) => {
  const [first, last] = [from, to].map((day) =>
    Date.UTC(Math.floor(day / 10_000), (Math.floor(day / 100) % 100) - 1, day % 100),
  );
  return (last - first) / 86_400_000;
};

/**
 * What is paid of a debt each month from `today` to `end`, in pounds: a part of what is left for each month of 30 days,
 * and the interest, a yearly share of the whole of it in hundredths of a percent (see `debt_bytes` in debts.rs).
 */
export function monthlyPayment(left: number, whole: number, interest: number, today: number, end: number): number {
  const months = Math.max(1, Math.floor(daysBetween(today, end) / 30));
  return Math.ceil(left / months) + Math.round((whole * interest) / 120_000);
}

/** The whole years a deal runs, as the game's screen counts them (see `years_between` in sponsorship.rs). */
export function yearsBetween(start: number, end: number): number {
  const [from, last] = [start, end].map(dateFromNumber);
  if (!from || !last) {
    return 1;
  }
  const after = plusDays(last, 1);
  const months = (after.year - from.year) * 12 + after.month - from.month - (after.day < from.day ? 1 : 0);
  return Math.max(1, Math.floor((months + 6) / 12));
}
