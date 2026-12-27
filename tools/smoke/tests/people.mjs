// Whom a person likes, what he speaks, what he plans and what he was promised (Windows), where the build's layout
// places it: read as the probe's `person` reads it, then changed through the commands and in his profile. The probe
// reads each change back, and each is undone.
import { SHOWN, VIS } from "../lib/app.mjs";
import { clubPlayers, findPlayer, humanClubs, topClubs } from "../lib/witness.mjs";

export const name = "people";
export const writes = true;

const PANEL = `${VIS}(".profile:not(.popup)")`;
const DIALOG = `document.querySelector(".ties-dialog")`;

const numberOf = (day) => (day === null ? null : day.year * 10000 + day.month * 100 + day.day);

/** What `fmlibre-probe person` reads of a player or a member of staff, in the words of `ofApp`. */
function probed(probe, uid, entity = "player") {
  const read = { bonds: [], languages: "", retired: null, licence: null, jobs: null, promises: [] };
  for (const line of probe.run(["person", entity, uid]).split(/\r?\n/)) {
    const bond = line.match(/^ {2}(Club|Person) .*\((\d+)\): (-?\d+), reason (\d+)$/);
    const plans = line.match(/^ {2}retired from internationals: (true|false), coaching licence (-?\d+)$/);
    const promise = line.match(/^ {2}promise \d+: ([a-z_]+).*, (\d{4})-(\d\d)-(\d\d) to (\d{4})-(\d\d)-(\d\d), (Open|Kept|Broken)$/);
    if (bond) read.bonds.push(`${bond[1].toLowerCase()} ${bond[2]} ${bond[3]} ${bond[4]}`);
    if (line.startsWith("  speaks ")) read.languages = line.slice("  speaks ".length);
    if (plans) [read.retired, read.licence] = [plans[1] === "true", Number(plans[2])];
    if (line.startsWith("  jobs: ")) read.jobs = line.slice("  jobs: ".length);
    if (promise) read.promises.push(`${promise[1]} ${promise.slice(5, 8).join("")} ${promise[8].toLowerCase()}`);
  }
  read.bonds.sort();
  read.promises.sort();
  return read;
}

/** The same of a profile's `person`. */
function ofApp(person) {
  return {
    bonds: person.bonds.map((b) => `${b.kind} ${b.uid} ${b.strength} ${b.reason}`).sort(),
    languages: person.languages.map((l) => (l.level === null ? `${l.name} (own)` : `${l.name} ${l.level}`)).join(", "),
    retired: person.internationalRetired,
    licence: person.coachingLicence,
    jobs: person.jobInterests && Object.entries(person.jobInterests).map(([job, value]) => `${job} ${value}`).join(", "),
    promises: person.promises.map((p) => `${p.about} ${numberOf(p.until)} ${p.state}`).sort(),
  };
}

const text = (value) => JSON.stringify(value);

export async function run({ app, report, probe }) {
  const found = await findPlayer(app, ({ person }) => person?.jobInterests && person.languages.length > 1 && person.bonds.length > 2 &&
    !person.internationalRetired);
  if (!found) {
    const [club] = await topClubs(app, 1);
    const [player] = await clubPlayers(app, club, 1);
    const { person } = await app.must("player_details", { uid: player.uid });
    report.skip("whom people like, what they speak and plan", person ? "no player with all of it" : "this build's layout does not place it");
    return;
  }
  const { player } = found;
  const uid = player.uid;
  const was = probed(probe, uid);
  report.note(`witness: ${player.name} (${uid}): ${was.bonds.length} clubs and people, ${was.languages}`);
  report.check("his clubs and people, languages, plans and promises are read as the probe reads them", text(ofApp(player.person)) === text(was), text(was));
  await commands({ app, report, probe, player, was });
  await ofStaff({ app, report, probe });
  await inProfile({ app, report, probe, player, was });
  await promises({ app, report, probe });
}

