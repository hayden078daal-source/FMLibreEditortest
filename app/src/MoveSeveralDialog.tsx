// Several players to one club at once, from the menu of the rows picked in the Players list. The club is picked, then
// when they go (made by the game, on its next day or a later one, or by the editor at once) and what the club pays for
// each; the table says what each costs, or why he cannot go. Those who can are moved as one change, which one undo takes
// back; each keeps the wage and the end of his contract. Terms of their own are for the transfer dialog, one at a time.

import { useContext, useEffect, useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { ClubSearch } from "./ClubSearch";
import { toPounds } from "./currency";
import { dateFromNumber, makeMoves, numberFromIso, planMoves, undoBatch } from "./editing";
import { currencySymbol, describeError, formatAmount, formatDate, formatMoney } from "./format";
import { changesText, massEditText, moveText, scoutingText } from "./labels";
import { Problems } from "./MassEditDialog";
import { ClubLine } from "./MoveDialog";
import { inputClass, judgeFee, MAX_FEE_SHOWN } from "./moveTerms";
import { ClubLogo, PICTURE_SIZE } from "./Picture";
import type { ClubSummary, MassReport, MovesPreview, SeveralMoves } from "./types";
import { useModal } from "./useModal";
import { EditorContext } from "./useProfileEditing";

const text = moveText.several;

/** The most players moved at once (see `several` in `transfers.rs`). */
export const MOST_MOVED = 50;

/** How long the plan waits after the last key, so that typing an amount asks the game once. */
const PLAN_DELAY = 250;

const WHEN = ["next", "day", "now"] as const;
type When = (typeof WHEN)[number];

const FEES = ["none", "same", "value"] as const;
type FeeKind = (typeof FEES)[number];

/** The most a share of his value can be, in percent. */
const MOST_PERCENT = 1000;

interface MoveSeveralDialogProps {
  players: readonly { uid: number; name: string }[];
  onClose: () => void;
}

export function MoveSeveralDialog({ players, onClose }: MoveSeveralDialogProps) {
  const { arrangesTransfers, onEdited } = useContext(EditorContext);
  const base = useId();
  const id = (part: string) => `${base}-${part}`;
  const dialog = useRef<HTMLDivElement>(null);
  const [club, setClub] = useState<ClubSummary | null>(null);
  // Where the game's layout does not place its transfers, the editor alone can move them.
  const [when, setWhen] = useState<When>(arrangesTransfers ? "next" : "now");
  const [dayText, setDayText] = useState("");
  const [feeKind, setFeeKind] = useState<FeeKind>("none");
  const [amountText, setAmountText] = useState("");
  const [percentText, setPercentText] = useState("100");
  // The plan, with what it was asked for: one that answers something else than what the dialog says now is not shown.
  const [plan, setPlan] = useState<{ of: string; preview: MovesPreview } | null>(null);
  const [failure, setFailure] = useState<{ of: string; message: string } | null>(null);
  const [busy, setBusy] = useState<"move" | "undo" | null>(null);
  const [report, setReport] = useState<MassReport | null>(null);
  const [undone, setUndone] = useState<{ count: number; problems: string[] } | null>(null);
  useModal(dialog, busy === null, onClose);

  const day = numberFromIso(dayText);
  const amount = judgeFee(amountText);
  const percent = Number(percentText);
  const percentGood = percentText.trim() !== "" && Number.isInteger(percent) && percent >= 1 && percent <= MOST_PERCENT;
  const fee: SeveralMoves["fee"] | null =
    feeKind === "none"
      ? { kind: "none" }
      : feeKind === "same"
        ? amount.status === "changed"
          ? { kind: "same", amount: toPounds(amount.value) }
          : null
        : percentGood
          ? { kind: "value", percent }
          : null;
  const how: SeveralMoves | null =
    fee === null || (when === "day" && day === null)
      ? null
      : { arranged: when !== "now", ...(when === "day" && day !== null && { day }), fee };
  const asked = club === null || how === null ? null : JSON.stringify({ club: club.uid, how });
  const uids = players.map((player) => player.uid);
  const uidsKey = uids.join();

  // Planned again a moment after something changed; nothing is written.
  useEffect(() => {
    if (asked === null || report !== null) {
      return;
    }
    let cancelled = false;
    const timer = setTimeout(() => {
      const { club: to, how: terms } = JSON.parse(asked) as { club: number; how: SeveralMoves };
      planMoves(uidsKey.split(",").map(Number), to, terms).then(
        (preview) => !cancelled && setPlan({ of: asked, preview }),
        (e) => !cancelled && setFailure({ of: asked, message: describeError(e) }),
      );
    }, PLAN_DELAY);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [asked, uidsKey, report]);

  const current = plan !== null && plan.of === asked ? plan.preview : null;
  // While the next plan is on its way the table keeps the last one, dimmed, so that it does not jump.
  const shown = current ?? (asked === null ? null : (plan?.preview ?? null));
  const able = current?.rows.filter((row) => row.error === undefined).length ?? 0;
  const wrong = failure !== null && (failure.of === asked || failure.of === "run") ? failure.message : null;
  const done = report !== null;

  const move = async () => {
    if (club === null || how === null) {
      return;
    }
    setBusy("move");
    setFailure(null);
    try {
      setReport(await makeMoves(uids, club.uid, how));
      onEdited();
    } catch (e) {
      setFailure({ of: "run", message: describeError(e) });
    }
    setBusy(null);
  };
  const undo = async () => {
    if (report === null) {
      return;
    }
    setBusy("undo");
    try {
      const taken = await undoBatch(report.batch);
      setUndone({ count: taken.undone, problems: taken.failed.map((one) => describeError(one.error)) });
      onEdited();
    } catch (e) {
      setFailure({ of: "run", message: describeError(e) });
    }
    setBusy(null);
  };

  const input = (part: "amount" | "percent", value: string, invalid: boolean, set: (value: string) => void) => (
    <input
      id={id(part)}
      className={`${inputClass(invalid ? { status: "invalid" } : { status: "same" })}${part === "percent" ? " move-sell-on" : ""}`}
      type="number"
      min={part === "percent" ? 1 : 0}
      max={part === "percent" ? MOST_PERCENT : MAX_FEE_SHOWN}
      step={1}
      aria-label={text.fees[feeKind]}
      value={value}
      readOnly={busy !== null}
      aria-invalid={invalid || undefined}
      onChange={(e) => set(e.currentTarget.value)}
      // A wheel turned over the focused input would change it: let go of it, so the dialog scrolls.
      onWheel={(e) => e.currentTarget.blur()}
    />
  );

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
        className="modal move-dialog several-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={id("title")}
        aria-busy={busy !== null || undefined}
        tabIndex={-1}
      >
        <header className="modal-head">
          <h2 id={id("title")}>{text.title(players.length)}</h2>
          <p className="move-player">{text.note}</p>
        </header>

        <div className="modal-body">
          <section className="move-section" aria-labelledby={id("club")}>
            <h3 id={id("club")}>{moveText.to}</h3>
            {club === null ? (
              <ClubSearch label={moveText.to} onPick={setClub} onCancel={onClose} />
            ) : (
              <div className="move-club">
                <ClubLine uid={club.uid} name={club.name} women={club.women} />
                {!done && (
                  <button type="button" className="move-change" disabled={busy !== null} onClick={() => setClub(null)}>
                    {scoutingText.agreed.change}
                  </button>
                )}
              </div>
            )}
          </section>

          {club !== null && !done && (
            <section className="move-section several-terms">
              <div className="move-term">
                <span id={id("when")}>{text.when}</span>
                <span className="move-money">
                  <span className="scout-segmented" role="group" aria-labelledby={id("when")}>
                    {WHEN.filter((one) => arrangesTransfers || one === "now").map((one) => (
                      <button
                        key={one}
                        type="button"
                        data-when={one}
                        aria-pressed={when === one}
                        disabled={busy !== null}
                        onClick={() => setWhen(one)}
                      >
                        {text.whens[one]}
                      </button>
                    ))}
                  </span>
                  {when === "day" && (
                    <input
                      className="move-input move-day"
                      type="date"
                      aria-label={moveText.moveDay}
                      value={dayText}
                      readOnly={busy !== null}
                      onChange={(e) => setDayText(e.currentTarget.value)}
                    />
                  )}
                </span>
              </div>
              <div className="move-term">
                <span id={id("fee")}>{text.fee}</span>
                <span className="move-money">
                  <span className="scout-segmented" role="group" aria-labelledby={id("fee")}>
                    {FEES.map((one) => (
                      <button
                        key={one}
                        type="button"
                        data-fee={one}
                        aria-pressed={feeKind === one}
                        disabled={busy !== null}
                        onClick={() => setFeeKind(one)}
                      >
                        {text.fees[one]}
                      </button>
                    ))}
                  </span>
                  {feeKind === "same" && (
                    <>
                      <span className="move-unit" aria-hidden="true">
                        {currencySymbol}
                      </span>
                      {input("amount", amountText, amount.status === "invalid", setAmountText)}
                    </>
                  )}
                  {feeKind === "value" && (
                    <>
                      {input("percent", percentText, !percentGood, setPercentText)}
                      <span className="move-unit" aria-hidden="true">
                        %
                      </span>
                    </>
                  )}
                </span>
                {feeKind === "same" && amount.status === "invalid" && (
                  <p className="move-note invalid">{moveText.feeInvalid(formatAmount(MAX_FEE_SHOWN))}</p>
                )}
              </div>
            </section>
          )}

          {shown !== null && !done && (
            <div className={current === null ? "several-plan waiting" : "several-plan"}>
              <p className="several-summary" role="status">
                {text.summary(
                  shown.rows.filter((row) => row.error === undefined).length,
                  shown.rows.length,
                  shown.total > 0 ? formatMoney(shown.total) : null,
                  shown.moveDay === null ? null : formatDate(dateFromNumber(shown.moveDay)),
                )}
              </p>
              <div className="mass-table-wrap" role="region" aria-label={text.table} tabIndex={0}>
                <table className="grid">
                  <thead>
                    <tr>
                      <th>{scoutingText.agreed.columns.player}</th>
                      <th>{scoutingText.agreed.columns.from}</th>
                      <th className="num">{scoutingText.agreed.columns.fee}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {shown.rows.map((row) => (
                      <tr key={row.uid} data-uid={row.uid} data-able={row.error === undefined}>
                        <td>{row.name}</td>
                        <td>
                          <span className="scout-club-line">
                            {row.from !== null && (
                              <ClubLogo uid={row.from.uid} name={row.from.name} size={PICTURE_SIZE.textLogo} />
                            )}
                            <span className="name-text">{row.from?.name ?? scoutingText.agreed.dialog.noClub}</span>
                          </span>
                        </td>
                        {row.error === undefined ? (
                          <td className="num">{row.fee > 0 ? formatMoney(row.fee) : scoutingText.agreed.free}</td>
                        ) : (
                          <td className="several-reason">{describeError(row.error)}</td>
                        )}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </div>

        <div className="mass-result" role="status" aria-live="polite" tabIndex={done ? 0 : -1}>
          {report !== null && undone === null && (
            <>
              <p>{when === "now" ? text.moved(report.applied) : text.arranged(report.applied)}</p>
              <Problems lines={report.failed.map((one) => `${one.name}: ${describeError(one.error)}`)} />
            </>
          )}
          {undone !== null && (
            <>
              <p>{massEditText.undone(undone.count)}</p>
              <Problems lines={undone.problems} />
            </>
          )}
        </div>
        {wrong !== null && (
          <div className="banner move-error" role="alert">
            {wrong}
          </div>
        )}

        <footer className="modal-foot">
          <span className="move-foot-note">{done || when === "now" ? "" : text.undoNote}</span>
          {report !== null && report.applied > 0 && undone === null && (
            <button type="button" className="several-undo" disabled={busy !== null} onClick={() => void undo()}>
              {busy === "undo" ? massEditText.undoing : changesText.undo}
            </button>
          )}
          {!done && (
            <button
              type="button"
              className="primary several-move"
              disabled={busy !== null || able === 0}
              onClick={() => void move()}
            >
              {busy === "move" ? text.working : able > 0 ? text.move(able) : text.moveNone}
            </button>
          )}
          <button type="button" className="several-close" disabled={busy !== null} onClick={onClose}>
            {done ? massEditText.close : moveText.cancel}
          </button>
        </footer>
      </div>
    </div>,
    document.body,
  );
}
