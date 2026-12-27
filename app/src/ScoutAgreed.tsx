// "Future transfers": the transfers and loans agreed for a later day, which the game makes when it reaches the day, its
// own and those arranged with the editor. As a list, the soonest first, or in a calendar of the month: a day picked in
// it lists its moves under it. Each can be changed or called off until its day (see ChangeMoveDialog.tsx).

import { useEffect, useMemo, useState } from "react";
import { ChangeMoveDialog } from "./ChangeMoveDialog";
import { dateFromNumber, numberFromDate, pendingMoves } from "./editing";
import { describeError, formatDate, formatMoney, formatNumber, formatWage, fold } from "./format";
import { intlLocale } from "./i18n";
import { scoutingText, wagePerPeriodShort } from "./labels";
import { ClubLogo, PersonFace, PICTURE_SIZE, WithPicture } from "./Picture";
import { type ColumnOrder, SortHeader } from "./SortHeader";
import { clauseLines } from "./transferClauses";
import type { ClubName, FmDate, PendingRow } from "./types";

const text = scoutingText.agreed;

export const AGREED_VIEWS = ["list", "calendar"] as const;
export type AgreedView = (typeof AGREED_VIEWS)[number];

export const AGREED_FILTERS = ["all", "mine", "editor"] as const;
export type AgreedFilter = (typeof AGREED_FILTERS)[number];

/** What the section shows: a list or a calendar, and of which moves. */
export interface AgreedBrief {
  view: AgreedView;
  filter: AgreedFilter;
}

export const DEFAULT_AGREED_BRIEF: AgreedBrief = { view: "list", filter: "all" };

const fits = (row: PendingRow, filter: AgreedFilter) =>
  filter === "all" || (filter === "mine" ? row.ofHumanClub : row.byEditor);

type AgreedSort = "day" | "name" | "fee" | "wage";
const ASCENDING_FIRST: ReadonlySet<AgreedSort> = new Set(["day", "name"]);
const SOONEST: ColumnOrder<AgreedSort> = { by: "day", ascending: true };

/** How many of a day's moves its box in the calendar names; the rest are counted. */
const NAMED = 3;

interface ScoutAgreedProps {
  version: number;
  hidden: boolean;
  brief: AgreedBrief;
  onBrief: (change: Partial<AgreedBrief>) => void;
  onOpenUid: (uid: number) => void;
}

