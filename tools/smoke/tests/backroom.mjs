// The best staff a club can have for its wages (Windows): the plan through the command, within the wage limit, with as
// many of each job as asked for and nobody twice, then the dialog of the club's Staff tab. With --writes: some of its
// changes made from the dialog, each read back by the probe, and undone in one from the line under the buttons.
import { SHOWN, VIS } from "../lib/app.mjs";
import { humanClubs, topClubs } from "../lib/witness.mjs";

export const name = "backroom";
export const writes = false;

const PANEL = `${VIS}(".profile:not(.popup)")`;
const DIALOG = `document.querySelector(".backroom-dialog")`;
const ROWS = `[...${DIALOG}.querySelectorAll(".backroom-grid tbody tr")]`;
/** How many of the plan's changes the test makes. */
const MADE = 4;

/** The line the probe lists the member of staff `uid` on: his name, job and club, by name. */
function probedClub(probe, uid) {
  const line = probe.run(["staff", uid]).split(/\r?\n/).find((l) => l.trimStart().startsWith(String(uid)));
  return line?.replace(/\s+/g, " ").trim() ?? "";
}

const inDialog = (label) => `[...${DIALOG}.querySelectorAll("button")].find((b) => b.textContent === ${JSON.stringify(label)})`;
const planned = `${ROWS}.length > 0 && !${DIALOG}.querySelector("[aria-busy=true]")`;

export async function run({ app, report, probe, writes }) {
  const [club] = await topClubs(app, 1);
  const start = await app.invoke("backroom", { club: club.uid });
  if (!start.ok) {
    report.skip("the best staff of a club", start.error.code);
    return;
  }
  const { jobs, wages, wageRoom } = start.value;
  report.note(`${club.name}: £${wages} a week for its staff, £${wageRoom} left of its wage budget`);
  const places = Object.fromEntries(jobs.map(({ job, count }) => [job, count]));
  const plan = await app.must("plan_backroom", { club: club.uid, request: { places, wages, employed: false, without: [] } });
  const picks = plan.places.map(({ suggested }) => suggested).filter((pick) => pick !== null);
  // A job has as many places as asked for, and one more for each of the club's own who leaves with no one after him.
  const asIs = jobs.every(({ job, count }) => {
    const there = plan.places.filter((place) => place.job === job);
    const leave = there.filter(({ now, suggested }) => now !== null && suggested === null).length;
    return there.length >= count && there.length - count <= leave;
  });
  report.check("the plan has a place for each job asked for, nobody twice, within the wages",
    asIs && new Set(picks.map(({ uid }) => uid)).size === picks.length && plan.wages <= Math.max(wages, plan.wagesNow),
    `${plan.places.length} places, £${plan.wages} a week`);
  report.check("all of them have no club or are its own", picks.every(({ clubUid }) => clubUid === null || clubUid === club.uid));
  const first = picks.find(({ clubUid }) => clubUid === null);
  if (first) {
    const others = await app.must("plan_backroom", { club: club.uid, request: { places, wages, employed: false, without: [first.uid] } });
    report.check("another plan leaves out who is not wanted", others.places.every(({ suggested }) => suggested?.uid !== first.uid), first.name);
  }
  const managed = await humanClubs(app);
  const richer = { places, wages: wages * 2, employed: true, without: [] };
  const all = await app.must("plan_backroom", { club: club.uid, request: richer });
  const hired = all.places.filter(({ suggested }) => suggested?.clubUid != null && suggested.clubUid !== club.uid);
  report.check("with other clubs' staff too, some come from there, none from a club a human manager runs",
    hired.length > 0 && hired.every(({ suggested }) => !managed.includes(suggested.clubUid)), `${hired.length} of other clubs`);
  if (writes && hired.length > 0) await fromElsewhere({ app, report, probe, club, place: hired[0] });
  await dialog({ app, report, probe, writes, club });
}

