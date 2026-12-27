// Moves agreed for a later day: a transfer with every clause (instalments, bonuses, a buy-back price, a part of his wage
// paid on), arranged for a day ten days on, is listed among the moves the game is to make, changed, called off and
// brought back, by the commands and in the window (Scouting › Transfers › Future transfers); two moves are undone out of
// order, each from the list as it is by then; one of the game's own keeps its player where he is; then three players at
// once.
// Everything is undone before the end, and the game is not moved on: what it does on the day is checked in the game (see
// docs/recon/fm27-transfer-offers.md).
import { sleep } from "../lib/app.mjs";
import { openSection } from "../lib/scouting.mjs";
import { clubPlayers, topClubs } from "../lib/witness.mjs";

export const name = "pending";
export const writes = true;

/** The day `days` after `date` ({year, month, day}), as a number like 20261019. */
function dayAfter(date, days) {
  const day = new Date(Date.UTC(date.year, date.month - 1, date.day + days));
  return day.getUTCFullYear() * 10000 + (day.getUTCMonth() + 1) * 100 + day.getUTCDate();
}

/** The same day some years later, as the game keeps a day (29 February is the 28th of a common year). */
const yearsOn = (day, years) => day + years * 10000 - (day % 10000 === 229 ? 1 : 0);

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

/** The names of the terms a change says it changed. */
const terms = (change) => (change.moved?.revised?.changed ?? []).map(({ term }) => term);

/**
 * Two moves arranged, changed and called off in turn, and undone in another order than they were made in: the game keeps
 * one list of the moves due for all of them, so each undo goes by that list as it is by then.
 */
async function outOfOrder({ app, report, from, to, other, deal, player, listed, today }) {
  const plans = (uid) => app.invoke("plan_arranged_transfer", { uid, club: other.uid, deal });
  let second = null;
  for (const candidate of (await clubPlayers(app, from, 20)).slice(3)) {
    if (candidate.uid !== player.uid && (await plans(candidate.uid)).ok) {
      second = candidate;
      break;
    }
  }
  if (second === null) {
    report.skip("undoes two moves out of order", "one player alone can go");
    return;
  }
  const arrange = (who, club) => app.must("arrange_transfer", { uid: who.uid, club: club.uid, deal });
  const undo = (change) => app.invoke("undo_change", { id: change.id });
  const waiting = async () => (await app.must("pending_moves")).filter((row) => row.byEditor).map((row) => row.uid).sort();
  const both = [player.uid, second.uid].sort();
  const numberOf = async (who) => (await app.must("pending_moves")).find((row) => row.uid === who.uid).number;
  const undoneAt = async (change) => (await app.must("change_log")).find((entry) => entry.id === change.id).undoneAt;

  const first = await arrange(player, to);
  const off = await app.must("call_off_pending_move", { uid: player.uid, number: await numberOf(player) });
  // He moves to another club at once: the first club has him no more, so it cannot sell him on the day.
  const moved = await app.invoke("move_player", { uid: player.uid, club: other.uid, terms: {}, fee: null, release: null });
  if (moved.ok) {
    const away = await undo(off);
    report.check(
      "a move called off does not come back once he has left the club",
      !away.ok && away.error.code === "arrange.leftClub",
      away.ok ? "undone" : away.error.code,
    );
    const home = await undo(moved.value);
    report.check("he goes back to it", home.ok, home.error?.code ?? "");
  } else {
    report.skip("holds a move called off once he has left the club", moved.error.code);
  }
  // He is agreed with another club in the meantime: the first move cannot wait beside it.
  const elsewhere = await arrange(player, other);
  const clash = await undo(off);
  report.check(
    "a move called off does not come back while another waits for him",
    !clash.ok && clash.error.code === "arrange.underWay",
    clash.ok ? "undone" : clash.error.code,
  );
  const gone = await undo(elsewhere);
  const arranged = await arrange(second, other);
  const back = await undo(off);
  report.check(
    "it comes back beside one arranged since",
    gone.ok && back.ok && same(await waiting(), both),
    `${JSON.stringify(gone.error ?? back.error)} ${await waiting()}`,
  );
  const changed = await app.must("change_pending_move", {
    uid: player.uid,
    number: await numberOf(player),
    change: { day: dayAfter(today, 14) },
  });
  const taken = await undo(first);
  report.check(
    "undoing the first takes it back, with what was changed of it, and leaves the other",
    taken.ok && same(await waiting(), [second.uid]) && (await undoneAt(changed)) !== null,
    `${JSON.stringify(taken.error)} ${await waiting()}`,
  );
  // Between the two, the wage and the day are held against what the clubs agreed.
  const terms = { uid: second.uid, number: await numberOf(second) };
  const refused = async (what, change, code) => {
    const plan = await app.invoke("change_pending_move", { ...terms, change });
    report.check(`${what} is refused`, !plan.ok && plan.error.code === code, plan.ok ? "changed" : plan.error.code);
    if (plan.ok) await undo(plan.value);
  };
  await refused("a wage below the part the selling club pays", { wage: 500 }, "move.outOfRange");
  const last = await undo(arranged);
  const left = await app.must("pending_moves");
  report.check("with both undone the list is as it was", last.ok && same(left, listed), `${listed.length} → ${left.length} moves`);
}

