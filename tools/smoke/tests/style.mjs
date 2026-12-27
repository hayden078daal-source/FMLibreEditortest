// How a member of staff works (Windows), where the build's layout places it: his stars and best jobs, his style, his
// formations and set pieces, what he tends to do and the nations he knows, read as the probe's `staff-member` reads
// them. Then each kind of change through its command, and a tendency through the dialog of his Tactics tab: the probe
// reads each back, and each is undone. A human manager's seven traits, and a player readied for coaching, the same way.
import { SHOWN, VIS } from "../lib/app.mjs";
import { clubPlayers, topClubs } from "../lib/witness.mjs";

export const name = "style";
export const writes = true;

const PANEL = `${VIS}(".profile:not(.popup)")`;
const DIALOG = `document.querySelector(".ties-dialog")`;
const MANAGER = 16;

const text = (value) => JSON.stringify(value);

/** The lines `fmlibre-probe staff-member` prints of how he works, by their name. */
function probed(probe, uid) {
  const read = {};
  for (const line of probe.run(["staff-member", uid]).split(/\r?\n/)) {
    const part = line.match(/^ {2}(stars|suits|would like|style|formations|as a manager|tendencies|knows) {2,}(.*)$/);
    if (part) read[part[1]] = part[2];
  }
  return read;
}

const hex = (value) => value.toString(16).padStart(2, "0");

/** The same of what the app reads. */
function ofApp({ style, coaching, tendencies, knowledge }) {
  const [withBall, out] = [style.formations.slice(0, 4), style.formations.slice(4)];
  return {
    stars: Object.entries(coaching).map(([kind, half]) => `${kind} ${half / 2}`).join(", "),
    style: Object.entries(style.ratings).map(([key, value]) => `${key} ${value}`).join(", "),
    formations: `[${[...withBall, ...out].map(hex).join(", ")}], set pieces [${style.setPieces.join(", ")}]`,
    tendencies: (tendencies ?? []).map(({ id, value }) => `${hex(id)}: ${value}`).join(", "),
    knows: knowledge.map(({ name: nation, women, level }) => `${nation}${women ? " (women)" : ""} ${level}`).join(", ") || "-",
  };
}

/** The first manager of the best known clubs who has tendencies, a style and a nation he knows. */
async function witness(app) {
  for (const club of await topClubs(app, 30)) {
    const rows = (await app.must("search_staff", { query: "", limit: 10, filter: { clubUid: club.uid, job: MANAGER } })).rows;
    for (const row of rows.filter((member) => member.job === MANAGER && !member.isHuman)) {
      const details = await app.must("staff_details", { uid: row.uid });
      if (!details.style) return { unavailable: true };
      if (details.tendencies?.length > 1 && details.knowledge?.length > 0) return { details, club };
    }
  }
  return null;
}

export async function run({ app, report, probe }) {
  const found = await witness(app);
  if (!found || found.unavailable) {
    report.skip("how a manager works", found ? "this build's layout does not place it" : "no manager with tendencies at the best clubs");
    return;
  }
  const { details, club } = found;
  const was = probed(probe, details.uid);
  report.note(`witness: ${details.name} (${details.uid}), ${club.name}: ${details.tendencies.length} tendencies`);
  const read = ofApp(details);
  for (const part of Object.keys(read)) {
    report.check(`his ${part}, as the probe reads them`, read[part] === was[part], `${read[part]} (probe ${was[part]})`);
  }
  await commands({ app, report, probe, details, was });
  await inProfile({ app, report, probe, details, was });
  await traits({ app, report, probe });
  await readied({ app, report, probe });
}

