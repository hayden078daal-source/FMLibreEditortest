// What a club's board and its supporters want of it, on its Overview, as the game's Club Vision page has it: this season,
// in the club's culture, and in the seasons after. The dialog sets how much an objective matters, raises or lowers what
// is asked in a competition, drops one or adds one. Only the clubs the game keeps a vision for have the group.

import { useId, useState, type ReactNode } from "react";
import { changeClubRecord } from "./clubRecords";
import { goalText, IMPORTANCES, importanceOf, inLine } from "./clubRecordText";
import { clubRecordText } from "./labels";
import { ClubLink } from "./Picture";
import { GroupTitle } from "./ProfileParts";
import {
  CodeSelect,
  NumberInput,
  RecordDialog,
  RecordFoot,
  RecordRow,
  standing,
  Term,
  useFolded,
  useOpenRecord,
  type ClubRef,
} from "./RecordDialog";
import type { ClubRecords, NewObjective, Objective } from "./types";

const text = clubRecordText.vision;

type Vision = NonNullable<ClubRecords["vision"]>;

/** How many objectives show until all are asked for. */
const ROWS = 8;

/** The parts of the list, in their order. */
const PARTS = [
  { name: text.season, has: (one: Objective) => !one.culture && one.year === null },
  { name: text.culture, has: (one: Objective) => one.culture },
  { name: text.later, has: (one: Objective) => !one.culture && one.year !== null },
];

export function VisionGroup({ club, vision }: { club: ClubRef; vision: Vision }) {
  const [open, setOpen] = useOpenRecord<Objective>();
  const folded = useFolded(ROWS);
  const shown = folded.cut(PARTS.flatMap(({ has }) => vision.objectives.filter(has)));
  return (
    <section className="profile-group club-vision">
      <GroupTitle note={text.note}>{text.title}</GroupTitle>
      {vision.objectives.length === 0 && <p className="note">{text.none}</p>}
      {PARTS.map(({ name, has }) => {
        const rows = shown.filter(has);
        return (
          rows.length > 0 && (
            <div key={name} className="record-part">
              <h4>{name}</h4>
              <ul className="record-rows">
                {rows.map((objective) => (
                  <RecordRow
                    key={objective.id}
                    name={goalText(objective.kind, objective.number)}
                    value={importanceOf(objective.importance).word}
                    detail={aboutObjective(objective)}
                    onOpen={() => setOpen(objective)}
                  />
                ))}
              </ul>
            </div>
          )
        );
      })}
      <RecordFoot more={folded.more(vision.objectives.length)} label={text.add} onOpen={() => setOpen(null)} />
      {open !== undefined && (
        <ObjectiveDialog club={club} vision={vision} objective={open} onClose={() => setOpen(undefined)} />
      )}
    </section>
  );
}

/** What an objective is about: its competition, club or nation, who asks for it if not the board, and for when it is. */
function aboutObjective({ target, supporters, year }: Objective): ReactNode {
  const rest = inLine(supporters && text.supporters, year !== null && String(year));
  if (target?.what !== "club" || target.name === null) {
    return inLine(target?.name, rest);
  }
  return (
    <>
      <ClubLink uid={target.uid} name={target.name} />
      {rest && ` · ${rest}`}
    </>
  );
}

/** The kinds of `offered` the club is not asked for yet by the board, or by its supporters. */
const stillToAsk = ({ objectives, offered }: Vision, supporters: boolean): NewObjective[] =>
  offered.filter(
    ({ kind, culture }) =>
      (culture || !supporters) && !objectives.some((held) => held.kind === kind && held.supporters === supporters),
  );