/** A player the game is to move on a day of its own stays where he is until then: no move now, and no release. */
async function theGamesOwn({ app, report, listed, clubs }) {
  for (const row of listed.filter((move) => !move.byEditor)) {
    const club = clubs.find(({ uid }) => uid !== row.from?.uid && uid !== row.to?.uid);
    const found = await app.invoke("player_details", { uid: row.uid });
    if (!found.ok || !club) continue;
    const now = await app.invoke("plan_club_move", { uid: row.uid, club: club.uid, terms: {} });
    const release = await app.invoke("plan_release", { uid: row.uid });
    report.check(
      "a player the game itself is to move cannot be moved or released before that",
      [now, release].every((plan) => !plan.ok && plan.error.code === "arrange.underWay"),
      `${row.name}: ${[now, release].map((plan) => plan.error?.code ?? "planned").join(", ")}`,
    );
    return;
  }
  report.skip("holds a player the game itself is to move", "the game has none agreed");
}

export async function run({ app, report }) {
  const connection = await app.must("current_connection");
  if (!connection.arrangesTransfers || !connection.arrangesClauses) {
    report.skip("lists and changes the moves agreed for a later day", "this build does not arrange a transfer's clauses");
    return;
  }
  const [from, to, other] = await topClubs(app, 3);
  const day = dayAfter(connection.gameDate, 10);
  const league = (await app.must("transfer_competitions", { club: to.uid }))[0];
  report.check("the club's league is the first competition a bonus can be for", !!league?.name, JSON.stringify(league));
  const clauses = {
    sellOn: 15,
    instalments: { amount: 12_000_000, months: 24 },
    bonuses: [
      { amount: 1_000_000, for: "leagueAppearances", count: 25 },
      { amount: 500_000, for: "caps", count: 10 },
      { amount: 20_000, for: "eachAppearance", count: 30 },
      { amount: 750_000, for: "leagueGoals", count: 12 },
      { amount: 2_000_000, for: "winning", competition: league.uid },
      { amount: 600_000, for: "survival", competition: league.uid },
    ],
    buyBack: { fee: 90_000_000, from: yearsOn(day, 1), until: yearsOn(day, 2) },
    wageContribution: 1_000,
  };
  const deal = { fee: 6_543_210, day, clauses };
  let player = null;
  const refusals = new Set();
  for (const candidate of (await clubPlayers(app, from, 20)).slice(3)) {
    const plan = await app.invoke("plan_arranged_transfer", { uid: candidate.uid, club: to.uid, deal });
    if (plan.ok) {
      player = candidate;
      break;
    }
    refusals.add(plan.error.code);
  }
  if (!player) {
    report.check("finds a player the app agrees to arrange a transfer for", false, [...refusals].join(", "));
    return;
  }
  report.note(`witness: ${player.name} (${player.uid}), ${from.name} → ${to.name} on ${day}`);

  // What cannot be agreed is refused by name, before anything is written.
  const refused = async (what, change, code) => {
    const plan = await app.invoke("plan_arranged_transfer", { uid: player.uid, club: to.uid, deal: { ...deal, ...change } });
    report.check(`${what} is refused`, !plan.ok && plan.error.code === code, plan.ok ? "planned" : plan.error.code);
  };
  await refused("a move today", { day: dayAfter(connection.gameDate, 0) }, "arrange.day");
  await refused("a buy-back price before he joins", { clauses: { buyBack: { fee: 1_000_000, from: day, until: day } } }, "arrange.buyBackDays");
  await refused(
    "a bonus for a competition the game does not have",
    { clauses: { bonuses: [{ amount: 1, for: "winning", competition: 4_000_000_000 }] } },
    "arrange.competition",
  );
  await refused(
    "a bonus after no match at all",
    { clauses: { bonuses: [{ amount: 1, for: "leagueAppearances", count: 0 }] } },
    "move.outOfRange",
  );

  const listed = await app.must("pending_moves");
  const rowOf = async (uid = player.uid) => (await app.must("pending_moves")).find((row) => row.uid === uid);
  report.check("he is not among the moves agreed yet", !listed.some((row) => row.uid === player.uid), `${listed.length} moves`);

  const arranged = await app.must("arrange_transfer", { uid: player.uid, club: to.uid, deal });
  const undo = [arranged.id];
  try {
    const row = await rowOf();
    report.check(
      "once arranged he is, with the clubs, the day and the fee",
      row?.kind === "transfer" && row.byEditor && row.from?.uid === from.uid && row.to?.uid === to.uid && row.day === day && row.fee === deal.fee,
      JSON.stringify(row && { kind: row.kind, day: row.day, fee: row.fee, byEditor: row.byEditor }),
    );
    // The clauses as they were asked for, with the name the game has for the competition.
    const named = { ...clauses, bonuses: clauses.bonuses.map((b) => (b.competition ? { ...b, competitionName: league.name } : b)) };
    const sorted = (c) => ({ ...c, bonuses: [...(c?.bonuses ?? [])].map((b) => JSON.stringify(Object.entries(b).sort())).sort() });
    const flat = (c) => Object.entries(sorted(c)).sort();
    report.check("and every clause, read back from the offer", same(flat(row?.clauses), flat(named)), JSON.stringify(row?.clauses));

    const again = { day: dayAfter(connection.gameDate, 12), fee: 7_000_000, clauses: { profitShare: 25 } };
    const changed = await app.must("change_pending_move", { uid: player.uid, number: row.number, change: again });
    undo.push(changed.id);
    const after = await rowOf();
    report.check(
      "his day, fee and clauses change",
      after?.day === again.day && after.fee === again.fee && same(after.clauses, again.clauses),
      JSON.stringify(after && { day: after.day, fee: after.fee, clauses: after.clauses }),
    );
    report.check("and the log names each", same(terms(changed), ["day", "fee", "clauses"]), JSON.stringify(changed.moved?.revised));
    await app.must("undo_change", { id: changed.id });
    undo.pop();
    report.check("the undo brings the old terms back", same(await rowOf(), row));

    const off = await app.must("call_off_pending_move", { uid: player.uid, number: row.number });
    undo.push(off.id);
    const free = await app.invoke("plan_arranged_transfer", { uid: player.uid, club: to.uid, deal });
    report.check(
      "called off, he is off the list and can be planned again",
      off.moved?.revised === "calledOff" && (await rowOf()) === undefined && free.ok,
      free.ok ? "" : free.error.code,
    );
    const twice = await app.invoke("call_off_pending_move", { uid: player.uid, number: row.number });
    report.check("a second call is refused", !twice.ok && twice.error.code === "arrange.notPending", twice.ok ? "done" : twice.error.code);
    await app.must("undo_change", { id: off.id });
    undo.pop();
    report.check("the undo agrees the move again", same(await rowOf(), row));

    // The same in the window.
    await openSection(app, "agreed");
    const line = `document.querySelector('.scout-agreed tr[data-uid="${player.uid}"]')`;
    await app.waitFor(line, "his row", 30000);
    await app.click(`document.querySelector('.scout-agreed [data-filter="editor"]')`, "Arranged here");
    const shown = await app.js(`[...document.querySelectorAll(".scout-agreed tr[data-uid]")].map((r) => Number(r.dataset.uid))`);
    report.check("Future transfers shows him among those arranged here", same(shown, [player.uid]), shown.join());
    await app.click(`document.querySelector('.scout-agreed [data-view="calendar"]')`, "Calendar");
    const cell = `document.querySelector('.agreed-day[data-day="${day}"]')`;
    await app.waitFor(cell, "the day in the calendar");
    report.check("the calendar has him on the day", await app.js(`${cell}.textContent.includes(${JSON.stringify(player.name)})`));
    await app.shot("pending-calendar");
    await app.click(`document.querySelector('.scout-agreed [data-view="list"]')`, "List");
    const dialog = `document.querySelector(".change-move-dialog")`;
    await app.click(`${line}.querySelector(".agreed-change")`, "Change");
    await app.waitFor(dialog, "the dialog that changes the move");
    await app.shot("pending-change");
    const fee = `document.getElementById([...${dialog}.querySelectorAll("label")].find((l) => l.textContent === "Transfer fee").htmlFor)`;
    await app.setInput(fee, "8000000");
    await app.click(`${dialog}.querySelector(".change-move-save")`, "Save changes");
    await app.waitFor(`!${dialog}`, "the dialog to close", 30000);
    const saved = await rowOf();
    // The log lists the newest change first.
    const lastChange = async () => (await app.must("change_log")).find((c) => c.uid === player.uid && c.undoneAt == null);
    const byWindow = await lastChange();
    undo.push(byWindow.id);
    report.check(
      "the dialog changes the fee and leaves the rest",
      saved?.fee === 8_000_000 && same({ ...saved, fee: row.fee }, row) && same(terms(byWindow), ["fee"]),
      `${saved?.fee}, ${JSON.stringify(byWindow.moved?.revised)}`,
    );
    await app.waitFor(`${line}?.querySelector(".agreed-change")`, "his row");
    await app.click(`${line}.querySelector(".agreed-change")`, "Change");
    await app.waitFor(dialog, "the dialog that changes the move");
    await app.click(`${dialog}.querySelector(".call-off")`, "Call off");
    await app.waitFor(`${dialog}.querySelector(".call-off-yes")`, "the question");
    report.check("Call off asks first", (await rowOf())?.fee === 8_000_000);
    await app.click(`${dialog}.querySelector(".call-off-yes")`, "Call off");
    await app.waitFor(`!${dialog} && !${line}`, "his row to go", 30000);
    const gone = await lastChange();
    undo.push(gone.id);
    report.check("then he is off the list", (await rowOf()) === undefined && gone.moved?.revised === "calledOff");
  } finally {
    for (const id of undo.reverse()) {
      await app.must("undo_change", { id });
    }
  }
  const left = await app.must("pending_moves");
  report.check("with everything undone the list is as it was", same(left, listed), `${listed.length} → ${left.length} moves`);

  await outOfOrder({ app, report, from, to, other, deal, player, listed, today: connection.gameDate });
  await theGamesOwn({ app, report, listed, clubs: [to, other] });

  // Three players to one club at once, each for half of his value.
  const uids = (await clubPlayers(app, from, 20)).slice(3).map(({ uid }) => uid);
  const how = { arranged: true, day, fee: { kind: "value", percent: 50 } };
  const plan = await app.must("plan_moves", { uids, club: other.uid, how });
  const able = plan.rows.filter((r) => !r.error).slice(0, 3);
  report.check(
    "a plan for several says what each costs, or why he cannot go",
    plan.moveDay === day && plan.rows.length === uids.length && plan.rows.every((r) => (r.error ? !!r.error.code : r.fee > 0)),
    plan.rows.map((r) => `${r.name}: ${r.error?.code ?? r.fee}`).join("; ").slice(0, 300),
  );
  if (able.length < 3) {
    report.skip("transfers three players at once", `only ${able.length} can go`);
    return;
  }
  const done = await app.must("make_moves", { uids: able.map((r) => r.uid), club: other.uid, how });
  await sleep(200);
  const rows = await Promise.all(able.map((r) => rowOf(r.uid)));
  const undone = await app.must("undo_batch", { batch: done.batch });
  report.check(
    "transfers three players at once, each for his fee, as one batch",
    done.applied === 3 && done.failed.length === 0 && rows.every((r, i) => r?.to?.uid === other.uid && r.day === day && r.fee === able[i].fee),
    rows.map((r) => `${r?.name}: ${r?.fee}`).join("; "),
  );
  report.check("one undo takes them all back", undone.undone === 3 && same(await app.must("pending_moves"), listed), JSON.stringify(undone));
}
