// Best staff, from a club's Staff tab: the best coaches, physios, scouts and others the club can have for a weekly wage
// bill, place by place beside who has the place now. The app picks them (`backroom.rs` of the core); what is asked here
// is what they may be paid together, whether other clubs' staff are looked at, and how many of each job there are to
// be. Each change can be left out, and someone else asked for in a place. Nothing is written until the button in the
// foot: then those replaced are released, and those suggested signed or moved, which one Undo takes back.

import { useEffect, useId, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { backroom, planBackroom } from "./editing";
import { currencySymbol, describeError, formatWage } from "./format";
import { backroomText as text, jobLabel, moveText, staffStyleText, wagePerPeriodShort, wageWithPeriod } from "./labels";
import { MAX_FEE_SHOWN, PLAN_DELAY } from "./moveTerms";
import { ClubLogo, NationFlag, PICTURE_SIZE, WithPicture } from "./Picture";
import { SkeletonRows } from "./Skeleton";
import { Stars, Suitability } from "./StaffWork";
import type { BackroomChange, BackroomPick, BackroomPlace, BackroomPlan, BackroomRequest, BackroomStart } from "./types";
import { useModal } from "./useModal";
import { wageToPounds, wageToShown } from "./wagePeriod";

interface BackroomDialogProps {
  club: { uid: number; name: string };
  /** Makes the changes; the tab closes the dialog once it is done, and says what came of it. */
  onApply: (changes: BackroomChange[]) => Promise<void>;
  onClose: () => void;
}

/** A weekly wage, with the time it is for: "£5,000/wk". */
const wage = (pounds: number) => `${formatWage(pounds)}${wagePerPeriodShort}`;

/** Which change a place comes to: who leaves it and who takes it. */
const changeKey = ({ now, suggested }: BackroomPlace) => `${now?.uid ?? ""}>${suggested?.uid ?? ""}`;

/** What was typed for the wages in pounds a week; null for what is no whole amount. */
function poundsOf(typed: string): number | null {
  const shown = Number(typed.trim());
  return typed.trim() !== "" && Number.isSafeInteger(shown) && shown >= 0 && shown <= MAX_FEE_SHOWN
    ? wageToPounds(shown)
    : null;
}

export function BackroomDialog({ club, onApply, onClose }: BackroomDialogProps) {
  const base = useId();
  const id = (part: string) => `${base}-${part}`;
  const dialog = useRef<HTMLDivElement>(null);
  const closeButton = useRef<HTMLButtonElement>(null);
  const [start, setStart] = useState<BackroomStart | null>(null);
  const [typed, setTyped] = useState("");
  const [employed, setEmployed] = useState(false);
  const [counts, setCounts] = useState<Record<number, number>>({});
  const [without, setWithout] = useState<number[]>([]);
  // The team for the request it was asked with; while that is another one, a new team is on its way.
  const [found, setFound] = useState<{ request: BackroomRequest; plan: BackroomPlan } | null>(null);
  // The changes left out.
  const [skipped, setSkipped] = useState<ReadonlySet<string>>(new Set());
  const [applying, setApplying] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useModal(dialog, !applying, onClose);

  useEffect(() => {
    let alive = true;
    closeButton.current?.focus();
    backroom(club.uid).then(
      (read) => {
        if (alive) {
          setStart(read);
          setCounts(Object.fromEntries(read.jobs.map(({ job, count }) => [job, count])));
          // What they are paid now is the bill to begin with; a club that pays no one starts from what it has left.
          setTyped(String(wageToShown(read.wages > 0 ? read.wages : Math.max(0, read.wageRoom ?? 0))));
        }
      },
      (e) => alive && setError(describeError(e)),
    );
    return () => {
      alive = false;
    };
  }, [club.uid]);

  const bill = poundsOf(typed);
  const request = useMemo<BackroomRequest | null>(
    () => (start === null || bill === null ? null : { places: counts, wages: bill, employed, without }),
    [start, bill, counts, employed, without],
  );

  // A team is looked for a moment after the last change; an answer to an older request is dropped.
  useEffect(() => {
    if (request === null) {
      return;
    }
    let cancelled = false;
    const timer = setTimeout(() => {
      planBackroom(club.uid, request).then(
        (plan) => {
          if (!cancelled) {
            setFound({ request, plan });
            setError(null);
          }
        },
        (e) => !cancelled && setError(describeError(e)),
      );
    }, PLAN_DELAY);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [club.uid, request]);

  const plan = found?.plan;
  const waiting = found === null || found.request !== request;
  const changes = plan?.places.filter(({ now, suggested }) => now?.uid !== suggested?.uid) ?? [];
  const staying = plan?.places.filter(({ now, suggested }) => now !== null && now.uid === suggested?.uid) ?? [];
  const picked = changes.filter((place) => !skipped.has(changeKey(place)));
  const joining = picked.flatMap(({ suggested }) => suggested ?? []);
  const leaving = picked.flatMap(({ now }) => now ?? []);
  const total = (picks: BackroomPick[]) => picks.reduce((sum, pick) => sum + pick.wage, 0);
  const comesTo = (plan?.wagesNow ?? 0) - total(leaving) + total(joining);

  const toggle = (key: string) =>
    setSkipped((now) => {
      const next = new Set(now);
      if (!next.delete(key)) {
        next.add(key);
      }
      return next;
    });

  const apply = async () => {
    if (applying || waiting || picked.length === 0) {
      return;
    }
    setApplying(true);
    await onApply(
      picked.map(({ job, now, suggested }) => ({
        job,
        leaves: now?.uid ?? null,
        joins: suggested?.uid ?? null,
        wage: suggested?.wage ?? null,
      })),
    );
  };

  return createPortal(
    // A click beside the dialog does nothing, and keeps focus where it is.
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
        className="modal backroom-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby={id("title")}
        aria-describedby={id("club")}
        aria-busy={applying || undefined}
        tabIndex={-1}
      >
        <header className="modal-head">
          <h2 id={id("title")}>{text.title}</h2>
          <p id={id("club")} className="move-player">
            {club.name}
          </p>
        </header>

        <div className="modal-body">
          {start !== null && (
            <div className="backroom-terms">
              <div className="move-term">
                <label htmlFor={id("wages")}>{text.wages}</label>
                <span className="move-money">
                  <span className="move-unit" aria-hidden="true">
                    {currencySymbol}
                  </span>
                  <input
                    id={id("wages")}
                    type="number"
                    className={bill === null ? "move-input invalid" : "move-input"}
                    min={0}
                    value={typed}
                    readOnly={applying}
                    aria-invalid={bill === null || undefined}
                    aria-describedby={id("now")}
                    onChange={(e) => setTyped(e.currentTarget.value)}
                    onWheel={(e) => e.currentTarget.blur()}
                  />
                  <span className="move-unit" aria-hidden="true">
                    {wagePerPeriodShort}
                  </span>
                </span>
                <p id={id("now")} className={bill === null ? "move-note invalid" : "move-note"}>
                  {bill === null
                    ? text.invalid
                    : text.now(formatWage(start.wages), start.wageRoom === null ? null : formatWage(start.wageRoom))}
                </p>
              </div>
              <label className="move-check" data-tip={text.employedTitle}>
                <input
                  type="checkbox"
                  checked={employed}
                  disabled={applying}
                  onChange={(e) => setEmployed(e.currentTarget.checked)}
                />
                {text.employed}
              </label>
              <details className="move-more">
                <summary>{text.places(Object.values(counts).reduce((sum, count) => sum + count, 0))}</summary>
                <div className="backroom-places">
                  {start.jobs.map(({ job, most }) => (
                    <label key={job}>
                      <span>{jobLabel(job)}</span>
                      <input
                        type="number"
                        className="move-input"
                        min={0}
                        max={most}
                        value={counts[job] ?? 0}
                        readOnly={applying}
                        aria-label={text.placesOf(jobLabel(job))}
                        onChange={(e) => {
                          const count = Math.min(most, Math.max(0, Math.trunc(Number(e.currentTarget.value)) || 0));
                          setCounts((now) => ({ ...now, [job]: count }));
                        }}
                        onWheel={(e) => e.currentTarget.blur()}
                      />
                    </label>
                  ))}
                </div>
              </details>
            </div>
          )}

          {plan === undefined ? (
            error === null && (
              <>
                <SkeletonRows rows={8} columns={4} />
                <p className="sr-only" role="status">
                  {text.finding}
                </p>
              </>
            )
          ) : (
            <div className={waiting ? "several-plan waiting" : "several-plan"} aria-busy={waiting || undefined}>
              {changes.length === 0 ? (
                <p className="empty">{text.noChanges}</p>
              ) : (
                <div className="mass-table-wrap" role="region" aria-label={text.title} tabIndex={0}>
                  <table className="grid mass-grid backroom-grid">
                    <thead>
                      <tr>
                        <th />
                        <th>{text.columns.place}</th>
                        <th>{text.columns.now}</th>
                        <th data-tip={text.ratingNote}>{text.columns.suggested}</th>
                        <th />
                      </tr>
                    </thead>
                    <tbody>
                      {changes.map((place, index) => {
                        const key = changeKey(place);
                        const { job, training, now, suggested } = place;
                        const name = suggested?.name ?? now?.name ?? "";
                        return (
                          <tr key={`${key} ${index}`} data-picked={!skipped.has(key)}>
                            <td className="backroom-tick">
                              <input
                                type="checkbox"
                                checked={!skipped.has(key)}
                                disabled={applying}
                                aria-label={suggested ? text.change(name) : text.release(name)}
                                onChange={() => toggle(key)}
                              />
                            </td>
                            <td>
                              {jobLabel(job)}
                              <Kinds training={training} />
                            </td>
                            <td>
                              {now === null ? <span className="muted">{text.nobody}</span> : <Pick pick={now} />}
                            </td>
                            <td>
                              {suggested === null ? (
                                <span className="muted">{text.leaves}</span>
                              ) : (
                                <Pick pick={suggested} club />
                              )}
                            </td>
                            <td className="backroom-another">
                              {suggested !== null && (
                                <button
                                  type="button"
                                  disabled={applying || waiting}
                                  data-tip={text.anotherTitle(suggested.name)}
                                  onClick={() => setWithout((uids) => [...uids, suggested.uid])}
                                >
                                  {text.another}
                                </button>
                              )}
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              )}
              {staying.length > 0 && (
                <details className="mass-skipped">
                  <summary>{text.staying(staying.length)}</summary>
                  <ul className="move-facts">
                    {staying.map(({ job, now }) => now && <li key={now.uid}>{`${now.name} (${jobLabel(job)})`}</li>)}
                  </ul>
                </details>
              )}
            </div>
          )}
          <p className="move-note">{text.hint}</p>
        </div>

        {error !== null && (
          <div className="banner move-error" role="alert">
            {error}
          </div>
        )}

        <footer className="modal-foot">
          <span className="move-foot-note" role="status">
            {plan !== undefined &&
              text.summary(joining.length, leaving.length, wageWithPeriod(formatWage(Math.max(0, comesTo))))}
          </span>
          <button
            type="button"
            className="primary"
            disabled={applying || waiting || picked.length === 0}
            onClick={() => void apply()}
          >
            {applying ? text.applying : text.apply}
          </button>
          <button ref={closeButton} type="button" disabled={applying} onClick={onClose}>
            {moveText.cancel}
          </button>
        </footer>
      </div>
    </div>,
    document.body,
  );
}

/** The kinds of training a coach's place is for, in small print under the job; none for the others. */
function Kinds({ training }: { training: string[] }) {
  const names: Readonly<Record<string, string>> = staffStyleText.training;
  return training.length === 0 ? null : (
    <span className="backroom-kinds">{training.map((kind) => names[kind] ?? kind).join(", ")}</span>
  );
}

/** Someone in a place or for it: his name and age, how good he is there, what he is paid and, with `club`, where he works. */
function Pick({ pick, club }: { pick: BackroomPick; club?: boolean }) {
  return (
    <span className="backroom-pick">
      <span data-mini={`staff:${pick.uid}`}>
        <WithPicture inline picture={<NationFlag uid={pick.nationUid} />}>
          {pick.name}
        </WithPicture>
        {pick.age !== null && <span className="muted">{` ${pick.age}`}</span>}
      </span>
      <span className="backroom-figures">
        {pick.halfStars === null ? <Suitability rating={pick.rating} /> : <Stars half={pick.halfStars} />}
        <span className="muted">{wage(pick.wage)}</span>
        {club && (
          <span className="scout-club-line">
            {pick.clubUid !== null && pick.club !== null && (
              <ClubLogo uid={pick.clubUid} name={pick.club} size={PICTURE_SIZE.textLogo} />
            )}
            <span className="name-text">{pick.club ?? text.noClub}</span>
          </span>
        )}
      </span>
    </span>
  );
}
