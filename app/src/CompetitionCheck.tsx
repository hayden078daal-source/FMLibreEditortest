// The check at the foot of a player's nationality and homegrown status: how he counts in a competition picked from
// those the game is playing, foreign or not, as from the EU or not, and under which of its limits on a squad, a
// match squad and an eleven. It says what the ties above it come to, and is asked again whenever they change.

import { useEffect, useId, useMemo, useState } from "react";
import { competitionRules, playerEligibility } from "./editing";
import { describeError, formatNumber } from "./format";
import { intlLocale } from "./i18n";
import { competitionsText, registrationText as text } from "./labels";
import { agesNote, limitWord, ruleName } from "./squadRules";
import type { CompetitionRules, Eligibility, Tie } from "./types";

/** The competitions by nation, each nation's divisions from the top; those of no nation come last. */
function byNation(competitions: readonly CompetitionRules[]): { nation: string; competitions: CompetitionRules[] }[] {
  const groups = new Map<string, CompetitionRules[]>();
  for (const competition of competitions) {
    if (competition.current.length > 0) {
      const nation = competition.nation ?? "";
      groups.set(nation, [...(groups.get(nation) ?? []), competition]);
    }
  }
  return [...groups]
    .sort(([a], [b]) => Number(a === "") - Number(b === "") || a.localeCompare(b, intlLocale))
    .map(([nation, group]) => ({
      nation: nation === "" ? competitionsText.international : nation,
      competitions: group.sort(
        (a, b) => (a.level ?? Infinity) - (b.level ?? Infinity) || a.name.localeCompare(b.name, intlLocale),
      ),
    }));
}

export function CompetitionCheck({ uid, ties }: { uid: number; ties: readonly Tie[] }) {
  const base = useId();
  const [open, setOpen] = useState(false);
  const [competitions, setCompetitions] = useState<CompetitionRules[] | null>(null);
  const [picked, setPicked] = useState("");
  // The answer, with the competition it is about: one about another than is picked now is not shown.
  const [answer, setAnswer] = useState<{ of: string; found: Eligibility } | null>(null);
  const [failure, setFailure] = useState<string | null>(null);

  useEffect(() => {
    if (!open) {
      return;
    }
    let cancelled = false;
    // Read once: the first time takes the editor a few seconds.
    competitionRules(false).then(
      (read) => !cancelled && setCompetitions(read.competitions),
      (e) => !cancelled && setFailure(describeError(e)),
    );
    return () => {
      cancelled = true;
    };
  }, [open]);

  useEffect(() => {
    if (picked === "") {
      return;
    }
    let cancelled = false;
    playerEligibility(uid, Number(picked)).then(
      (found) => {
        if (!cancelled) {
          setAnswer({ of: picked, found });
          setFailure(null);
        }
      },
      (e) => !cancelled && setFailure(describeError(e)),
    );
    return () => {
      cancelled = true;
    };
  }, [uid, picked, ties]);

  const groups = useMemo(() => byNation(competitions ?? []), [competitions]);
  const found = answer !== null && answer.of === picked ? answer.found : null;
  const nation = found?.competition.nation ?? null;
  const facts =
    found === null
      ? []
      : [
          found.foreign !== null && nation !== null && (found.foreign ? text.foreign(nation) : text.notForeign(nation)),
          // Of the nation's own nobody asks it.
          found.european !== null && found.foreign !== false && (found.european ? text.european : text.notEuropean),
          nation !== null && found.permit === "has" && text.hasPermit(nation),
          nation !== null && found.permit === "lacks" && text.needsPermit(nation),
        ].filter((fact) => fact !== false);

  if (!open) {
    return (
      <div className="competition-check">
        <button type="button" className="heal-toggle" data-tip={text.checkTitle} onClick={() => setOpen(true)}>
          {text.check}
        </button>
      </div>
    );
  }
  return (
    <section className="move-section competition-check" aria-labelledby={`${base}-title`}>
      <h3 id={`${base}-title`}>{text.eligibility}</h3>
      {competitions === null && failure === null && (
        <p className="note" role="status">
          {text.reading}
        </p>
      )}
      {competitions !== null && (
        <select
          // The button that opened the check is gone: focus goes on to the picker.
          autoFocus
          aria-label={text.competition}
          value={picked}
          onChange={(event) => setPicked(event.currentTarget.value)}
        >
          <option value="">{text.pickCompetition}</option>
          {groups.map((group) => (
            <optgroup key={group.nation} label={group.nation}>
              {group.competitions.map((competition) => (
                <option key={competition.uid} value={competition.uid}>
                  {competition.name}
                </option>
              ))}
            </optgroup>
          ))}
        </select>
      )}
      {found !== null && (
        <div className="check-answer" role="status">
          <p data-foreign={found.foreign ?? undefined}>{facts.join(" · ")}</p>
          {found.limits.length === 0 ? (
            <p className="muted">{text.noLimits}</p>
          ) : (
            <ul>
              {found.limits.map((limit) => {
                const { who, scope } = ruleName(limit.name, limit.kind);
                return (
                  <li key={`${limit.kind}:${String(limit.atMost)}`} data-counts={limit.counts}>
                    <span data-tip={agesNote(limit)}>
                      {who}
                      <span className="muted">
                        {` · ${scope === null ? "" : `${competitionsText.scopes[scope]}, `}${limitWord(limit.atMost ? -1 : 1).toLocaleLowerCase(intlLocale)} ${formatNumber(limit.value)}`}
                      </span>
                    </span>
                    <span className={limit.counts ? "tag" : "muted"}>{limit.counts ? text.counts : text.doesNotCount}</span>
                  </li>
                );
              })}
            </ul>
          )}
        </div>
      )}
      {failure !== null && (
        <p className="move-note invalid" role="alert">
          {failure}
        </p>
      )}
    </section>
  );
}