/** Each kind of change through its command, then undone: the probe must read all of him as before. */
async function commands({ app, report, probe, player, was }) {
  const uid = player.uid;
  const { person } = player;
  const club = (await topClubs(app, 20)).find((c) => !person.bonds.some((b) => b.kind === "club" && b.uid === c.uid));
  const other = (await clubPlayers(app, club, 10)).find((p) => !person.bonds.some((b) => b.kind === "person" && b.uid === p.uid));
  const language = (await app.must("list_languages")).find((l) => !person.languages.some((spoken) => spoken.id === l.id));
  const held = person.bonds.find((b) => b.kind === "person" && b.strength > 0) ?? person.bonds[0];
  const steps = [
    ["a favourite club", "set_bond", { entity: "player", uid, to: { club: club.uid }, strength: 80, reason: 2 }, (now) => now.bonds.includes(`club ${club.uid} 80 2`)],
    ["a person he dislikes", "set_bond", { entity: "player", uid, to: { player: other.uid }, strength: -60, reason: 0 }, (now) => now.bonds.includes(`person ${other.uid} -60 0`)],
    ["a tie he has, taken away", "set_bond", { entity: "player", uid, to: { held: held.id }, strength: 0, reason: 0 }, (now) => now.bonds.length === was.bonds.length - 1],
    ["a language", "set_language", { entity: "player", uid, language: language.id, level: 6 }, (now) => now.languages.endsWith(`${language.name} 6`)],
    ["his retirement from international football", "set_international_retirement", { uid, retired: true }, (now) => now.retired],
  ];
  for (const [what, command, args, holds] of steps) {
    const change = await app.must(command, args);
    const now = probed(probe, uid);
    await app.must("undo_change", { id: change.id });
    const back = probed(probe, uid);
    report.check(`${what}, as the probe reads it, and undone`, holds(now) && text(back) === text(was), `${change.name}: ${text([change.field, change.old, change.new, change.person])}`);
  }
  const edits = [{ field: "coaching_licence", value: was.licence === 3 ? 4 : 3 }, { field: "job_interest.manager", value: was.jobs.includes("manager 20") ? 19 : 20 }];
  const { applied, failed } = await app.must("apply_edits", { entity: "player", uid, edits });
  const now = probed(probe, uid);
  report.check("his coaching licence and his interest in managing are edited like his ratings",
    failed.length === 0 && now.licence === edits[0].value && now.jobs.includes(`manager ${edits[1].value}`), text([now.licence, now.jobs, failed]));
  for (const change of [...applied].reverse()) await app.must("undo_change", { id: change.id });
  report.check("and undone", text(probed(probe, uid)) === text(was));
  const refused = [
    await app.invoke("set_bond", { entity: "player", uid, to: { club: club.uid }, strength: 101, reason: 1 }),
    await app.invoke("set_bond", { entity: "player", uid, to: { club: club.uid }, strength: 50, reason: 0 }),
    await app.invoke("set_language", { entity: "player", uid, language: person.languages[0].id, level: 3 }),
  ].map((answer) => (answer.ok ? "written" : answer.error.code));
  report.check("a strength over 100, a favourite without a reason and another level of his own language are refused",
    text(refused) === text(["relation.bond", "relation.bond", "language.native"]) && text(probed(probe, uid)) === text(was), refused.join(", "));
}

/** The same record of a member of staff: a coach's favourite person. */
async function ofStaff({ app, report, probe }) {
  const [club] = await topClubs(app, 1);
  const coach = (await app.must("search_staff", { query: "", limit: 10, filter: { clubUid: club.uid } })).rows.find((s) => !s.isHuman);
  if (!coach) {
    report.skip("a member of staff's", `no staff at ${club.name}`);
    return;
  }
  const { person } = await app.must("staff_details", { uid: coach.uid });
  const was = probed(probe, coach.uid, "staff");
  report.check("a member of staff's are read as the probe reads them", text(ofApp(person)) === text(was), `${coach.name}: ${text(was)}`);
  const friend = (await clubPlayers(app, club, 30)).find((p) => !person.bonds.some((b) => b.kind === "person" && b.uid === p.uid));
  const change = await app.must("set_bond", { entity: "staff", uid: coach.uid, to: { player: friend.uid }, strength: 70, reason: 7 });
  const now = probed(probe, coach.uid, "staff");
  await app.must("undo_change", { id: change.id });
  report.check(`${coach.name} is given a favourite player, and the undo takes him away`,
    now.bonds.includes(`person ${friend.uid} 70 7`) && text(probed(probe, coach.uid, "staff")) === text(was), friend.name);
}

