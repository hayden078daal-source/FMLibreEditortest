// The dialog that changes a move agreed for a later day, one of the game's own or one the editor arranged, or calls it
// off: the day, the fee, what else the clubs agree, and the contract he is to have. Only what was changed is sent. The
// game makes the move on its day as it is then; until that day one undo takes a change back.

import { useContext, useId, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { MoreTerms, ShareTerms, useTransferCompetitions } from "./ClausesForm";
import { toPounds, toShown } from "./currency";
import { callOffPendingMove, changePendingMove, dateFromNumber, isoFromNumber } from "./editing";
import { currencySymbol, describeError, formatAmount, formatDate, formatMoney, formatWage } from "./format";
import { changesText, fieldLabel, moveText, scoutingText } from "./labels";
import { inputClass, judgeExpires, judgeFee, judgeWage, MAX_FEE_SHOWN, termNote, type Verdict } from "./moveTerms";
import { draftOf, judgeClauses, type ClausesDraft } from "./transferClauses";
import type { PendingChange, PendingRow } from "./types";
import { useModal } from "./useModal";
import { EditorContext } from "./useProfileEditing";
import { wageToPounds, wageToShown } from "./wagePeriod";

const text = scoutingText.agreed.dialog;

/** A term of the dialog: its name, its input, and under it what the value was or why it cannot be sent. */
function Term({
  id,
  label,
  note,
  children,
}: {
  id: string;
  label: string;
  note: { message: string; invalid: boolean } | null;
  children: ReactNode;
}) {
  return (
    <div className="move-term">
      <label htmlFor={id}>{label}</label>
      {children}
      {note && (
        <p id={`${id}-note`} className={note.invalid ? "move-note invalid" : "move-note"}>
          {note.message}
        </p>
      )}
    </div>
  );
}

/** The value of a changed input; undefined for one that is as it was. */
const changed = (verdict: Verdict) => (verdict.status === "changed" ? verdict.value : undefined);

export function ChangeMoveDialog({ move, onClose }: { move: PendingRow; onClose: () => void }) {
  const { arrangesSellOn, arrangesProfitShare, arrangesClauses, onEdited } = useContext(EditorContext);
  const base = useId();
  const id = (part: string) => `${base}-${part}`;
  const dialog = useRef<HTMLDivElement>(null);
  const loan = move.kind === "loan";
  const hasFee = move.kind !== "endOfContract";
  const hasClauses = move.kind === "transfer";
  const wasFee = toShown(move.fee);
  const wasWage = move.wage === null ? null : wageToShown(move.wage);

  const [dayText, setDayText] = useState(isoFromNumber(move.day));
  const [feeText, setFeeText] = useState(String(wasFee));
  const [wageText, setWageText] = useState(wasWage === null ? "" : String(wasWage));
  const [expiresText, setExpiresText] = useState(move.expires === null ? "" : isoFromNumber(move.expires));
  const [agreed] = useState<ClausesDraft>(() => draftOf(move.clauses));
  const [draft, setDraft] = useState<ClausesDraft>(agreed);
  const [busy, setBusy] = useState(false);
  const [asking, setAsking] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  useModal(dialog, !busy, onClose);

  const day = judgeExpires(dayText, move.day);
  const feeJudged = judgeFee(feeText);
  // An emptied fee is none: a change where there was one.
  const fee: Verdict =
    feeJudged.status === "invalid"
      ? feeJudged
      : (changed(feeJudged) ?? 0) === wasFee
        ? { status: "same" }
        : { status: "changed", value: changed(feeJudged) ?? 0 };
  const wage = judgeWage(wageText, wasWage);
  const expires = judgeExpires(expiresText, move.expires);
  const competitions = useTransferCompetitions(hasClauses && arrangesClauses ? (move.to?.uid ?? null) : null);
  const judged = judgeClauses(draft, competitions[0]?.uid ?? null);
  const clausesChanged = JSON.stringify(draft) !== JSON.stringify(agreed);

  const wrong = [day, fee, wage, expires].some(({ status }) => status === "invalid") || judged.clauses === null;
  const change: PendingChange = {
    ...(day.status === "changed" && { day: day.value }),
    ...(fee.status === "changed" && { fee: toPounds(fee.value) }),
    ...(wage.status === "changed" && { wage: wageToPounds(wage.value) }),
    ...(expires.status === "changed" && { expires: expires.value }),
    ...(clausesChanged && judged.clauses !== null && { clauses: judged.clauses }),
  };
  const nothing = Object.keys(change).length === 0;

  const run = async (make: () => Promise<unknown>) => {
    setBusy(true);
    setFailure(null);
    try {
      await make();
      // The lists, the profile and the change log read the game again.
      onEdited();
      onClose();
    } catch (e) {
      setFailure(describeError(e));
      setBusy(false);
      setAsking(false);
    }
  };

  const tooMuch = moveText.feeInvalid(formatAmount(MAX_FEE_SHOWN));
  const dateInput = (
    part: string,
    value: string,
    verdict: Verdict,
    onChange: (value: string) => void,
    fixed = false,
  ) => (
    <input
      id={id(part)}
      className={inputClass(verdict)}
      type="date"
      value={value}
      readOnly={busy}
      disabled={fixed}
      aria-invalid={verdict.status === "invalid" || undefined}
      onChange={(e) => onChange(e.currentTarget.value)}
    />
  );
  const moneyInput = (
    part: string,
    value: string,
    verdict: Verdict,
    onChange: (value: string) => void,
    max?: number,
  ) => (
    <span className="move-money">
      <span className="move-unit" aria-hidden="true">
        {currencySymbol}
      </span>
      <input
        id={id(part)}
        className={inputClass(verdict)}
        type="number"
        min={0}
        max={max}
        step={1}
        value={value}
        readOnly={busy}
        aria-invalid={verdict.status === "invalid" || undefined}
        onChange={(e) => onChange(e.currentTarget.value)}
        // A wheel turned over the focused input would change it: let go of it, so the dialog scrolls.
        onWheel={(e) => e.currentTarget.blur()}
      />
    </span>
  );
  const dated = (value: number | null) => (value === null ? null : formatDate(dateFromNumber(value)));

  return createPortal(
    <div
      className="modal-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) {
          event.preventDefault();
        }
      }}
    >
      <div
        ref={dialog}
        className="modal move-dialog change-move-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={id("title")}
        aria-describedby={id("player")}
        aria-busy={busy || undefined}
        tabIndex={-1}
      >
        <header className="modal-head">
          <h2 id={id("title")}>{text.title}</h2>
          <p id={id("player")} className="move-player">
            {move.name}: {moveText.route(move.from?.name ?? text.noClub, move.to?.name ?? text.noClub)}
          </p>
        </header>

        <div className="modal-body">
          <section className="move-section">
            <h3>{scoutingText.agreed.kinds[move.kind]}</h3>
            <div className="move-terms">
              <Term
                id={id("day")}
                label={loan ? moveText.loanDay : moveText.moveDay}
                note={termNote(day, moveText.expiresInvalid, dated(move.day))}
              >
                {dateInput("day", dayText, day, setDayText)}
              </Term>
              {hasFee && (
                <Term
                  id={id("fee")}
                  label={loan ? moveText.loanMonthly : moveText.fee}
                  note={termNote(fee, tooMuch, formatMoney(move.fee))}
                >
                  {moneyInput("fee", feeText, fee, setFeeText, MAX_FEE_SHOWN)}
                </Term>
              )}
              {hasClauses && (arrangesSellOn || arrangesProfitShare) && (
                <ShareTerms
                  id={id}
                  draft={draft}
                  was={agreed}
                  judged={judged}
                  busy={busy}
                  sellOn={arrangesSellOn}
                  profitShare={arrangesProfitShare}
                  onChange={setDraft}
                />
              )}
              {!loan && wasWage !== null && (
                <Term
                  id={id("wage")}
                  label={fieldLabel("player", "contract.wage")}
                  note={termNote(wage, moveText.wageInvalid, formatWage(move.wage ?? 0))}
                >
                  {moneyInput("wage", wageText, wage, setWageText)}
                </Term>
              )}
              {move.expires !== null && (
                <Term
                  id={id("expires")}
                  label={loan ? moveText.loanLastDay : fieldLabel("player", "contract.expires")}
                  note={
                    move.loan?.mandatory
                      ? { message: moveText.loanLastDayMust, invalid: false }
                      : termNote(expires, moveText.expiresInvalid, dated(move.expires))
                  }
                >
                  {dateInput("expires", expiresText, expires, setExpiresText, move.loan?.mandatory)}
                </Term>
              )}
            </div>
          </section>
          {hasClauses && arrangesClauses && (
            <MoreTerms
              id={id}
              draft={draft}
              was={agreed}
              judged={judged}
              busy={busy}
              competitions={competitions}
              onChange={setDraft}
            />
          )}
        </div>

        {failure !== null && (
          <div className="banner move-error" role="alert">
            {failure}
          </div>
        )}

        <footer className="modal-foot">
          <span className="move-foot-note">{asking ? text.callOffAsk(move.name) : changesText.undoUntilMove}</span>
          {asking ? (
            <>
              <button
                type="button"
                className="danger call-off-yes"
                disabled={busy}
                onClick={() => void run(() => callOffPendingMove(move.uid, move.number))}
              >
                {busy ? text.working : text.callOff}
              </button>
              <button type="button" disabled={busy} onClick={() => setAsking(false)}>
                {text.keep}
              </button>
            </>
          ) : (
            <>
              <button
                type="button"
                className="primary change-move-save"
                disabled={busy || wrong || nothing}
                onClick={() => void run(() => changePendingMove(move.uid, move.number, change))}
              >
                {busy ? text.working : text.save}
              </button>
              <button type="button" className="call-off" disabled={busy} onClick={() => setAsking(true)}>
                {text.callOff}
              </button>
              <button type="button" disabled={busy} onClick={onClose}>
                {moveText.cancel}
              </button>
            </>
          )}
        </footer>
      </div>
    </div>,
    document.body,
  );
}