function ObjectiveDialog({
  club,
  vision,
  objective,
  onClose,
}: {
  club: ClubRef;
  vision: Vision;
  objective: Objective | null;
  onClose: () => void;
}) {
  const base = useId();
  const id = (part: string) => `${base}-${part}`;
  const [typed, setTyped] = useState({
    supporters: objective?.supporters ?? false,
    kind: objective?.kind ?? stillToAsk(vision, false)[0]?.kind ?? null,
    number: objective?.number == null ? "" : String(objective.number),
    importance: objective === null ? 5 : importanceOf(objective.importance).level,
  });
  const type = (change: Partial<typeof typed>) => setTyped((before) => ({ ...before, ...change }));

  const offered = stillToAsk(vision, typed.supporters);
  const range = objective === null ? offered.find((one) => one.kind === typed.kind)?.range : objective.range;
  const number = Number(typed.number);
  const inRange =
    range != null && typed.number.trim() !== "" && Number.isInteger(number) && number >= range[0] && number <= range[1];
  const numbered = range == null ? null : inRange ? number : undefined;
  // The importance the objective has stays the same number while the word for it does.
  const importance =
    objective !== null && importanceOf(objective.importance).level === typed.importance
      ? objective.importance
      : typed.importance;
  const terms =
    typed.kind === null || numbered === undefined
      ? null
      : { kind: typed.kind, number: numbered, importance, supporters: typed.supporters };
  const ready =
    terms !== null &&
    (objective === null ||
      terms.kind !== objective.kind ||
      terms.number !== objective.number ||
      terms.importance !== objective.importance);
  const kinds = objective === null ? offered.map((one) => one.kind) : objective.goals;
  return (
    <RecordDialog
      title={objective === null ? text.addTitle : text.changeTitle}
      about={
        objective === null
          ? club.name
          : inLine(
              goalText(objective.kind, objective.number),
              objective.target?.name,
              objective.supporters && text.supporters,
            )
      }
      ready={ready}
      onSave={() => changeClubRecord(club.uid, { list: "objectives", id: objective?.id ?? null, terms })}
      onRemove={
        objective === null
          ? undefined
          : () => changeClubRecord(club.uid, { list: "objectives", id: objective.id, terms: null })
      }
      onClose={onClose}
    >
      {objective === null && (
        <Term id={id("whose")} label={text.askedBy}>
          <select
            id={id("whose")}
            className="move-input"
            value={typed.supporters ? "supporters" : "board"}
            onChange={(e) => {
              const supporters = e.currentTarget.value === "supporters";
              const next = stillToAsk(vision, supporters);
              const kind = next.some((one) => one.kind === typed.kind) ? typed.kind : (next[0]?.kind ?? null);
              type({ supporters, kind });
            }}
          >
            <option value="board">{text.board}</option>
            <option value="supporters">{text.supporters}</option>
          </select>
        </Term>
      )}
      {kinds.length > 0 && typed.kind !== null && (
        <Term id={id("kind")} label={text.goal}>
          <CodeSelect
            id={id("kind")}
            value={typed.kind}
            was={objective?.kind ?? null}
            codes={kinds}
            name={(code) => goalText(code, null)}
            onChange={(kind) => type({ kind, number: "" })}
          />
        </Term>
      )}
      <div className="move-terms">
        {range != null && (
          <Term
            id={id("number")}
            label={range[1] < 16 ? text.years : text.age}
            note={typed.number !== "" && !inRange ? { message: text.between(...range), invalid: true } : null}
          >
            <NumberInput
              id={id("number")}
              value={typed.number}
              short
              verdict={standing(typed.number, inRange ? number : null, objective?.number ?? null)}
              onChange={(number) => type({ number })}
            />
          </Term>
        )}
        <Term id={id("importance")} label={text.importance}>
          <CodeSelect
            id={id("importance")}
            value={typed.importance}
            was={objective && importanceOf(objective.importance).level}
            codes={IMPORTANCES.map(({ level }) => level)}
            name={(level) => importanceOf(level).word}
            onChange={(importance) => type({ importance })}
          />
        </Term>
      </div>
    </RecordDialog>
  );
}
