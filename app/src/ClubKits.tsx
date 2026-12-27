// A club's kits, on its Overview: each drawn in the colours the game has for it, and the dialog that gives them others,
// the goalkeepers' among them, and the club its own two. The patterns stay the game's.

import { useState, type CSSProperties } from "react";
import { cssColour } from "./clubColours";
import { changeClubRecord } from "./clubRecords";
import { inLine, SHIRT, SHORTS, SOCKS } from "./clubRecordText";
import { clubRecordText } from "./labels";
import { GroupTitle } from "./ProfileParts";
import { RecordDialog, RecordFoot, type ClubRef } from "./RecordDialog";
import type { ClubKits, KitPart } from "./types";

const text = clubRecordText.kits;

/** The colours of a part that can be picked. */
type Tone = "main" | "second" | "number";

/** The columns of the dialog: a part and one of its colours. */
const COLUMNS: readonly { part: number; tone: Tone; name: string }[] = [
  { part: SHIRT, tone: "main", name: text.parts.shirt },
  { part: SHIRT, tone: "second", name: text.second },
  { part: SHIRT, tone: "number", name: text.number },
  { part: SHORTS, tone: "main", name: text.parts.shorts },
  { part: SOCKS, tone: "main", name: text.parts.socks },
];

/** A kit as it is worn: the parts of one of the three, of the players or of a goalkeeper. */
interface Kit {
  key: string;
  name: string;
  parts: readonly KitPart[];
}

/** The kits `parts` make, home first and the goalkeepers' after the players'; only those with a shirt. */
function kitsOf(parts: readonly KitPart[]): Kit[] {
  return [false, true].flatMap((goalkeeper) =>
    text.names
      .map((name, kit) => ({
        key: `${goalkeeper ? "goalkeeper" : "player"}-${kit}`,
        name: inLine(name, goalkeeper && text.goalkeeper),
        parts: parts.filter((part) => part.kit === kit && part.goalkeeper === goalkeeper),
      }))
      .filter((kit) => kit.parts.some((part) => part.part === SHIRT)),
  );
}

export function KitsGroup({ club, kits }: { club: ClubRef; kits: ClubKits }) {
  const [open, setOpen] = useState(false);
  const worn = kitsOf(kits.parts).filter((kit) => !kit.parts[0].goalkeeper);
  return (
    <section className="profile-group club-kits">
      <GroupTitle note={text.note}>{text.title}</GroupTitle>
      {worn.length > 0 && (
        <div className="kits">
          {worn.map((kit) => (
            <figure key={kit.key}>
              <KitPicture parts={kit.parts} />
              <figcaption>{kit.name}</figcaption>
            </figure>
          ))}
        </div>
      )}
      <RecordFoot label={text.change} onOpen={() => setOpen(true)} />
      {open && <KitsDialog club={club} kits={kits} onClose={() => setOpen(false)} />}
    </section>
  );
}

/** A kit drawn flat: the shirt with its other colour on the collar and the cuffs, the shorts and the socks. */
function KitPicture({ parts }: { parts: readonly KitPart[] }) {
  const of = (code: number) => parts.find((part) => part.part === code);
  const shirt = of(SHIRT);
  const colours = {
    "--kit-shirt": cssColour(shirt?.main ?? 0xffffff),
    "--kit-second": cssColour(shirt?.second ?? 0xffffff),
    "--kit-number": cssColour(shirt?.number ?? 0),
    "--kit-shorts": cssColour(of(SHORTS)?.main ?? shirt?.main ?? 0xffffff),
    "--kit-socks": cssColour(of(SOCKS)?.main ?? shirt?.main ?? 0xffffff),
  } as CSSProperties;
  return (
    <svg className="kit-picture" style={colours} viewBox="0 0 48 92" aria-hidden="true">
      <path
        className="kit-shirt"
        d="M17 6q7 6 14 0l9.5 3.2L46 18.4l-6.6 4.8L36 19.6V43H12V19.6l-3.4 3.6L2 18.4 7.5 9.2z"
      />
      <path className="kit-second" d="M17 6q7 6 14 0M2.9 17.7l6.2 4.6M45.1 17.7l-6.2 4.6" />
      <text className="kit-number" x="24" y="33" textAnchor="middle">
        10
      </text>
      <path className="kit-shorts" d="M12.5 46h23l2 19H26.6L24 54l-2.6 11H10.5z" />
      <path className="kit-socks" d="M13 69h7v17h-7zM28 69h7v17h-7z" />
    </svg>
  );
}

function KitsDialog({ club, kits: read, onClose }: { club: ClubRef; kits: ClubKits; onClose: () => void }) {
  // As the dialog opened: they are read again under it whenever the data is.
  const [kits] = useState(read);
  const [colours, setColours] = useState(kits.colours);
  const [parts, setParts] = useState<readonly KitPart[]>(kits.parts);
  const paint = (id: number, tone: Tone, colour: number) =>
    setParts((before) => before.map((part) => (part.id === id ? { ...part, [tone]: colour } : part)));

  const recoloured = parts.filter((part, at) => {
    const was = kits.parts[at];
    return part.main !== was.main || part.second !== was.second || part.number !== was.number;
  });
  const ownChanged =
    colours !== null &&
    (colours.foreground !== kits.colours?.foreground || colours.background !== kits.colours?.background);
  const save = () =>
    changeClubRecord(club.uid, {
      list: "kits",
      colours: ownChanged ? colours : null,
      parts: recoloured.map(({ id, main, second, number }) => ({ id, main, second, number })),
    });
  return (
    <RecordDialog
      className="kits-dialog"
      title={text.dialogTitle}
      about={club.name}
      ready={ownChanged || recoloured.length > 0}
      onSave={save}
      onClose={onClose}
    >
      {colours !== null && (
        <div className="kit-own">
          <span className="kit-own-name">{text.club}</span>
          <ColourInput
            name={text.main}
            value={colours.background}
            onChange={(background) => setColours({ ...colours, background })}
          />
          <ColourInput
            name={text.second}
            value={colours.foreground}
            onChange={(foreground) => setColours({ ...colours, foreground })}
          />
        </div>
      )}
      {parts.length > 0 && (
        <table className="kit-table">
          <thead>
            <tr>
              <td />
              {COLUMNS.map(({ name }) => (
                <th key={name} scope="col">
                  {name}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {kitsOf(parts).map((kit) => (
              <tr key={kit.key}>
                <th scope="row">
                  <KitPicture parts={kit.parts} />
                  {kit.name}
                </th>
                {COLUMNS.map((column) => {
                  const part = kit.parts.find((one) => one.part === column.part);
                  return (
                    <td key={column.name}>
                      {part && (
                        <ColourInput
                          name={`${kit.name}: ${column.name}`}
                          value={part[column.tone]}
                          onChange={(colour) => paint(part.id, column.tone, colour)}
                        />
                      )}
                    </td>
                  );
                })}
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </RecordDialog>
  );
}

/** A colour, 0xRRGGBB, that the system's own picker changes. */
function ColourInput({ name, value, onChange }: { name: string; value: number; onChange: (colour: number) => void }) {
  return (
    <input
      type="color"
      className="kit-colour"
      aria-label={name}
      data-tip={name}
      value={cssColour(value)}
      onChange={(e) => onChange(parseInt(e.currentTarget.value.slice(1), 16))}
    />
  );
}
