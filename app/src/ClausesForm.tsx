// The inputs of what two clubs agree besides a transfer's fee (see transferClauses.ts): the shares of the next sale, which
// stand with the fee, and under More terms, folded, instalments, a buy-back price, a part of his wage and bonuses. The
// transfer dialog and the dialog that changes a move agreed show the same ones.

import { useEffect, useRef, useState, type ReactNode } from "react";
import { transferCompetitions } from "./editing";
import { currencySymbol, formatAmount } from "./format";
import { moveText as text, wagePerPeriod } from "./labels";
import { inputClass, MAX_FEE_SHOWN, type Verdict } from "./moveTerms";
import {
  COMPETITION_BONUSES,
  COUNTED_BONUSES,
  INSTALMENT_MONTHS,
  MAX_BONUS_COUNT,
  MAX_BONUSES,
  MAX_NEXT_SALE,
  type BonusDraft,
  type ClausesDraft,
  type JudgedClauses,
} from "./transferClauses";
import type { BonusKind, ClubName } from "./types";
import { wageToShown } from "./wagePeriod";

/** The competitions of the club he joins, its league first, asked once for each club: what a bonus can be for. */
export function useTransferCompetitions(club: number | null): ClubName[] {
  const [found, setFound] = useState<{ club: number; competitions: ClubName[] } | null>(null);
  useEffect(() => {
    if (club === null) {
      return;
    }
    let cancelled = false;
    transferCompetitions(club).then(
      (competitions) => !cancelled && setFound({ club, competitions }),
      // Without them the dialog offers no bonus for a competition.
      () => !cancelled && setFound({ club, competitions: [] }),
    );
    return () => {
      cancelled = true;
    };
  }, [club]);
  return found !== null && found.club === club ? found.competitions : [];
}

/** How an input stands. */
const standing = (changed: boolean, wrong: boolean): Verdict =>
  wrong ? { status: "invalid" } : changed ? { status: "changed", value: 0 } : { status: "same" };

interface NumberInputProps {
  id: string;
  /** What it takes, for assistive technology, where no label stands with it. */
  label?: string;
  value: string;
  /** What it held when the dialog opened: nothing for a new transfer. */
  was: string;
  wrong: boolean;
  max: number;
  busy: boolean;
  disabled?: boolean;
  /** For a small number: a narrow input. */
  short?: boolean;
  describedBy?: string;
  /** What was typed, and whether it is something that is no number, which the value does not say. */
  onChange: (value: string, bad: boolean) => void;
}

/** A number input of the dialogs, outlined once it holds something new and as an error while that cannot be sent. */
function NumberInput(props: NumberInputProps) {
  const { id, label, value, was, wrong, max, busy, disabled, short, describedBy, onChange } = props;
  return (
    <input
      id={id}
      className={`${inputClass(standing(value !== was, wrong))}${short ? " move-sell-on" : ""}`}
      type="number"
      min={0}
      max={max}
      step={1}
      aria-label={label}
      value={value}
      readOnly={busy}
      disabled={disabled}
      aria-invalid={wrong || undefined}
      aria-describedby={describedBy}
      onChange={(e) => onChange(e.currentTarget.value, e.currentTarget.validity.badInput)}
      // A wheel turned over the focused input would change it: let go of it, so the dialog scrolls.
      onWheel={(e) => e.currentTarget.blur()}
    />
  );
}

/** The currency sign before an amount. */
const Unit = () => (
  <span className="move-unit" aria-hidden="true">
    {currencySymbol}
  </span>
);

interface TermsProps {
  /** Makes an id of the dialog's own. */
  id: (part: string) => string;
  draft: ClausesDraft;
  /** What the clubs had agreed when the dialog opened: `NO_CLAUSES` for a new transfer. */
  was: ClausesDraft;
  judged: JudgedClauses;
  busy: boolean;
  onChange: (change: (draft: ClausesDraft) => ClausesDraft) => void;
}

/** What typing in the input `name` of the draft does to it. */
const typed =
  (name: string, change: Partial<ClausesDraft>, bad: boolean) =>
  (draft: ClausesDraft): ClausesDraft => ({
    ...draft,
    ...change,
    bad: bad ? [...new Set([...draft.bad, name])] : draft.bad.filter((other) => other !== name),
  });

/**
 * The shares of the next sale. The game pays one of the two (where an offer holds both, the share of the profit alone):
 * while one input holds something, the other is off.
 */
