// Squad registration, work permits and transfer windows, where the build's layout places them. Reading: the lists a
// club registers its squad on, and the windows of its league, against the probe's `registrations` and `windows`; how a
// player counts in the league, against the list's own limits. With --writes: two players' places on the list changed as
// one batch, a player of another club refused, the same in the dialog of the club's Squad tab, a window given another
// last day (and the days refused), then in the panel of the league, and the work permit a move to a British club brings.
// The probe reads each back, and each is undone.
import { SHOWN, VIS, sleep } from "../lib/app.mjs";
import { clubPlayers, topClubs } from "../lib/witness.mjs";

export const name = "registration";
export const writes = false;

const DIALOG = `document.querySelector(".registration-dialog")`;
const PANEL = `${VIS}(".profile:not(.popup)")`;
const BRITISH = ["England", "Scotland", "Wales", "Northern Ireland"];
const NEED_NONE_THERE = [...BRITISH, "Republic of Ireland", "Gibraltar"];

const same = (a, b) => JSON.stringify([...a].sort((x, y) => x - y)) === JSON.stringify([...b].sort((x, y) => x - y));
const numberOf = (day) => (day === null ? null : day.year * 10000 + day.month * 100 + day.day);
const isoOf = (number) => String(number).replace(/^(\d{4})(\d{2})(\d{2})$/, "$1-$2-$3");
const numberFrom = (iso) => (iso === undefined ? null : Number(iso.replaceAll("-", "")));

/** The day after (or `days` after) a number such as 20270901. */
function later(number, days = 1) {
  const [year, month, day] = isoOf(number).split("-").map(Number);
  const date = new Date(Date.UTC(year, month - 1, day + days));
  return date.getUTCFullYear() * 10000 + (date.getUTCMonth() + 1) * 100 + date.getUTCDate();
}

/** The lists `fmlibre-probe registrations` reads for the club `uid`: team, kind, the most, and who is on it. */
function probeLists(probe, uid) {
  const lists = [];
  for (const line of probe.run(["registrations", uid]).split(/\r?\n/)) {
    const head = line.match(/^List \d+, of team (\d+): kind (\d+)(?:, at most (\d+))?/);
    if (head) lists.push({ team: Number(head[1]), kind: Number(head[2]), most: head[3] ? Number(head[3]) : null, on: [] });
    const on = line.match(/^\s+on it: (.*)$/);
    if (on && lists.length > 0) lists.at(-1).on = [...on[1].matchAll(/\((\d+)\)/g)].map((m) => Number(m[1]));
  }
  return lists;
}

/** The most players a squad may have in the competition `uid` by its rule for every club, as `fmlibre-probe rules` reads
 * it for this season: null for any number, undefined where it has no such rule. */
