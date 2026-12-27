// The clubs a club is affiliated with, on its Overview, as the game's Affiliates page lists them: those it is the main
// club of and those it is an affiliate of, without its own B, youth and women's teams. The dialog changes what the two
// agreed on, ends it, or makes another club an affiliate.

import { useId, useState } from "react";
import { AFFILIATIONS, BENEFITS, changeClubRecord, MOST_PAID } from "./clubRecords";
import { agreedOn, inLine } from "./clubRecordText";
import { ClubSearch } from "./ClubSearch";
import { toShown } from "./currency";
import { formatDate, formatMoney } from "./format";
import { clubRecordText } from "./labels";
import { ClubLine } from "./MoveDialog";
import { ClubLink } from "./Picture";
import {
  CodeSelect,
  MoneyInput,
  poundsIn,
  RecordDialog,
  RecordGroup,
  RecordRow,
  standing,
  Term,
  useOpenRecord,
  type ClubRef,
} from "./RecordDialog";
import type { Affiliation } from "./types";

const text = clubRecordText.ties;

export function AffiliatesGroup({ club, affiliations }: { club: ClubRef; affiliations: readonly Affiliation[] }) {
  const [open, setOpen] = useOpenRecord<Affiliation>();
  return (
    <>
      <RecordGroup
        className="club-affiliates"
        title={text.title}
        none={text.none}
        add={text.add}
        onAdd={() => setOpen(null)}
      >
        {affiliations.map((tie) => (
          <RecordRow
            key={tie.id}
            name={<ClubLink uid={tie.club} name={nameOf(tie)} />}
            value={tie.main ? text.main : text.affiliate}
            detail={inLine(
              agreedOn(tie.kind),
              tie.fee > 0 && clubRecordText.perYear(formatMoney(tie.fee)),
              tie.end && clubRecordText.until(formatDate(tie.end)),
            )}
            onOpen={() => setOpen(tie)}
          />
        ))}
      </RecordGroup>
      {open !== undefined && <AffiliateDialog club={club} tie={open} onClose={() => setOpen(undefined)} />}
    </>
  );
}

const nameOf = (tie: Affiliation) => tie.name ?? String(tie.club);

const sameBenefits = (some: readonly number[], others: readonly number[]) =>
  some.length === others.length && some.every((one) => others.includes(one));

function AffiliateDialog({ club, tie, onClose }: { club: ClubRef; tie: Affiliation | null; onClose: () => void }) {
  const base = useId();
  const id = (part: string) => `${base}-${part}`;
  // The other club: of a new affiliation, once it is picked.
  const [other, setOther] = useState<ClubRef | null>(tie && { uid: tie.club, name: nameOf(tie), women: club.women });
  const [typed, setTyped] = useState({
    main: tie?.main ?? false,
    kind: tie?.kind ?? AFFILIATIONS[0],
    fee: String(toShown(tie?.fee ?? 0)),
    benefits: tie?.benefits ?? [],
  });
  const type = (change: Partial<typeof typed>) => setTyped((before) => ({ ...before, ...change }));

  const fee = poundsIn(typed.fee, tie?.fee ?? null, MOST_PAID);
  const terms = fee === null ? null : { kind: typed.kind, fee, benefits: typed.benefits };
  const ready =
    terms !== null &&
    other !== null &&
    (tie === null || terms.kind !== tie.kind || terms.fee !== tie.fee || !sameBenefits(terms.benefits, tie.benefits));
  const save = () =>
    changeClubRecord(
      club.uid,
      tie === null
        ? { list: "affiliates", id: null, other: other?.uid, main: typed.main, terms }
        : { list: "affiliates", id: tie.id, terms },
    );
  return (
    <RecordDialog
      title={tie === null ? text.addTitle : text.changeTitle}
      about={tie === null ? club.name : inLine(nameOf(tie), tie.main ? text.main : text.affiliate)}
      ready={ready}
      onSave={save}
      onRemove={
        tie === null ? undefined : () => changeClubRecord(club.uid, { list: "affiliates", id: tie.id, terms: null })
      }
      onClose={onClose}
    >
      {other === null ? (
        <ClubSearch label={text.pick} women={club.women} except={club.uid} onPick={setOther} onCancel={onClose} />
      ) : (
        <>
          {tie === null && (
            <>
              <div className="tie-row record-picked">
                <ClubLine {...other} />
                <button type="button" onClick={() => setOther(null)}>
                  {text.pickAnother}
                </button>
              </div>
              <Term id={id("main")} label={text.main}>
                <select
                  id={id("main")}
                  className="move-input"
                  value={typed.main ? "other" : "club"}
                  onChange={(e) => type({ main: e.currentTarget.value === "other" })}
                >
                  <option value="club">{club.name}</option>
                  <option value="other">{other.name}</option>
                </select>
              </Term>
            </>
          )}
          <Term id={id("kind")} label={text.purpose}>
            <CodeSelect
              id={id("kind")}
              value={typed.kind}
              was={tie?.kind ?? null}
              codes={AFFILIATIONS}
              name={agreedOn}
              onChange={(kind) => type({ kind })}
            />
          </Term>
          <Term id={id("fee")} label={text.fee}>
            <MoneyInput
              id={id("fee")}
              value={typed.fee}
              verdict={standing(typed.fee, fee, tie?.fee ?? null)}
              onChange={(fee) => type({ fee })}
            />
          </Term>
          <Benefits held={typed.benefits} onChange={(benefits) => type({ benefits })} />
        </>
      )}
    </RecordDialog>
  );
}

/** What comes with an affiliation, a checkbox each. */
function Benefits({ held, onChange }: { held: readonly number[]; onChange: (held: number[]) => void }) {
  const name = useId();
  return (
    <div className="record-checks" role="group" aria-labelledby={name}>
      <p id={name} className="record-checks-name">
        {text.comesWith}
      </p>
      {BENEFITS.map((benefit) => (
        <label key={benefit} className="move-check">
          <input
            type="checkbox"
            checked={held.includes(benefit)}
            onChange={(e) =>
              onChange(e.currentTarget.checked ? [...held, benefit] : held.filter((other) => other !== benefit))
            }
          />
          {text.benefits[benefit]}
        </label>
      ))}
    </div>
  );
}