/** Opens the player `uid` in the Players tab. */
async function openPlayer(app, uid, playerName) {
  await app.openTab("Players");
  await app.setInput(`${VIS}(".search input")`, "");
  await app.setInput(`${VIS}(".search input")`, String(uid));
  const rows = `[...document.querySelectorAll("table.grid tbody tr")].filter(${SHOWN})`;
  await app.waitFor(`${rows}.length === 1 && ${rows}[0].textContent.includes(${JSON.stringify(playerName)})`, "his row");
  await app.click(`${rows}[0]`, "his row");
  await app.waitFor(`${PANEL}?.textContent.includes(${JSON.stringify(playerName)}) && ${PANEL}.getAttribute("aria-busy") === "false"`, "his profile", 30000);
}

/** Undoes what the window wrote to `uid` since the log held `known` entries, the newest first. */
async function undoSince(app, known, uid) {
  const log = await app.must("change_log");
  for (const change of log.slice(0, log.length - known)) {
    if (change.uid === uid && change.undoneAt == null) await app.must("undo_change", { id: change.id });
  }
}

/** His Personal tab: a favourite club added with the search, and how he feels about the user, typed. */
async function inProfile({ app, report, probe, player, was }) {
  const uid = player.uid;
  const known = (await app.must("change_log")).length;
  const club = (await topClubs(app, 20)).find((c) => !player.person.bonds.some((b) => b.kind === "club" && b.uid === c.uid));
  await openPlayer(app, uid, player.name);
  await app.profileTab("Personal");
  const headings = await app.js(`[...${PANEL}.querySelectorAll("[role=tabpanel]:not([hidden]) :is(h3, h4)")].map((h) => h.firstChild.textContent.trim())`);
  report.check("his Personal tab has his relationships and languages, his interest in jobs and his national team",
    ["Relationships and languages", "Interest in jobs", "National team"].every((one) => headings.includes(one)), headings.join(", "));
  await app.shot("people-personal");
  const group = `[...${PANEL}.querySelectorAll(".profile-group")].find((g) => g.querySelector("h3")?.textContent === "Relationships and languages")`;
  await app.click(`${group}.querySelector(".ties-foot button")`, "Change");
  await app.waitFor(DIALOG, "the dialog");
  const inDialog = (label) => `[...${DIALOG}.querySelectorAll("button")].find((b) => b.textContent === ${JSON.stringify(label)})`;
  await app.click(inDialog("Add a club…"), "Add a club");
  const search = `${DIALOG}.querySelector(".club-search input")`;
  await app.waitFor(`${search} && document.activeElement === ${search}`, "the club search, with the focus");
  await app.setInput(search, String(club.uid));
  const option = `${DIALOG}.querySelector(".club-search .move-option")`;
  await app.waitFor(`${option}?.textContent.includes(${JSON.stringify(club.name)})`, "the club found", 20000);
  await app.press("Enter");
  await app.waitFor(`!${search} && !!${inDialog("Add")} && !${inDialog("Add")}.disabled`, "the club picked");
  await app.shot("people-dialog");
  await app.click(inDialog("Add"), "Add");
  const rows = `[...${DIALOG}.querySelectorAll(".bond-row")]`;
  await app.waitFor(`${rows}.some((row) => row.querySelector(".tie-target").textContent.includes(${JSON.stringify(club.name)})) && !${DIALOG}.getAttribute("aria-busy")`, "the club in the dialog", 20000);
  report.check("the dialog adds a favourite club found with the search, as the probe reads it",
    probed(probe, uid).bonds.includes(`club ${club.uid} 80 1`), text(probed(probe, uid).bonds));
  const [manager] = player.person.managers;
  if (manager) {
    // Why he likes the user stays what it was; without a reason it is as his manager.
    const reason = player.person.bonds.find((b) => b.kind === "person" && b.uid === manager.uid)?.reason || 6;
    const strength = manager.strength === 60 ? 61 : 60;
    await app.click(`${DIALOG}.querySelector("input.bond-strength")`, "the strength's box");
    await app.setInput(`${DIALOG}.querySelector("input.bond-strength")`, String(strength));
    await app.waitFor(`${rows}[0].textContent.includes("Close")`, "what the strength comes to");
    await app.press("Enter");
    await app.waitFor(`!${rows}[0].querySelector("button") && !${DIALOG}.getAttribute("aria-busy")`, "the strength saved", 20000);
    report.check("how he feels about the user is typed as a strength, and named", probed(probe, uid).bonds.includes(`person ${manager.uid} ${strength} ${reason}`));
  } else {
    report.skip("how he feels about the user", "no human manager");
  }
  await app.press("Escape");
  await app.waitFor(`!${DIALOG}`, "the dialog closed");
  await undoSince(app, known, uid);
  report.check("the undo leaves him as he was", text(probed(probe, uid)) === text(was));
}