/** Each kind of change through its command, then undone: the probe must read all of him as before. */
async function commands({ app, report, probe, details, was }) {
  const { uid } = details;
  const [first] = details.tendencies;
  const held = details.tendencies.map(({ id }) => id);
  const missing = [0x3a, 0x4d, 0x50, 0x62, 0x63].find((id) => !held.includes(id));
  const [known] = details.knowledge;
  const nations = await app.must("list_nations");
  const other = nations.find((nation) => !details.knowledge.some((one) => one.uid === nation.uid));
  const raised = first.value === 20 ? 19 : 20;
  const level = known.level === 40 ? 41 : 40;
  const steps = [
    ["a tendency he has", "set_tendency", { uid, tendency: { id: first.id, value: raised } }, (now) => now.tendencies.includes(`${hex(first.id)}: ${raised}`)],
    ["a new tendency", "set_tendency", { uid, tendency: { id: missing, value: 17 } }, (now) => now.tendencies.endsWith(`${hex(missing)}: 17`)],
    ["a tendency taken out", "set_tendency", { uid, tendency: { id: first.id, value: 0 } }, (now) => !now.tendencies.includes(`${hex(first.id)}: `)],
    ["how well he knows a nation", "set_nation_knowledge", { uid, nation: known.uid, women: known.women, level }, (now) => now.knows.includes(`${known.name}${known.women ? " (women)" : ""} ${level}`)],
    ["a new nation he knows", "set_nation_knowledge", { uid, nation: other.uid, women: null, level: 77 }, (now) => now.knows.includes(`${other.name} 77`)],
    ["a nation he no longer knows", "set_nation_knowledge", { uid, nation: known.uid, women: known.women, level: null }, (now) => !now.knows.includes(`${known.name} `)],
  ];
  for (const [what, command, args, holds] of steps) {
    const change = await app.must(command, args);
    const now = probed(probe, uid);
    await app.must("undo_change", { id: change.id });
    report.check(`${what}, as the probe reads it, and undone`, holds(now) && text(probed(probe, uid)) === text(was),
      `${text([change.field, change.old, change.new])}: ${now.tendencies} | ${now.knows}`);
  }
  const { style } = details;
  const tempo = style.ratings.tempo === 18 ? 17 : 18;
  const edits = [
    { field: "style.tempo", value: tempo },
    { field: "formation.first", value: style.formations[1] === style.formations[0] ? style.formations[3] : style.formations[1] },
    { field: "set_piece.delivery", value: style.setPieces[0] === 1 ? 0 : 1 },
    { field: "coaching_focus", value: style.coachingFocus === 4 ? 5 : 4 },
    { field: "preferred_job.second", value: 20 },
  ];
  const { applied, failed } = await app.must("apply_edits", { entity: "staff", uid, edits });
  const now = probed(probe, uid);
  report.check("his style, a formation, a set piece, his focus and a preferred job are edited like his ratings",
    failed.length === 0 && now.style.includes(`tempo ${tempo}`) && now.formations.startsWith(`[${hex(edits[1].value)}, `) &&
      now.formations.includes(`set pieces [${edits[2].value}, `) && now["would like"].endsWith(`Assistant Coach; coaching focus ${edits[3].value}`),
    text([now["would like"], now.formations, failed]));
  for (const change of [...applied].reverse()) await app.must("undo_change", { id: change.id });
  report.check("and undone", text(probed(probe, uid)) === text(was));
  const refused = [
    await app.invoke("set_tendency", { uid, tendency: { id: first.id, value: 21 } }),
    await app.invoke("set_tendency", { uid, tendency: { id: 7, value: 10 } }),
    await app.invoke("set_nation_knowledge", { uid, nation: known.uid, women: known.women, level: 101 }),
    await app.invoke("set_nation_knowledge", { uid, nation: known.uid, women: known.women, level: 0 }),
  ].map((answer) => (answer.ok ? "written" : answer.error.code));
  report.check("a tendency over 20, one the game has no words for and a knowledge of 0 or over 100 are refused",
    text(refused) === text(["tendency.unknown", "tendency.unknown", "knowledge.unknown", "knowledge.unknown"]) &&
      text(probed(probe, uid)) === text(was), refused.join(", "));
}

/** Opens the member of staff `uid` in the Staff tab. */
async function openMember(app, uid, name) {
  await app.openTab("Staff");
  await app.setInput(`${VIS}(".search input")`, "");
  await app.setInput(`${VIS}(".search input")`, String(uid));
  const rows = `[...document.querySelectorAll("table.grid tbody tr")].filter(${SHOWN})`;
  await app.waitFor(`${rows}.length === 1 && ${rows}[0].textContent.includes(${text(name)})`, "his row");
  await app.click(`${rows}[0]`, "his row");
  await app.waitFor(`${PANEL}?.textContent.includes(${text(name)}) && ${PANEL}.getAttribute("aria-busy") === "false"`, "his profile", 30000);
}