/** One change of a plan with the staff of another club, through the command: refused for another wage, made for his. */
async function fromElsewhere({ app, report, probe, club, place: { job, now, suggested } }) {
  const change = { job, leaves: now?.uid ?? null, joins: suggested.uid, wage: suggested.wage };
  const people = [now, suggested].filter((one) => one !== null);
  const read = () => JSON.stringify(people.map(({ uid }) => probedClub(probe, uid)));
  const was = read();
  const wrong = await app.must("build_backroom", { club: club.uid, changes: [{ ...change, wage: change.wage + 1 }] });
  report.check("one paid another wage by now than the plan has is refused, and who was to leave for him stays",
    wrong.applied === 0 && wrong.failed[0]?.error.code === "move.moved" && read() === was, JSON.stringify(wrong.failed));
  const made = await app.must("build_backroom", { club: club.uid, changes: [change] });
  const joined = probedClub(probe, suggested.uid);
  await app.must("undo_batch", { batch: made.batch });
  report.check(`${suggested.name} of ${suggested.club} joins for the wage he has, and one undo puts all back`,
    made.applied === people.length && made.failed.length === 0 && joined.includes(club.name.slice(0, 20)) && read() === was, joined);
}

async function dialog({ app, report, probe, writes, club }) {
  await app.openClub(club.name, club.uid);
  await app.profileTab("Staff");
  const open = `[...${PANEL}.querySelectorAll(".squad-buttons button")].find((b) => b.textContent === "Best staff" && ${SHOWN}(b))`;
  await app.waitFor(`${open} && !${open}.disabled`, "the Best staff button", 30000);
  await app.click(open, "Best staff");
  await app.waitFor(planned, "the plan in the dialog", 30000);
  await app.shot("backroom-dialog");
  const read = `${ROWS}.map((row) => ({ on: row.querySelector("input[type=checkbox]").checked, text: row.textContent }))`;
  const rows = await app.js(read);
  report.check("the dialog lists the changes, all of them ticked", rows.length > 0 && rows.every(({ on }) => on), `${rows.length} changes`);
  if (!writes) {
    await app.press("Escape");
    await app.waitFor(`!${DIALOG}`, "the dialog closed");
    return;
  }
  // All but the first few are unticked.
  for (let row = MADE; row < rows.length; row++) {
    await app.js(`${ROWS}[${row}].querySelector("input[type=checkbox]").click()`);
  }
  await app.waitFor(`${read}.filter(({ on }) => on).length === ${Math.min(MADE, rows.length)}`, "the rest unticked");
  const start = await app.must("backroom", { club: club.uid });
  const places = Object.fromEntries(start.jobs.map(({ job, count }) => [job, count]));
  const plan = await app.must("plan_backroom", { club: club.uid, request: { places, wages: start.wages, employed: false, without: [] } });
  const changes = plan.places.filter(({ now, suggested }) => now?.uid !== suggested?.uid).slice(0, MADE);
  const people = changes.flatMap(({ now, suggested }) => [now, suggested]).filter((one) => one !== null);
  const was = people.map(({ uid }) => probedClub(probe, uid));
  await app.click(inDialog("Make the changes"), "Make the changes");
  await app.waitFor(`!${DIALOG}`, "the changes made", 60000);
  const undo = `[...${PANEL}.querySelectorAll(".squad-actions button, .squad-result button")].find((b) => b.textContent === "Undo" && ${SHOWN}(b))`;
  await app.waitFor(undo, "the line that says what was done", 30000);
  await app.shot("backroom-done");
  const there = club.name.slice(0, 20);
  const now = changes.map(({ now: left, suggested }) => [left && probedClub(probe, left.uid), suggested && probedClub(probe, suggested.uid)]);
  report.check("who leaves has left, and who joins is there, as the probe reads them",
    now.every(([left, joined]) => (left === null || !left.includes(there)) && (joined === null || joined.includes(there))), JSON.stringify(now));
  await app.click(undo, "Undo");
  await app.waitFor(`!${undo}`, "the undo done", 60000);
  const back = people.map(({ uid }) => probedClub(probe, uid));
  report.check("one undo puts all of them back", JSON.stringify(back) === JSON.stringify(was), JSON.stringify(back));
}