/** A player with a promise that still runs, of the user's clubs first and of the clubs of highest reputation next. */
async function promised(app) {
  const clubs = [...(await humanClubs(app)).map((uid) => ({ uid })), ...(await topClubs(app, 25))];
  for (const club of clubs) {
    for (const player of await clubPlayers(app, club, 60)) {
      const details = await app.must("player_details", { uid: player.uid });
      const promise = details.person?.promises.find((p) => p.state === "open");
      if (promise) return { player: details, promise };
    }
  }
  return null;
}

/** A promise to a player: another year, kept and taken away, in his Contract tab. */
async function promises({ app, report, probe }) {
  const witness = await promised(app);
  if (!witness) {
    report.skip("a promise", "no player of the user's clubs or the best ones has one that still runs");
    return;
  }
  const { player, promise } = witness;
  const uid = player.uid;
  const was = probed(probe, uid);
  const known = (await app.must("change_log")).length;
  await openPlayer(app, uid, player.name);
  await app.profileTab("Contract");
  const row = `${PANEL}.querySelectorAll(".promise-rows li")[${player.person.promises.indexOf(promise)}]`;
  const button = (label) => `[...(${row}?.querySelectorAll("button") ?? [])].find((b) => b.textContent === ${JSON.stringify(label)})`;
  await app.waitFor(button("+1 year"), "his promises");
  await app.js(`${row}.scrollIntoView({ block: "center" })`);
  await app.shot("people-promises");
  const later = { ...promise.until, year: promise.until.year + 1 };
  const settled = `${PANEL}.getAttribute("aria-busy") === "false" && !${PANEL}.querySelector(".promise-rows[aria-busy]")`;
  await app.click(button("+1 year"), "+1 year");
  await app.waitFor(`${row}.textContent.includes(${JSON.stringify(String(later.year))}) && ${settled}`, "the new last day", 20000);
  report.check("a promise runs a year longer, as the probe reads it", probed(probe, uid).promises.includes(`${promise.about} ${numberOf(later)} open`),
    text(probed(probe, uid).promises));
  await app.click(button("Mark kept"), "Mark kept");
  await app.waitFor(`!${button("Mark kept")} && ${settled}`, "the promise kept", 20000);
  const today = numberOf((await app.must("current_connection")).gameDate);
  report.check("it counts as kept, from today", probed(probe, uid).promises.includes(`${promise.about} ${today} kept`), text(probed(probe, uid).promises));
  await app.click(button("Remove"), "Remove");
  await app.waitFor(`${PANEL}.querySelectorAll(".promise-rows li").length === ${was.promises.length - 1} && ${settled}`, "the promise gone", 20000);
  report.check("it is taken away", probed(probe, uid).promises.length === was.promises.length - 1);
  const other = () => probed(probe, promise.otherUid, "staff").promises.length;
  const left = other();
  await undoSince(app, known, uid);
  report.check("three undos put it back as it was, with the other one's too", text(probed(probe, uid)) === text(was) && other() === left + 1,
    text(probed(probe, uid).promises));
}
