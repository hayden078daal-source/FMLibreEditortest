// What a club keeps in lists of its own (Windows), where the build's layout places them: its debts, its affiliated
// clubs, what its board and supporters ask of it, its kits, and beside them its sponsorship deals. Each is read as the
// probe reads it, and the club's profile lists it. With --writes, something is added to each, changed and taken away
// through the commands, and some of it in the profile's dialogs; the probe reads each back, and after the undo it prints
// what it printed before, address by address.
import { sleep, VIS } from "../lib/app.mjs";
import { topClubs } from "../lib/witness.mjs";

export const name = "clublists";
export const writes = false;

const PANEL = `${VIS}(".profile:not(.popup)")`;
const DIALOG = `document.querySelector(".record-dialog")`;
/** How many rows a list shows until all are asked for. */
const ROWS = 6;

const text = (value) => JSON.stringify(value);
const hex = (id) => `0x${id.toString(16)}`;
const colour = (value) => `#${value.toString(16).padStart(6, "0")}`;
const KITS = ["home", "away", "third"];
const PARTS = { 1: "shirt", 4: "shorts", 5: "socks" };

/** What `fmlibre-probe club-records` prints of a club's lists, a line of each record's values, as `ofApp` words them. */
function probed(probe, uid) {
  const read = { debts: [], affiliations: [], objectives: [], kits: [] };
  for (const line of probe.run(["club-records", uid]).split(/\r?\n/)) {
    const debt = line.match(/^ {4}(0x\w+) kind +(\d+) +£(\d+) left of £(\d+) +£(\d+) a month/);
    const tie = line.match(/^ {4}(0x\w+) (has|of) .*\((\d+)\) +kind (0x\w+) +£(\d+) a year +with \[([\d, ]*)\]/);
    const goal = line.match(/^ {4}(0x\w+) (0x\w\w)( -?\d+)? +importance (\d+)( +supporters)?( +culture)?/);
    const kit = line.match(/^ {4}(0x\w+) (\w+) +(\w+) +(outfield|goalkeeper) +(#\w{6}) with (#\w{6}), number (#\w{6})/);
    if (debt) read.debts.push(debt.slice(1).join(" "));
    if (tie) read.affiliations.push([...tie.slice(1, 6), tie[6].replaceAll(" ", "")].join(" "));
    if (goal) read.objectives.push([goal[1], goal[2], goal[3]?.trim() ?? "-", goal[4], !!goal[5], !!goal[6]].join(" "));
    if (kit) read.kits.push(kit.slice(1).join(" "));
  }
  return read;
}

/** The same of what the app reads (`club_records`). */
const ofApp = ({ debts, affiliations, vision, kits }) => ({
  debts: debts.map((d) => [hex(d.id), d.kind, d.left, d.original, d.payment].join(" ")),
  affiliations: affiliations.map((a) =>
    [hex(a.id), a.main ? "of" : "has", a.club, hex(a.kind), a.fee, a.benefits.join(",")].join(" ")),
  objectives: (vision?.objectives ?? []).map((o) =>
    [hex(o.id), `0x${o.kind.toString(16).padStart(2, "0")}`, o.number ?? "-", o.importance, o.supporters, o.culture].join(" ")),
  kits: (kits?.parts ?? []).map((p) =>
    [hex(p.id), KITS[p.kit], PARTS[p.part], p.goalkeeper ? "goalkeeper" : "outfield", ...[p.main, p.second, p.number].map(colour)].join(" ")),
});

export async function run({ app, report, probe, connection, writes }) {
  let found = null;
  for (const club of await topClubs(app, 20)) {
    const records = await app.must("club_records", { club: club.uid });
    if (records.debts === null) {
      report.skip("the lists of a club", "this build's layout does not place them");
      return;
    }
    if (records.vision?.objectives.length && records.kits?.parts.length) {
      const read = { club, records };
      if (records.debts.length > 0) {
        found = read;
        break;
      }
      found ??= read;
    }
  }
  if (!found) {
    report.skip("the lists of a club", "none of the best known clubs has a vision and kits");
    return;
  }
  const { club, records } = found;
  const seen = ofApp(records);
  const counts = Object.entries(seen).map(([list, rows]) => `${rows.length} ${list}`).join(", ");
  report.check(`${club.name}'s lists are read as the probe reads them`, text(probed(probe, club.uid)) === text(seen), counts);
  report.check("each objective has an importance of 1 to 10, and the ones to add are told",
    records.vision.objectives.every((o) => o.importance >= 1 && o.importance <= 10) && records.vision.offered.length === 25);
  await shown({ app, report, club, records });
  if (!writes) return;
  const today = connection.gameDate.year * 10000 + connection.gameDate.month * 100 + connection.gameDate.day;
  await commands({ app, report, probe, club, today });
  await inProfile({ app, report, probe, club });
}

/** The profile: the club's deals and debts in its Finances tab, the rest in its Overview. */
async function shown({ app, report, club, records }) {
  await app.openClub(club.name, club.uid);
  const rows = (group) => `[...(${PANEL}?.querySelectorAll("section.${group} .record-row") ?? [])]`;
  const held = Object.fromEntries(Object.entries(ofApp(records)).map(([list, of]) => [list, of.length]));
  await app.profileTab("Finances");
  await app.waitFor(`${PANEL}.querySelector("section.club-debts")`, "the debts", 30000);
  const debts = await app.js(`${rows("club-debts")}.length`);
  report.check("its Finances tab lists its debts", debts === Math.min(held.debts, ROWS), `${debts} of ${held.debts}`);
  await app.shot("clublists-finances");
  await app.profileTab("Overview");
  await app.waitFor(`${PANEL}.querySelector("section.club-vision")`, "the vision", 30000);
  const ties = await app.js(`${rows("club-affiliates")}.length`);
  report.check("its Overview lists its affiliated clubs", ties === Math.min(held.affiliations, ROWS), `${ties} of ${held.affiliations}`);
  const goals = await app.js(`${rows("club-vision")}.map((row) => row.querySelector(".record-name").textContent)`);
  report.check("and what is asked of it, each in words", goals.length > 0 && goals.every((goal) => goal !== "" && !/undefined|0x/.test(goal)), goals.slice(0, 3).join("; "));
  const kits = await app.js(`${PANEL}.querySelectorAll("section.club-kits .kit-picture").length`);
  report.check("and draws its kits", kits > 0 && kits <= 3, `${kits} kits`);
  await app.shot("clublists-overview");
}

/** Everything the probe prints of the deals and the lists of `club`. */
const printed = (probe, uid) => `${probe.run(["club-records", uid])}\n${probe.run(["sponsorships", uid])}`;

/** Each kind of change through its command, then undone. */
async function commands({ app, report, probe, club, today }) {
  const year = Math.floor(today / 10000);
  const at = { club: club.uid };
  const lists = async (uid = club.uid) => app.must("club_records", { club: uid });
  const deals = async () => (await app.must("club_sponsorships", at)).deals;
  const was = printed(probe, club.uid);
  const start = await lists();
  const running = (await deals()).find((deal) => !deal.ended);
  const other = (await topClubs(app, 40)).find((c) => c.uid !== club.uid && !start.affiliations.some((a) => a.club === c.uid));
  const theirs = printed(probe, other.uid);
  const goal = start.vision.offered.find((o) => o.culture && o.range === null && !start.vision.objectives.some((has) => has.kind === o.kind));
  const asked = start.vision.objectives[0];
  const importance = asked.importance === 10 ? 9 : 10;
  const shirt = start.kits.parts[0];
  const terms = { kind: 13, perSeason: 4_000_000, start: today, end: (year + 3) * 10000 + 630 };
  const loan = { kind: 1, left: 12_000_000, interest: 500, end: (year + 5) * 10000 + 630 };
  const near = (left, wanted) => left >= wanted && left < wanted * 1.02;
  const steps = [
    ["a sponsorship deal is added", { list: "deals", id: null, terms },
      async () => (await deals()).some((d) => d.kind === 13 && d.perSeason === 4_000_000 && !d.ended)],
    ["a debt is added", { list: "debts", id: null, terms: loan },
      async () => (await lists()).debts.some((d) => near(d.left, loan.left) && d.interest === 500 && d.payment > 0)],
    ["a club becomes its affiliate, in both clubs' lists",
      { list: "affiliates", id: null, other: other.uid, main: false, terms: { kind: 0x400, fee: 250_000, benefits: [2, 14] } },
      async () => (await lists()).affiliations.some((a) => a.club === other.uid && !a.main && a.fee === 250_000) &&
        (await lists(other.uid)).affiliations.some((a) => a.club === club.uid && a.main && text(a.benefits) === "[2,14]")],
    ["something more is asked of it",
      { list: "objectives", id: null, terms: { kind: goal.kind, number: null, importance: 7, supporters: true } },
      async () => (await lists()).vision.objectives.some((o) => o.kind === goal.kind && o.importance === 7 && o.supporters && o.culture)],
    ["an objective matters more or less",
      { list: "objectives", id: asked.id, terms: { kind: asked.kind, number: asked.number, importance, supporters: asked.supporters } },
      async () => (await lists()).vision.objectives.find((o) => o.id === asked.id)?.importance === importance],
    ["an objective is dropped", { list: "objectives", id: asked.id, terms: null },
      async () => !(await lists()).vision.objectives.some((o) => o.id === asked.id)],
    // A save keeps five bits of each channel, and so does what is written.
    ["a kit takes other colours",
      { list: "kits", colours: { foreground: 0x123456, background: 0xabcdef }, parts: [{ id: shirt.id, main: 0x00a050, second: 0xffcc00, number: 0x102030 }] },
      async () => {
        const { kits } = await lists();
        const now = kits.parts.find((part) => part.id === shirt.id);
        return now.main === 0x00a050 && now.second === 0xf8c800 && now.number === 0x102030 && kits.colours.background === 0xabcdef;
      }],
  ];
  if (running) {
    const { kind, start: from, end } = running;
    const number = (day) => day.year * 10000 + day.month * 100 + day.day;
    const raised = { kind, perSeason: 7_654_321, start: number(from), end: number(end) };
    steps.push(
      ["a deal pays another amount", { list: "deals", id: running.id, terms: raised },
        async () => (await deals()).find((d) => d.id === running.id)?.perSeason === 7_654_321],
      ["a deal is taken away", { list: "deals", id: running.id, terms: null }, async () => !(await deals()).some((d) => d.id === running.id)]);
  }
  const [debt] = start.debts;
  if (debt) {
    steps.push(
      ["less is left of a debt", { list: "debts", id: debt.id, terms: { ...loan, kind: debt.kind, left: 1_000_000 } },
        async () => near((await lists()).debts.find((d) => d.id === debt.id)?.left, 1_000_000) || !debt.monthly],
      ["a debt is cleared", { list: "debts", id: debt.id, terms: null }, async () => !(await lists()).debts.some((d) => d.id === debt.id)]);
  }
  const [tie] = start.affiliations;
  if (tie) {
    steps.push(["an affiliation ends, for both clubs", { list: "affiliates", id: tie.id, terms: null },
      async () => !(await lists()).affiliations.some((a) => a.id === tie.id) && !(await lists(tie.club)).affiliations.some((a) => a.id === tie.id)]);
  }
  for (const [what, edit, holds] of steps) {
    const { applied, failed } = await app.must("change_club_record", { ...at, edit });
    const held = await holds();
    const told = printed(probe, club.uid) !== was;
    for (const change of [...applied].reverse()) await app.must("undo_change", { id: change.id });
    report.check(`${what}, as the probe reads it, and undone`,
      held && told && failed.length === 0 && applied.length === 1 && printed(probe, club.uid) === was, `${applied[0]?.field}`);
  }
  report.check(`${other.name}'s lists are as they were too`, printed(probe, other.uid) === theirs);

  // Before the undo the club spends something, as the game would.
  const balance = () => probe.get("club", club.uid, ["finance.balance"])["finance.balance"];
  const paidLoan = { list: "debts", id: null, terms: loan, paid: true };
  const had = balance();
  const { applied } = await app.must("change_club_record", { ...at, edit: paidLoan });
  const paid = balance();
  probe.set("club", club.uid, "finance.balance", paid - 1_000_000);
  await app.must("undo_change", { id: applied[0].id });
  const left = balance();
  probe.set("club", club.uid, "finance.balance", had);
  report.check("a loan's money goes into the balance, and one undo takes the loan back and the money by its amount",
    applied.length === 1 && paid === had + loan.left && left === had - 1_000_000 && printed(probe, club.uid) === was,
    [had, paid, left].join(", "));
  // The app looks at frozen money every two seconds.
  await app.must("freeze_money", { club: club.uid, frozen: true });
  const [frozenLoan] = (await app.must("change_club_record", { ...at, edit: paidLoan })).applied;
  await sleep(2500);
  const raised = balance();
  await app.must("undo_change", { id: frozenLoan.id });
  await sleep(2500);
  const back = balance();
  await app.must("freeze_money", { club: club.uid, frozen: false });
  report.check("frozen money goes up with a loan and down again with its undo", raised === paid && back === had, `${raised}, ${back}`);
  await smallClubs({ app, report, probe, paidLoan });

  const refused = [];
  for (const edit of [
    { list: "deals", id: null, terms: { ...terms, start: terms.end, end: terms.start } },
    { list: "objectives", id: null, terms: { kind: 0x01, number: null, importance: 5, supporters: false } },
    { list: "debts", id: 0x1000, terms: null },
    ...(tie ? [{ list: "affiliates", id: null, other: tie.club, main: true, terms: { kind: 0, fee: 0, benefits: [] } }] : []),
  ]) {
    const answer = await app.invoke("change_club_record", { ...at, edit });
    refused.push(answer.ok ? "written" : answer.error.code);
  }
  report.check("a deal that ends before it starts, a goal of no competition, a debt that is gone and the same club twice are refused",
    text(refused) === text(["club.recordTerms", "club.recordTerms", "club.recordGone", "club.recordSame"].slice(0, refused.length)) &&
      printed(probe, club.uid) === was, refused.join(", "));
}

/** Clubs outside the leagues being played: one the game keeps no balance for, and one with a single deal. */
async function smallClubs({ app, report, probe, paidLoan }) {
  let [poor, single] = [null, null];
  for (const club of (await topClubs(app, 3000)).slice(-400)) {
    if (poor === null && (await app.must("club_details", { uid: club.uid })).finances === null) poor = club;
    if (single === null) {
      const { deals } = await app.must("club_sponsorships", { club: club.uid });
      if (deals.length === 1) single = { club, id: deals[0].id };
    }
    if (poor && single) break;
  }
  if (poor) {
    const was = printed(probe, poor.uid);
    const answer = await app.invoke("change_club_record", { club: poor.uid, edit: paidLoan });
    report.check("a loan's money is refused where the club has no balance, and the loan with it",
      !answer.ok && answer.error.code === "edit.noRecord" && printed(probe, poor.uid) === was, `${poor.name}: ${answer.error?.code}`);
  } else report.skip("a loan's money where the club has no balance", "every club has one");
  if (single) {
    const { club, id } = single;
    const was = printed(probe, club.uid);
    const { applied } = await app.must("change_club_record", { club: club.uid, edit: { list: "deals", id, terms: null } });
    const { deals } = await app.must("club_sponsorships", { club: club.uid });
    await app.must("undo_change", { id: applied[0].id });
    report.check("a club's only deal is taken away, and comes back", deals.length === 0 && printed(probe, club.uid) === was, club.name);
  } else report.skip("a club's only deal", "no club has just one");
}

/** In the profile: a debt from the dialog, an objective's importance and a kit's colour, each undone from its notice. */
async function inProfile({ app, report, probe, club }) {
  const was = printed(probe, club.uid);
  const known = (await app.must("change_log")).length;
  const inDialog = (label) => `[...${DIALOG}.querySelectorAll("button")].find((b) => b.textContent === ${JSON.stringify(label)})`;
  const quiet = `!${DIALOG} && ${PANEL}.getAttribute("aria-busy") === "false"`;
  const undo = async () => app.must("undo_change", { id: (await app.must("change_log"))[0].id });
  const save = async (what) => {
    await app.waitFor(`${inDialog("Save")} && !${inDialog("Save")}.disabled`, `${what}: Save`);
    await app.shot(`clublists-${what}`);
    await app.click(inDialog("Save"), "Save");
    await app.waitFor(quiet, `${what}: saved`, 20000);
  };

  await app.openClub(club.name, club.uid);
  await app.profileTab("Finances");
  const owed = (await app.must("club_records", { club: club.uid })).debts.length;
  await app.click(`${PANEL}.querySelector("section.club-debts .record-foot .heal-toggle")`, "Add a debt");
  await app.waitFor(DIALOG, "the dialog of a new debt");
  await app.setInput(`${DIALOG}.querySelector("input[type=number]")`, "20000000");
  await save("debt");
  const debts = (await app.must("club_records", { club: club.uid })).debts;
  report.check("Add a debt adds one", debts.length === owed + 1, debts.map((d) => `${d.kind} ${d.left}`).join(", "));
  await undo();

  await app.profileTab("Overview");
  const goal = `${PANEL}.querySelector("section.club-vision .record-row button.record-value")`;
  await app.click(goal, "an objective's importance");
  await app.waitFor(DIALOG, "the dialog of the objective");
  const select = `[...${DIALOG}.querySelectorAll("select")].at(-1)`;
  const other = await app.js(`[...${select}.options].find((option) => option.value !== ${select}.value).value`);
  await app.setInput(select, other);
  await save("objective");
  report.check("an objective's importance is changed in its dialog", printed(probe, club.uid) !== was);
  await undo();

  await app.click(`${PANEL}.querySelector("section.club-kits .heal-toggle")`, "Change the colours");
  await app.waitFor(DIALOG, "the dialog of the kits");
  const picker = `${DIALOG}.querySelector(".kit-table input[type=color]")`;
  await app.setInput(picker, (await app.js(`${picker}.value`)) === "#00a050" ? "#a05000" : "#00a050");
  await save("kits");
  report.check("a kit's colour is changed in its dialog", printed(probe, club.uid) !== was);
  await undo();

  const log = await app.must("change_log");
  report.check("each is in the log, undone, and the club is as it was",
    log.slice(0, log.length - known).every((change) => change.undoneAt != null) && printed(probe, club.uid) === was,
    `${log.length - known} changes`);
}