/** His Overview and Tactics tabs, and a tendency changed in the dialog. */
async function inProfile({ app, report, probe, details, was }) {
  const { uid } = details;
  const known = (await app.must("change_log")).length;
  await openMember(app, uid, details.name);
  const headings = () => app.js(`[...${PANEL}.querySelectorAll("[role=tabpanel]:not([hidden]) h3")].map((h) => h.firstChild.textContent.trim())`);
  await app.profileTab("Overview");
  const first = await headings();
  report.check("his Overview shows his stars and the jobs that suit him", ["Coaching stars", "Best jobs"].every((one) => first.includes(one)), first.join(", "));
  await app.shot("style-overview");
  await app.profileTab("Tactics");
  const second = await headings();
  report.check("his Tactics tab has his formations, his style, his set pieces and his tendencies",
    ["Out of possession", "Playing style", "Set pieces", "Tends to", "Tends not to"].every((one) => second.includes(one)), second.join(", "));
  await app.shot("style-tactics");
  await app.click(`[...${PANEL}.querySelectorAll(".tendency-rows .ties-foot button")].find(${SHOWN})`, "Change");
  await app.waitFor(DIALOG, "the dialog");
  await app.shot("style-tendencies");
  // The first select of the list: the one above it is for a tendency to add.
  const select = `${DIALOG}.querySelector(".tie-rows select")`;
  const to = (await app.js(`Number(${select}.value)`)) === 20 ? 19 : 20;
  await app.js(`(() => { const s = ${select}; s.value = "${to}"; s.dispatchEvent(new Event("change", { bubbles: true })); })()`);
  await app.waitFor(`!${DIALOG}.getAttribute("aria-busy")`, "the change made", 20000);
  let now = {};
  for (let tries = 0; tries < 20; tries++) {
    now = probed(probe, uid);
    if (now.tendencies !== was.tendencies) break;
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
  const changed = now.tendencies.split(", ").filter((one, index) => one !== was.tendencies.split(", ")[index]);
  report.check("the dialog changes one tendency, as the probe reads it", changed.length === 1 && changed[0].endsWith(`: ${to}`), changed.join(", "));
  await app.press("Escape");
  await app.waitFor(`!${DIALOG}`, "the dialog closed");
  const log = await app.must("change_log");
  for (const change of log.slice(0, log.length - known)) {
    if (change.uid === uid && change.undoneAt == null) await app.must("undo_change", { id: change.id });
  }
  report.check("the undo leaves him as he was", text(probed(probe, uid)) === text(was));
}

/** A human manager's traits, which take the place of a style. */
async function traits({ app, report, probe }) {
  const human = (await app.must("search_staff", { query: "", limit: 20 })).rows.find((member) => member.isHuman);
  if (!human) {
    report.skip("a human manager's traits", "none in the save");
    return;
  }
  const details = await app.must("staff_details", { uid: human.uid });
  const was = probed(probe, human.uid);
  report.check("your own manager has seven traits in place of a style", !details.style && Object.keys(details.managerTraits ?? {}).length === 7 &&
    text(JSON.parse(was["as a manager"])) === text(details.managerTraits), text(details.managerTraits));
  const media = details.managerTraits.media === 64 ? 63 : 64;
  const { applied, failed } = await app.must("apply_edits", { entity: "staff", uid: human.uid, edits: [{ field: "manager.media", value: media }] });
  const now = JSON.parse(probed(probe, human.uid)["as a manager"]);
  for (const change of applied) await app.must("undo_change", { id: change.id });
  report.check("how he handles the media is edited and undone", failed.length === 0 && now.media === media &&
    text(probed(probe, human.uid)) === text(was), text(now));
  await openMember(app, human.uid, human.name);
  await app.profileTab("Tactics");
  const shown = await app.js(`[...${PANEL}.querySelectorAll("[role=tabpanel]:not([hidden]) .ratings > div")].length`);
  report.check("and his Tactics tab shows them", shown === 7, `${shown} rows`);
  await app.shot("style-traits");
}

/** A player with plans for what follows readied for coaching, and undone in one. */
async function readied({ app, report, probe }) {
  for (const club of await topClubs(app, 10)) {
    const older = (await clubPlayers(app, club, 40)).filter((player) => player.age >= 29);
    for (const { uid, name: player } of older) {
      const { person } = await app.must("player_details", { uid });
      if (!person?.jobInterests || person.jobInterests.manager === 20) continue;
      const read = () => probe.run(["person", "player", uid]).match(/^ {2}(?:retired from|jobs: ).*$/gm).join(" ");
      const was = read();
      const made = await app.must("prepare_for_coaching", { uid });
      const now = read();
      await app.must("undo_batch", { batch: made.batch });
      report.check(`${player} is readied for coaching, and undone in one`,
        made.failed.length === 0 && /coaching licence 1\b/.test(now) && /manager 20\b/.test(now) && read() === was, now);
      return;
    }
  }
  report.skip("a player readied for coaching", "nobody of 29 or more with an interest in jobs at the best clubs");
}