export function ShareTerms({
  id,
  draft,
  was,
  judged,
  busy,
  sellOn,
  profitShare,
  onChange,
}: TermsProps & {
  /** Which of the two the game's layout places. */
  sellOn: boolean;
  profitShare: boolean;
}) {
  const given = (name: "sellOn" | "profitShare") => draft[name] !== "" || draft.bad.includes(name);
  const shares = [
    {
      name: "sellOn" as const,
      part: "sell-on",
      show: sellOn,
      label: text.sellOn,
      tip: text.sellOnTip,
      invalid: text.sellOnInvalid,
      off: given("profitShare") && !given("sellOn"),
    },
    {
      name: "profitShare" as const,
      part: "profit-share",
      show: profitShare,
      label: text.profitShare,
      tip: text.profitShareTip,
      invalid: text.profitShareInvalid,
      off: given("sellOn") && !given("profitShare"),
    },
  ];
  return (
    <div className="move-terms move-shares">
      {shares
        .filter((share) => share.show)
        .map(({ name, part, label, tip, invalid, off }) => (
          <div key={part} className="move-term" data-tip={off ? text.oneShare : tip}>
            <label htmlFor={id(part)}>{label}</label>
            <span className="move-money">
              <NumberInput
                id={id(part)}
                value={draft[name]}
                was={was[name]}
                wrong={judged.wrong.has(name)}
                max={MAX_NEXT_SALE}
                busy={busy}
                disabled={off}
                short
                describedBy={judged.wrong.has(name) ? id(`${part}-note`) : undefined}
                onChange={(value, bad) => onChange(typed(name, { [name]: value }, bad))}
              />
              <span className="move-unit" aria-hidden="true">
                %
              </span>
            </span>
            {judged.wrong.has(name) && (
              <p id={id(`${part}-note`)} className="move-note invalid">
                {invalid}
              </p>
            )}
          </div>
        ))}
    </div>
  );
}

/** One term under More terms: its name, its inputs, and what it does or why it cannot be sent. */
function Term({
  id,
  label,
  note,
  wrong,
  children,
}: {
  id: string;
  label: string;
  note: string;
  wrong: string | null;
  children: ReactNode;
}) {
  return (
    <div className="move-term">
      <label htmlFor={id}>{label}</label>
      <span className="move-money">{children}</span>
      <p id={`${id}-note`} className={wrong === null ? "move-note" : "move-note invalid"}>
        {wrong ?? note}
      </p>
    </div>
  );
}

