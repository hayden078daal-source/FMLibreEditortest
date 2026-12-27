// What a club owes, in its Finances tab, as the game's Debts and Loans page lists it: each debt with what is left of it.
// The dialog changes that, the interest and the day it is paid off, wipes a debt out, or gives the club a new one.

import { useId, useState } from "react";
import { changeClubRecord, endOfSeason, monthlyPayment, MOST_INTEREST, MOST_OWED, NEW_DEBTS } from "./clubRecords";
import { debtName, inLine, interestText } from "./clubRecordText";
import { toShown } from "./currency";
import { isoFromNumber, numberFromDate } from "./editing";
import { formatDate, formatMoney } from "./format";
import { clubRecordText, editText } from "./labels";
import {
  CodeSelect,
  DayInput,
  dayIn,
  MoneyInput,
  NumberInput,
  poundsIn,
  RecordDialog,
  RecordGroup,
  RecordRow,
  standing,
  Term,
  useOpenRecord,
  useToday,
  type ClubRef,
} from "./RecordDialog";
import type { Debt } from "./types";

const text = clubRecordText.debts;

/** How a debt is paid back. */
const detailOf = (debt: Debt) =>
  inLine(
    debt.payment > 0 && text.monthly(formatMoney(debt.payment)),
    debt.interest > 0 && text.interestShare(interestText(debt.interest)),
    debt.end && clubRecordText.until(formatDate(debt.end)),
  );

interface DebtsGroupProps {
  club: ClubRef;
  debts: readonly Debt[];
  /** Whether the game keeps a balance for the club, which the money of a new debt can go into. */
  hasBalance: boolean;
}

export function DebtsGroup({ club, debts, hasBalance }: DebtsGroupProps) {
  const [open, setOpen] = useOpenRecord<Debt>();
  return (
    <>
      <RecordGroup
        className="club-debts"
        title={text.title}
        none={text.none}
        add={text.add}
        onAdd={() => setOpen(null)}
      >
        {debts.map((debt) => (
          <RecordRow
            key={debt.id}
            name={debtName(debt.kind)}
            value={formatMoney(debt.left)}
            detail={detailOf(debt)}
            onOpen={() => setOpen(debt)}
          />
        ))}
      </RecordGroup>
      {open !== undefined && (
        <DebtDialog club={club} debt={open} hasBalance={hasBalance} onClose={() => setOpen(undefined)} />
      )}
    </>
  );
}

/** The hundredths of a percent a typed interest is; null for what is none, or more than the editor takes. */
function interestIn(typed: string): number | null {
  const interest = Math.round(Number(typed) * 100);
  return typed.trim() === "" || !(interest >= 0 && interest <= MOST_INTEREST) ? null : interest;
}

interface DebtDialogProps {
  club: ClubRef;
  /** Null for a new one. */
  debt: Debt | null;
  hasBalance: boolean;
  onClose: () => void;
}

function DebtDialog({ club, debt, hasBalance, onClose }: DebtDialogProps) {
  const base = useId();
  const id = (part: string) => `${base}-${part}`;
  const today = useToday();
  // A debt the club has can begin on a day still to come.
  const begins = Math.max(today, debt?.start ? numberFromDate(debt.start) : 0);
  const ended = debt?.end ? numberFromDate(debt.end) : null;
  const [typed, setTyped] = useState({
    kind: debt?.kind ?? NEW_DEBTS[0],
    left: debt === null ? "" : String(toShown(debt.left)),
    interest: debt === null ? "0" : String(debt.interest / 100),
    end: isoFromNumber(debt === null ? endOfSeason(today, 5) : (ended ?? 0)),
    paid: hasBalance,
  });
  const type = (change: Partial<typeof typed>) => setTyped((before) => ({ ...before, ...change }));

  const left = poundsIn(typed.left, debt?.left ?? null, MOST_OWED);
  const interest = interestIn(typed.interest);
  const end = dayIn(typed.end, begins + 1);
  // What is left goes down with the game's days: it is sent only where it was changed.
  const terms =
    left === null || interest === null || end === null
      ? null
      : { kind: typed.kind, left: left === debt?.left ? null : left, interest, end };
  const ready =
    terms !== null &&
    (debt === null ? left !== 0 : terms.left !== null || terms.interest !== debt.interest || terms.end !== ended);
  // A debt the club has can be one that is repaid at once.
  const monthly = debt?.monthly ?? true;
  const payment =
    terms === null || left === null || !monthly
      ? 0
      : monthlyPayment(left, Math.max(debt?.original ?? 0, left), terms.interest, today, terms.end);
  return (
    <RecordDialog
      title={debt === null ? text.addTitle : text.changeTitle}
      about={inLine(debt !== null && debtName(debt.kind), club.name)}
      ready={ready}
      onSave={() =>
        changeClubRecord(club.uid, { list: "debts", id: debt?.id ?? null, terms, paid: debt === null && typed.paid })
      }
      onRemove={
        debt === null ? undefined : () => changeClubRecord(club.uid, { list: "debts", id: debt.id, terms: null })
      }
      onClose={onClose}
      foot={payment > 0 && text.about(formatMoney(payment, { notation: "compact", maximumFractionDigits: 2 }))}
    >
      {debt === null && (
        <Term id={id("kind")} label={clubRecordText.kind}>
          <CodeSelect
            id={id("kind")}
            value={typed.kind}
            was={null}
            codes={NEW_DEBTS}
            name={debtName}
            onChange={(kind) => type({ kind })}
          />
        </Term>
      )}
      <div className="move-terms">
        <Term id={id("left")} label={text.left}>
          <MoneyInput
            id={id("left")}
            value={typed.left}
            verdict={standing(typed.left, left, debt?.left ?? null)}
            onChange={(left) => type({ left })}
          />
        </Term>
        {monthly && (
          <Term id={id("interest")} label={text.interest}>
            <span className="move-money">
              <NumberInput
                id={id("interest")}
                value={typed.interest}
                step={0.1}
                short
                verdict={standing(typed.interest, interest, debt?.interest ?? null)}
                onChange={(interest) => type({ interest })}
              />
              <span className="move-unit" aria-hidden="true">
                {editText.percent}
              </span>
            </span>
          </Term>
        )}
        <Term id={id("end")} label={text.end}>
          <DayInput
            id={id("end")}
            value={typed.end}
            first={begins}
            verdict={standing(typed.end, end, ended)}
            onChange={(end) => type({ end })}
          />
        </Term>
      </div>
      {debt === null && hasBalance && (
        <label className="move-check">
          <input type="checkbox" checked={typed.paid} onChange={(e) => type({ paid: e.currentTarget.checked })} />
          {text.paid}
        </label>
      )}
    </RecordDialog>
  );
}