export function ScoutAgreed({ version, hidden, brief, onBrief, onOpenUid }: ScoutAgreedProps) {
  const [rows, setRows] = useState<PendingRow[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [changing, setChanging] = useState<PendingRow | null>(null);

  useEffect(() => {
    if (hidden) {
      return;
    }
    let cancelled = false;
    pendingMoves().then(
      (read) => {
        if (!cancelled) {
          setRows(read);
          setError(null);
        }
      },
      (e) => !cancelled && setError(describeError(e)),
    );
    return () => {
      cancelled = true;
    };
  }, [version, hidden]);

  const shown = useMemo(() => (rows ?? []).filter((row) => fits(row, brief.filter)), [rows, brief.filter]);
  if (hidden) {
    return null;
  }
  const count = (filter: AgreedFilter) => (rows ?? []).filter((row) => fits(row, filter)).length;

  return (
    <div className="scout-agreed">
      <div className="agreed-head">
        <p className="muted">{text.intro}</p>
        <div className="agreed-tools">
          <div className="scout-segmented" role="group" aria-label={text.filter}>
            {AGREED_FILTERS.map((filter) => (
              <button
                key={filter}
                type="button"
                data-filter={filter}
                aria-pressed={brief.filter === filter}
                onClick={() => onBrief({ filter })}
              >
                {text.filters[filter]} ({formatNumber(count(filter))})
              </button>
            ))}
          </div>
          <div className="scout-segmented" role="group" aria-label={text.view}>
            {AGREED_VIEWS.map((view) => (
              <button
                key={view}
                type="button"
                data-view={view}
                aria-pressed={brief.view === view}
                onClick={() => onBrief({ view })}
              >
                {text.views[view]}
              </button>
            ))}
          </div>
        </div>
      </div>
      {error !== null && <div className="banner scout-banner">{error}</div>}
      {rows === null ? (
        error === null && <p className="empty">{scoutingText.reading}</p>
      ) : shown.length === 0 ? (
        <p className="empty">{rows.length === 0 ? text.empty : text.emptyHere}</p>
      ) : brief.view === "list" ? (
        <AgreedTable rows={shown} onOpen={onOpenUid} onChange={setChanging} />
      ) : (
        <AgreedCalendar rows={shown} onOpen={onOpenUid} onChange={setChanging} />
      )}
      {changing !== null && <ChangeMoveDialog move={changing} onClose={() => setChanging(null)} />}
    </div>
  );
}

/** One of the two clubs of a move, or that there is none. */
function Club({ club }: { club: ClubName | null }) {
  if (club === null) {
    return <span className="muted">{text.dialog.noClub}</span>;
  }
  return (
    <span className="scout-club-line" title={club.name}>
      <ClubLogo uid={club.uid} name={club.name} size={PICTURE_SIZE.textLogo} open />
      <span className="name-text">{club.name}</span>
    </span>
  );
}

/** What is paid on the day, or each month of a loan; under it a loan's future fee, or how many more terms there are. */
function Fee({ row }: { row: PendingRow }) {
  const clauses = clauseLines(row.clauses);
  const option = row.loan?.optionFee ?? null;
  const fee = row.kind === "loan" ? text.monthly(formatMoney(row.fee)) : formatMoney(row.fee);
  return (
    <>
      {row.fee > 0 ? fee : text.free}
      {option !== null && (
        <div className="sub">{(row.loan?.mandatory ? text.mandatory : text.option)(formatMoney(option))}</div>
      )}
      {clauses.length > 0 && (
        <div className="sub" data-tip={clauses.join("\n")}>
          {text.clauses(clauses.length)}
        </div>
      )}
    </>
  );
}

interface TableProps {
  rows: readonly PendingRow[];
  onOpen: (uid: number) => void;
  onChange: (row: PendingRow) => void;
}

function AgreedTable({ rows, onOpen, onChange }: TableProps) {
  const [order, setOrder] = useState<ColumnOrder<AgreedSort>>(SOONEST);
  const value = (row: PendingRow): number | string | null =>
    order.by === "day" ? row.day : order.by === "name" ? fold(row.name) : order.by === "fee" ? row.fee : row.wage;
  // The rows come the soonest first, and stay so where they are alike.
  const sorted = [...rows].sort((a, b) => {
    const [x, y] = [value(a), value(b)];
    if (x === null || y === null) {
      return x === y ? 0 : x === null ? 1 : -1;
    }
    const compared =
      typeof x === "string" && typeof y === "string" ? x.localeCompare(y, intlLocale) : Number(x) - Number(y);
    return order.ascending ? compared : -compared;
  });
  const header = (by: AgreedSort, label: string, className?: string) => (
    <SortHeader
      by={by}
      order={order}
      onSort={() => setOrder({ by, ascending: order.by === by ? !order.ascending : ASCENDING_FIRST.has(by) })}
      label={label}
      title={scoutingText.sortBy(label)}
      className={className}
    />
  );
  return (
    <table className="grid scout-grid agreed-grid">
      <thead>
        <tr>
          {header("day", text.columns.day)}
          {header("name", text.columns.player, "col-name")}
          <th>{text.columns.from}</th>
          <th>{text.columns.to}</th>
          {header("fee", text.columns.fee, "num")}
          {header("wage", text.columns.wage, "num")}
          <th>{text.columns.until}</th>
          <th className="scout-col-actions">
            <span className="sr-only">{scoutingText.actions.column}</span>
          </th>
        </tr>
      </thead>
      <tbody>
        {sorted.map((row) => (
          <tr key={row.number} data-uid={row.uid} data-number={row.number}>
            <td>
              {formatDate(dateFromNumber(row.day))}
              {row.kind !== "transfer" && <div className="sub">{text.kinds[row.kind]}</div>}
            </td>
            <td className="col-name">
              <WithPicture
                picture={
                  <PersonFace
                    uid={row.uid}
                    name={row.name}
                    size={PICTURE_SIZE.rowFace}
                    shirt
                    club={row.from?.uid ?? null}
                  />
                }
              >
                <button
                  type="button"
                  className="name name-link"
                  aria-haspopup="dialog"
                  title={scoutingText.openProfile}
                  data-mini={`player:${row.uid}`}
                  onClick={() => onOpen(row.uid)}
                >
                  {row.name}
                </button>
                {row.byEditor && <div className="sub">{text.byEditor}</div>}
              </WithPicture>
            </td>
            <td className="agreed-club">
              <Club club={row.from} />
            </td>
            <td className="agreed-club">
              <Club club={row.to} />
            </td>
            <td className="num">
              <Fee row={row} />
            </td>
            <td className="num">
              {row.wage === null ? scoutingText.none : `${formatWage(row.wage)}${wagePerPeriodShort}`}
            </td>
            <td>{row.expires === null ? scoutingText.none : formatDate(dateFromNumber(row.expires))}</td>
            <td className="scout-col-actions">
              <button type="button" className="agreed-change" aria-haspopup="dialog" onClick={() => onChange(row)}>
                {text.change}
              </button>
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

const utc = ({ year, month, day }: FmDate) => new Date(Date.UTC(year, month - 1, day));

/** Monday to Sunday, short, in the app's language: 3 January 2000 was a Monday. */
const WEEKDAYS = Array.from({ length: 7 }, (_, at) =>
  new Intl.DateTimeFormat(intlLocale, { weekday: "short", timeZone: "UTC" }).format(
    new Date(Date.UTC(2000, 0, 3 + at)),
  ),
);
const monthName = new Intl.DateTimeFormat(intlLocale, { month: "long", year: "numeric", timeZone: "UTC" });

/** The month of a day like 20270701, as a number like 202707. */
const monthOf = (day: number) => Math.floor(day / 100);

/** The month `step` months after `month`. */
function monthAfter(month: number, step: number): number {
  const months = Math.floor(month / 100) * 12 + (month % 100) - 1 + step;
  return Math.floor(months / 12) * 100 + (months % 12) + 1;
}

/** The moves of a month, each on its day; under it, those of the day picked, or of the whole month. */
function AgreedCalendar({ rows, onOpen, onChange }: TableProps) {
  const first = monthOf(Math.min(...rows.map((row) => row.day)));
  const last = monthOf(Math.max(...rows.map((row) => row.day)));
  const [picked, setPicked] = useState<{ month: number; day: number | null }>({ month: first, day: null });
  // The filter may leave the month without moves on either side: the calendar stays between the first and the last.
  const month = Math.min(Math.max(picked.month, first), last);
  const day = picked.month === month ? picked.day : null;
  const start: FmDate = { year: Math.floor(month / 100), month: month % 100, day: 1 };
  const days = new Date(Date.UTC(start.year, start.month, 0)).getUTCDate();
  const blanks = (utc(start).getUTCDay() + 6) % 7;
  const ofMonth = rows.filter((row) => monthOf(row.day) === month);
  const listed = day === null ? ofMonth : ofMonth.filter((row) => row.day === day);
  const turn = (step: number) => setPicked({ month: monthAfter(month, step), day: null });

  return (
    <>
      <div className="agreed-month">
        <button
          type="button"
          className="agreed-turn"
          aria-label={text.monthBefore}
          title={text.monthBefore}
          disabled={month === first}
          onClick={() => turn(-1)}
        >
          ‹
        </button>
        <h3 aria-live="polite">{monthName.format(utc(start))}</h3>
        <button
          type="button"
          className="agreed-turn"
          aria-label={text.monthAfter}
          title={text.monthAfter}
          disabled={month === last}
          onClick={() => turn(1)}
        >
          ›
        </button>
        <span className="muted">{text.count(ofMonth.length)}</span>
      </div>
      <div className="agreed-calendar" role="group" aria-label={monthName.format(utc(start))}>
        {WEEKDAYS.map((name) => (
          <span key={name} className="agreed-weekday" aria-hidden="true">
            {name}
          </span>
        ))}
        {Array.from({ length: blanks }, (_, at) => (
          <span key={`blank-${at}`} />
        ))}
        {Array.from({ length: days }, (_, at) => {
          const date = numberFromDate({ ...start, day: at + 1 });
          const moves = ofMonth.filter((row) => row.day === date);
          const named = moves.length > NAMED ? moves.slice(0, NAMED - 1) : moves;
          return (
            <button
              key={date}
              type="button"
              className="agreed-day"
              data-day={date}
              aria-pressed={day === date}
              aria-label={`${formatDate(dateFromNumber(date))}: ${text.count(moves.length)}`}
              disabled={moves.length === 0}
              onClick={() => setPicked({ month, day: day === date ? null : date })}
            >
              <span className="agreed-date">{at + 1}</span>
              {named.map((row) => (
                <span
                  key={row.number}
                  className="agreed-name"
                  data-kind={row.kind}
                  data-mine={row.ofHumanClub || undefined}
                >
                  {row.name}
                </span>
              ))}
              {moves.length > named.length && (
                <span className="agreed-more">{text.more(moves.length - named.length)}</span>
              )}
            </button>
          );
        })}
      </div>
      {listed.length > 0 && (
        <>
          <h3 className="agreed-listed">
            {day === null ? monthName.format(utc(start)) : formatDate(dateFromNumber(day))}
          </h3>
          <AgreedTable key={day ?? month} rows={listed} onOpen={onOpen} onChange={onChange} />
        </>
      )}
    </>
  );
}