function probeMost(probe, uid) {
  const [season] = probe.run(["rules", uid]).split(/^\s+Next season/m);
  const sizes = [...season.matchAll(/at most\s+(\d+)\s+max_squad_size(?!\s+\[)/g)].map((m) => Number(m[1]));
  const most = Math.min(...sizes);
  return sizes.length === 0 ? undefined : most < 99 ? most : null;
}

/** The windows `fmlibre-probe windows` reads for the competition `uid`: the days this season and next. */
function probeWindows(probe, uid) {
  const day = `(\\d{4}-\\d{2}-\\d{2})`;
  const line = new RegExp(`^\\s+(\\d+): ([^,]+), ${day} to ${day}.*?next season ${day} to ${day}`);
  return probe
    .run(["windows", uid])
    .split(/\r?\n/)
    .map((text) => text.match(line))
    .filter((m) => m !== null)
    .map((m) => ({ index: Number(m[1]), days: m.slice(3, 7).map(numberFrom) }));
}

/** The first of the best known clubs whose first list has players on it and off it, with its lists. */
async function witness(app) {
  for (const club of await topClubs(app, 20)) {
    const read = await app.must("squad_lists", { club: club.uid });
    if (read.unavailable) return { unavailable: read.unavailable };
    const [list] = read.lists;
    const off = read.players.find((p) => p.team === 0 && !list?.registered.includes(p.uid));
    if (list && list.registered.length > 0 && off && club.leagueUid != null) return { club, read, list, off };
  }
  return null;
}

export async function run({ app, report, probe, connection, writes: mayWrite }) {
  if (!connection.registersSquads) {
    report.skip("squad registration", "this build's layout does not place it");
    return;
  }
  const found = await witness(app);
  if (found === null || found.unavailable) {
    report.skip("squad registration", found?.unavailable ? `no squad rules (${found.unavailable})` : "no club registers a squad yet");
    return;
  }
  const { club, read, list, off } = found;
  report.note(`witness: ${club.name} (${club.uid}): ${read.lists.length} lists, ${read.players.length} players; the first ` +
    `${list.competitions.map((c) => c.name).join(", ")}, ${list.registered.length} registered of ${list.most ?? "any number"}`);
  const seen = probeLists(probe, club.uid);
  report.check("the app reads the club's lists as the probe does: their teams, their most and who is on them",
    seen.length === read.lists.length &&
      read.lists.every((one, at) => one.team === seen[at].team && one.kind === seen[at].kind && one.most === seen[at].most &&
        same(one.registered, seen[at].on)),
    JSON.stringify(seen.map((one) => [one.team, one.kind, one.most, one.on.length])));
  const sizes = read.lists.map((one) => one.competitions.map((c) => probeMost(probe, c.uid)).find((most) => most !== undefined));
  report.check("a list takes as many as its competition's rule on a squad's size says",
    read.lists.every((one, at) => sizes[at] === undefined || one.most === sizes[at]),
    JSON.stringify(read.lists.map((one, at) => [one.most, sizes[at] ?? "no such rule"])));
  const own = new Set(read.players.map((p) => p.uid));
  report.check("everyone on a list plays for the club", read.lists.every((one) => one.registered.every((uid) => own.has(uid))));
  report.check("the limits count players of the club alone",
    read.lists.every((one) => one.limits.every((limit) => limit.members.every((uid) => own.has(uid)))),
    list.limits.map((limit) => `${limit.name}: ${limit.members.length}`).join(", "));

  await eligibility({ app, report, club, read, list });
  const windows = await readWindows({ app, report, probe, club });
  if (!mayWrite) {
    report.skip("changing registrations, windows and permits", "writes to the game: run with --writes, on a save you can lose");
    return;
  }
  await register({ app, report, probe, club, list, off });
  await inDialog({ app, report, probe, club, list, off });
  if (windows) await changeWindow({ app, report, probe, club, windows });
  await permits({ app, report, probe });
}

/** How the club's players count in its league (`player_eligibility`) is how the list's limits count them. */
async function eligibility({ app, report, club, read, list }) {
  const limits = list.limits.filter((limit) => limit.scope === "squad");
  const competition = list.competitions.find((c) => c.uid === club.leagueUid) ?? list.competitions[0];
  const sample = read.players.filter((p) => p.team === 0).slice(0, 25);
  let differ = 0;
  let foreign = 0;
  for (const player of sample) {
    const found = await app.must("player_eligibility", { uid: player.uid, competition: competition.uid });
    if (found.foreign) foreign++;
    for (const limit of limits) {
      const counts = found.limits.find((one) => one.kind === limit.kind && one.atMost === limit.atMost)?.counts;
      if (counts !== limit.members.includes(player.uid)) differ++;
    }
  }
  report.check(`${sample.length} of its players count in ${competition.name} as the list's limits count them`, differ === 0,
    `${foreign} foreign; ${limits.length} limits, ${differ} differ`);
}

/** The windows of the club's league as the app reads them, or null where it reads none. */
async function readWindows({ app, report, probe, club }) {
  const { unavailable, windows } = await app.must("transfer_windows", { competition: club.leagueUid });
  if (unavailable || windows.length === 0) {
    report.skip("the transfer windows", unavailable ?? "the league has none of its own");
    return null;
  }
  const seen = probeWindows(probe, club.leagueUid);
  const days = (w) => [w.opens, w.closes, w.nextOpens, w.nextCloses].map(numberOf);
  report.check(`the app reads the ${windows.length} windows of league ${club.leagueUid} as the probe does`,
    windows.every((w) => days(w).includes(null) || JSON.stringify(seen.find((s) => s.index === w.index)?.days) === JSON.stringify(days(w))),
    JSON.stringify(windows.map((w) => [w.index, w.kind, ...days(w)])));
  return windows;
}

/** One taken off the list and another put on it, as one batch; then a player of another club, refused. */
async function register({ app, report, probe, club, list, off }) {
  const on = list.registered[0];
  const args = { club: club.uid, team: list.team, kind: list.kind };
  const now = () => probeLists(probe, club.uid).find((one) => one.team === list.team && one.kind === list.kind).on;
  const done = await app.must("register_players", {
    ...args, changes: [{ uid: on, registered: false }, { uid: off.uid, registered: true }],
  });
  const after = now();
  report.check("one taken off the list and one put on it are one change of two, as the probe reads them",
    done.applied === 2 && done.failed.length === 0 && !after.includes(on) && after.includes(off.uid) && after.length === list.registered.length,
    JSON.stringify({ applied: done.applied, failed: done.failed, on: after.length }));
  const logged = (await app.must("change_log")).filter((c) => c.batch === done.batch);
  report.check("both are in the change log, with the list's competitions",
    logged.length === 2 && logged.every((c) => c.field === "registration" && c.registration?.competitions.length === list.competitions.length),
    JSON.stringify(logged.map((c) => [c.name, c.old, c.new, c.registration])));
  const again = await app.must("register_players", { ...args, changes: [{ uid: off.uid, registered: true }] });
  report.check("one registered already is left as he is", again.applied === 0 && again.failed.length === 0);
  const undone = await app.must("undo_batch", { batch: done.batch });
  report.check("the undo puts both back", undone.undone === 2 && undone.failed.length === 0 && same(now(), list.registered), JSON.stringify(undone));

  const other = (await topClubs(app, 5)).find((c) => c.uid !== club.uid);
  const [stranger] = await clubPlayers(app, other, 1);
  const refused = await app.must("register_players", { ...args, changes: [{ uid: stranger.uid, registered: true }] });
  report.check("a player of another club is refused, with nothing written",
    refused.applied === 0 && refused.failed[0]?.error.code === "registration.notHere" && same(now(), list.registered),
    JSON.stringify(refused.failed));
}

/** The dialog, from the More actions menu of the club's Squad tab: one ticked, saved and undone. */
async function inDialog({ app, report, probe, club, list, off }) {
  await app.openClub(club.name, club.uid);
  await app.profileTab("Squad");
  const more = `[...document.querySelectorAll(".squad-buttons .squad-more")].filter(${SHOWN})[0]`;
  await app.waitFor(`!!${more} && !${more}.disabled`, "the squad's More actions");
  await app.click(more, "More actions");
  const item = `[...document.querySelectorAll('[role="menuitem"]')].filter(${SHOWN}).find((b) => /^Squad registration/.test(b.textContent))`;
  await app.waitFor(`!!${item}`, "Squad registration in the menu");
  await app.click(item, "Squad registration");
  const row = `${DIALOG}?.querySelector('tr[data-uid="${off.uid}"]')`;
  await app.waitFor(`!!${row}`, "the player's row in the dialog", 60000);
  const figure = () => app.js(`${DIALOG}.querySelector(".registration-figures dd").textContent.replace(/\\s/g, "")`);
  const of = list.most === null ? "" : `/${list.most}`;
  report.check("the dialog counts who is registered", (await figure()) === `${list.registered.length}${of}`, await figure());
  await app.js(`${row}.scrollIntoView({ block: "center" })`);
  await app.shot("registration-dialog");
  await app.click(`${row}.querySelector("input")`, "his box");
  await app.waitFor(`${row}.dataset.registered === "true" && ${row}.dataset.changed === "true"`, "his row ticked");
  report.check("ticking a player counts him at once", (await figure()) === `${list.registered.length + 1}${of}`, await figure());
  await app.click(`${DIALOG}.querySelector(".registration-save")`, "Save");
  const undo = `${DIALOG}.querySelector(".registration-undo")`;
  await app.waitFor(`!!${undo} && !${undo}.disabled`, "the registration saved", 30000);
  const now = () => probeLists(probe, club.uid).find((one) => one.team === list.team && one.kind === list.kind).on;
  report.check("Save registers him, as the probe reads it", now().includes(off.uid));
  await app.shot("registration-saved");
  await app.click(undo, "Undo");
  await app.waitFor(`!${undo} && ${row}?.dataset.registered === "false"`, "the undo", 30000);
  report.check("and Undo there takes him off again", same(now(), list.registered));
  await app.press("Escape");
  await app.waitFor(`!${DIALOG}`, "the dialog closed");
}

/** A window of the league given another last day through the command, and in the league's panel; what is refused. */
async function changeWindow({ app, report, probe, club, windows }) {
  const window = windows.find((w) => w.changeable && w.opens && w.closes && numberOf(w.closes) < later(numberOf(w.last), -7));
  if (!window) {
    report.skip("changing a transfer window", "the league has none the editor changes");
    return;
  }
  const competition = club.leagueUid;
  const [opens, closes] = [numberOf(window.opens), numberOf(window.closes)];
  const read = () => probeWindows(probe, competition).find((w) => w.index === window.index).days;
  const before = read();
  const args = { competition, index: window.index, from: opens, opens };
  const set = await app.must("set_transfer_window", { ...args, closes: later(closes, 3), later: false });
  report.check("a window closes three days later, and next season's stays as it was",
    JSON.stringify(read()) === JSON.stringify([opens, later(closes, 3), before[2], before[3]]) &&
      numberOf(set.windows.find((w) => w.index === window.index).closes) === later(closes, 3),
    JSON.stringify([before, read()]));
  const logged = (await app.must("change_log")).find((c) => c.id === set.change.id);
  report.check("the change is logged with its days", logged?.field === "window" && logged.window.from.closes === closes &&
    logged.window.to.closes === later(closes, 3), JSON.stringify(logged?.window));
  await app.must("undo_change", { id: set.change.id });
  report.check("the undo puts the day back", JSON.stringify(read()) === JSON.stringify(before), JSON.stringify(read()));

  const outside = await app.invoke("set_transfer_window", { ...args, closes: later(numberOf(window.last)), later: false });
  report.check("a last day after the season's end is refused", !outside.ok && outside.error.code === "window.days", JSON.stringify(outside.error));
  const stale = await app.invoke("set_transfer_window", { ...args, from: later(opens), closes, later: false });
  report.check("a window that opens on another day by now is refused", !stale.ok && stale.error.code === "app.dataChanged", JSON.stringify(stale.error));
  report.check("and neither wrote anything", JSON.stringify(read()) === JSON.stringify(before));
  const fixed = windows.find((w) => !w.changeable && w.opens);
  if (fixed) {
    const refused = await app.invoke("set_transfer_window", {
      competition, index: fixed.index, from: numberOf(fixed.opens), opens: numberOf(fixed.opens), closes: numberOf(fixed.opens), later: false,
    });
    report.check("a window the game makes itself is refused", !refused.ok && refused.error.code === "window.fixed", JSON.stringify(refused.error));
  }

  // The same in the panel of the league.
  await app.openTab("Competitions");
  await app.waitFor(`${VIS}(".search input")`, "the competitions' search");
  await app.setInput(`${VIS}(".search input")`, String(competition));
  const rows = `[...document.querySelectorAll("table.competition-grid tbody tr")].filter(${SHOWN})`;
  const league = `${rows}.find((tr) => tr.querySelector("td.uid")?.textContent.trim() === "${competition}")`;
  await app.waitFor(`!!${league}`, "the league's row", 60000);
  await sleep(300);
  await app.click(league, "the league's row");
  const line = `${PANEL}?.querySelector('.window-table tr[data-window="${window.index}"]')`;
  await app.waitFor(`!!${line}`, "the league's windows", 30000);
  await app.js(`${line}.scrollIntoView({ block: "center" })`);
  await app.click(`${line}.querySelector(".window-change")`, "Change");
  const form = `${PANEL}.querySelector(".window-form")`;
  await app.waitFor(`!!${form}`, "the window's form");
  const day = `${form}.querySelector('[data-day="closes"]')`;
  report.check("the form has the window's days", (await app.js(`${day}.value`)) === isoOf(closes));
  await app.setInput(day, isoOf(later(numberOf(window.last))));
  await app.waitFor(`!!${form}.querySelector(".move-note.invalid") && ${form}.querySelector("button.primary").disabled`, "the day refused in the form");
  await app.setInput(day, isoOf(later(closes, 2)));
  await app.waitFor(`!${form}.querySelector("button.primary").disabled`, "Save");
  await app.shot("registration-window");
  await app.click(`${form}.querySelector("button.primary")`, "Save");
  await app.waitFor(`!${form}`, "the window saved", 30000);
  report.check("Save there writes the day typed", read()[1] === later(closes, 2), JSON.stringify(read()));
  const typed = (await app.must("change_log")).find((c) => c.field === "window" && c.undoneAt == null);
  if (typed) await app.must("undo_change", { id: typed.id });
  report.check("and is undone", !!typed && JSON.stringify(read()) === JSON.stringify(before), JSON.stringify(read()));
  await app.press("Escape");
}

/** The players of the club `uid` who need a permit there, as `fmlibre-probe permits` reads them: "Has" or "Lacks". */
function probePermits(probe, uid) {
  const states = new Map();
  for (const line of probe.run(["permits", uid]).split(/\r?\n/)) {
    const m = line.match(/^\s+.*\((\d+)\): (Has|Lacks)$/);
    if (m) states.set(Number(m[1]), m[2]);
  }
  return states;
}

/** The permit a foreigner gets with a move to a British club, and one given to a player who lacks it. */
async function permits({ app, report, probe }) {
  let lines;
  try {
    lines = probe.run(["permits"]);
  } catch {
    report.skip("work permits", "this build's layout does not place them");
    return;
  }
  const clubs = await topClubs(app, 30);
  const [british, others] = [clubs.filter((c) => BRITISH.includes(c.nation)), clubs.filter((c) => !BRITISH.includes(c.nation))];
  let moved = null;
  search: for (const from of others.slice(3)) {
    for (const player of (await clubPlayers(app, from, 12)).slice(3).filter((p) => !NEED_NONE_THERE.includes(p.nation))) {
      // One with a second nationality may need none.
      const { ties, relations } = await app.must("player_details", { uid: player.uid });
      if ((ties ?? relations ?? []).some((tie) => tie.tie === "nationality" || tie.tie === "workPermit")) continue;
      for (const to of british.slice(0, 4)) {
        const plan = await app.invoke("plan_club_move", { uid: player.uid, club: to.uid, terms: {}, fee: null, release: null });
        if (plan.ok) {
          moved = { player, from, to };
          break search;
        }
      }
    }
  }
  if (moved === null) {
    report.skip("a permit with a move", "the app agrees to no move of a foreigner to a British club");
  } else {
    const { player, from, to } = moved;
    report.note(`permit: ${player.name} (${player.uid}): ${from.name} → ${to.name}`);
    const before = probePermits(probe, to.uid);
    const done = await app.must("move_player", { uid: player.uid, club: to.uid, terms: {}, fee: null, release: null });
    report.check("a foreigner moved to a British club gets a work permit with the move, and the log names him",
      probePermits(probe, to.uid).get(player.uid) === "Has" && done.moved?.permits?.includes(player.name), JSON.stringify(done.moved?.permits));
    const details = await app.must("player_details", { uid: player.uid });
    report.check("his profile says he has it", details.permit === "has", JSON.stringify(details.permit));
    await app.must("undo_change", { id: done.id });
    report.check("the undo of the move takes it away with him",
      JSON.stringify([...probePermits(probe, to.uid)]) === JSON.stringify([...before]) &&
        (await app.must("player_details", { uid: player.uid })).clubUid === from.uid);
  }

  const lacking = [...lines.matchAll(/lack it: (.*)$/gm)].flatMap((m) => [...m[1].matchAll(/\((\d+), /g)].map((n) => Number(n[1])));
  let player = null;
  for (const uid of lacking) {
    const details = await app.invoke("player_details", { uid });
    if (details.ok && details.value.permit === "lacks") {
      player = details.value;
      break;
    }
  }
  if (player === null) {
    report.skip("giving a permit", "nobody at a club lacks one");
    return;
  }
  report.note(`gives one to ${player.name} (${player.uid}), ${player.club}`);
  const state = () => probePermits(probe, player.clubUid).get(player.uid);
  const given = await app.must("give_work_permit", { uid: player.uid });
  report.check("one who lacks a permit is given one, as the probe reads it", state() === "Has" && given.field === "permit", JSON.stringify(given.tie));
  const twice = await app.invoke("give_work_permit", { uid: player.uid });
  report.check("and not a second one", !twice.ok, JSON.stringify(twice.error));
  await app.must("undo_change", { id: given.id });
  report.check("the undo takes it away", state() === "Lacks", state());
}