/** The rest of what clubs agree, folded until it is opened; it stays open while one of its terms is given. */
export function MoreTerms({
  id,
  draft,
  was,
  judged,
  busy,
  competitions,
  onChange,
}: TermsProps & {
  /** Those of the club he joins (see `useTransferCompetitions`). */
  competitions: ClubName[];
}) {
  // Open at once where the move changed has some of them already.
  const [open, setOpen] = useState(judged.given > 0);
  // The number of the next bonus added: no two rows share one while the dialog is up.
  const nextBonus = useRef(draft.bonuses.reduce((most, bonus) => Math.max(most, bonus.key), -1) + 1);
  const { wrong } = judged;
  const tooMuch = text.feeInvalid(formatAmount(MAX_FEE_SHOWN));
  const kinds = competitions.length > 0 ? [...COUNTED_BONUSES, ...COMPETITION_BONUSES] : COUNTED_BONUSES;

  const addBonus = () => {
    const key = nextBonus.current;
    nextBonus.current += 1;
    onChange((now) => ({
      ...now,
      bonuses: [...now.bonuses, { key, kind: "leagueAppearances", amount: "", count: "", competition: null }],
    }));
  };
  const changeBonus = (key: number, change: Partial<BonusDraft>, input?: string, bad = false) =>
    onChange((now) => {
      const bonuses = now.bonuses.map((bonus) => (bonus.key === key ? { ...bonus, ...change } : bonus));
      return input === undefined ? { ...now, bonuses } : typed(input, { bonuses }, bad)(now);
    });
  const removeBonus = (key: number) =>
    onChange((now) => ({
      ...now,
      bonuses: now.bonuses.filter((bonus) => bonus.key !== key),
      bad: now.bad.filter((name) => name !== `bonus${key}` && name !== `bonus${key}Count`),
    }));

  return (
    <details className="move-more" open={open} onToggle={(e) => setOpen(e.currentTarget.open)}>
      <summary>
        {text.moreTerms}
        {judged.given > 0 && <span className="move-more-count">{judged.given}</span>}
      </summary>
      <div className="move-terms">
        <Term
          id={id("instalments")}
          label={text.instalments}
          note={text.instalmentsNote}
          wrong={wrong.has("instalments") ? tooMuch : null}
        >
          <Unit />
          <NumberInput
            id={id("instalments")}
            value={draft.instalments}
            was={was.instalments}
            wrong={wrong.has("instalments")}
            max={MAX_FEE_SHOWN}
            busy={busy}
            describedBy={id("instalments-note")}
            onChange={(value, bad) => onChange(typed("instalments", { instalments: value }, bad))}
          />
          <select
            className="move-input"
            aria-label={text.instalmentsOver}
            value={draft.months}
            disabled={busy}
            onChange={(e) => {
              const months = Number(e.currentTarget.value);
              onChange((now) => ({ ...now, months }));
            }}
          >
            {INSTALMENT_MONTHS.map((months) => (
              <option key={months} value={months}>
                {text.months(months)}
              </option>
            ))}
          </select>
        </Term>

        <Term
          id={id("wage-contribution")}
          label={`${text.wageContribution} (${wagePerPeriod})`}
          note={text.wageContributionNote}
          wrong={wrong.has("wageContribution") ? text.wageInvalid : null}
        >
          <Unit />
          <NumberInput
            id={id("wage-contribution")}
            value={draft.wageContribution}
            was={was.wageContribution}
            wrong={wrong.has("wageContribution")}
            max={wageToShown(2_000_000_000)}
            busy={busy}
            describedBy={id("wage-contribution-note")}
            onChange={(value, bad) => onChange(typed("wageContribution", { wageContribution: value }, bad))}
          />
        </Term>

        <Term
          id={id("buy-back")}
          label={text.buyBack}
          note={text.buyBackNote}
          wrong={wrong.has("buyBack") ? tooMuch : wrong.has("buyBackDays") ? text.buyBackDays : null}
        >
          <Unit />
          <NumberInput
            id={id("buy-back")}
            value={draft.buyBack}
            was={was.buyBack}
            wrong={wrong.has("buyBack")}
            max={MAX_FEE_SHOWN}
            busy={busy}
            describedBy={id("buy-back-note")}
            onChange={(value, bad) => onChange(typed("buyBack", { buyBack: value }, bad))}
          />
          {(["buyBackFrom", "buyBackUntil"] as const).map((name) => (
            <input
              key={name}
              className={`${inputClass(standing(draft[name] !== was[name], wrong.has("buyBackDays")))} move-day`}
              type="date"
              aria-label={name === "buyBackFrom" ? text.buyBackFrom : text.buyBackUntil}
              data-tip={name === "buyBackFrom" ? text.buyBackFrom : text.buyBackUntil}
              value={draft[name]}
              readOnly={busy}
              onChange={(e) => {
                const value = e.currentTarget.value;
                onChange((now) => ({ ...now, [name]: value }));
              }}
            />
          ))}
        </Term>
      </div>

      <div className="move-bonuses">
        {draft.bonuses.map((bonus) => {
          const counted = COUNTED_BONUSES.includes(bonus.kind);
          const before = was.bonuses.find(({ key }) => key === bonus.key);
          // The competition of a bonus agreed may not be one of the club's this season: it is offered too.
          const named = bonus.competition !== null && !competitions.some(({ uid }) => uid === bonus.competition);
          const shown = named
            ? [...competitions, { uid: bonus.competition as number, name: bonus.competitionName ?? text.bonusUnknown }]
            : competitions;
          return (
            <div key={bonus.key} className="move-bonus">
              <span className="move-money">
                <Unit />
                <NumberInput
                  id={id(`bonus-${bonus.key}`)}
                  label={text.bonusAmount}
                  value={bonus.amount}
                  was={before?.amount ?? ""}
                  wrong={wrong.has(`bonus${bonus.key}`)}
                  max={MAX_FEE_SHOWN}
                  busy={busy}
                  onChange={(value, bad) => changeBonus(bonus.key, { amount: value }, `bonus${bonus.key}`, bad)}
                />
              </span>
              <select
                className="move-input move-bonus-kind"
                aria-label={text.bonusFor}
                value={bonus.kind}
                disabled={busy}
                onChange={(e) => changeBonus(bonus.key, { kind: e.currentTarget.value as BonusKind })}
              >
                {(kinds.includes(bonus.kind) ? kinds : [...kinds, bonus.kind]).map((kind) => (
                  <option key={kind} value={kind}>
                    {text.bonusKind[kind]}
                  </option>
                ))}
              </select>
              {counted ? (
                <NumberInput
                  id={id(`bonus-${bonus.key}-count`)}
                  label={text.bonusCount}
                  value={bonus.count}
                  was={before?.count ?? ""}
                  wrong={wrong.has(`bonus${bonus.key}Count`)}
                  max={MAX_BONUS_COUNT}
                  busy={busy}
                  short
                  onChange={(value, bad) => changeBonus(bonus.key, { count: value }, `bonus${bonus.key}Count`, bad)}
                />
              ) : (
                <select
                  className="move-input move-bonus-competition"
                  aria-label={text.bonusCompetition}
                  value={bonus.competition ?? shown[0]?.uid ?? ""}
                  disabled={busy}
                  onChange={(e) => changeBonus(bonus.key, { competition: Number(e.currentTarget.value) })}
                >
                  {shown.map(({ uid, name }) => (
                    <option key={uid} value={uid}>
                      {name}
                    </option>
                  ))}
                </select>
              )}
              <button
                type="button"
                className="move-bonus-remove"
                aria-label={text.bonusRemove}
                title={text.bonusRemove}
                disabled={busy}
                onClick={() => removeBonus(bonus.key)}
              >
                ×
              </button>
            </div>
          );
        })}
        <button
          type="button"
          className="move-change move-bonus-add"
          disabled={busy || draft.bonuses.length >= MAX_BONUSES}
          onClick={addBonus}
        >
          {text.bonusAdd}
        </button>
      </div>
    </details>
  );
}
