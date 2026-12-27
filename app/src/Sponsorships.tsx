// A club's sponsorship deals, in its Finances tab (#114): each deal by the name the game's Sponsorship screen gives its
// kind, what it pays per season and in all, its term, and the change a relegation (or a promotion) brings. The editor
// reads them from the game each time the finances show, a few pointers and no scan; the deals that have ended, which
// the game's screen leaves out, are listed last and marked. The dialog changes a deal, ends it or adds one.

import { useEffect, useId, useState } from "react";
import { call } from "./api";
import { changeClubRecord, endOfSeason, MOST_PER_SEASON, NEW_DEALS, yearsBetween } from "./clubRecords";
import { dealName, inLine, seasonAmount } from "./clubRecordText";
import { toShown } from "./currency";
import { isoFromNumber, numberFromDate } from "./editing";
import { describeError, formatDateRange, formatMoney } from "./format";
import { clubRecordText, sponsorshipsText as text } from "./labels";
import { GroupTitle } from "./ProfileParts";
import {
  CodeSelect,
  DayInput,
  dayIn,
  MoneyInput,
  poundsIn,
  RecordDialog,
  RecordGroup,
  RecordRow,
  standing,
  Term,
  useOpenRecord,
  useToday,
  type ClubRef,
} from "./RecordDialog";
import type { ClubSponsorships, Sponsorship } from "./types";

type Read = { view: ClubSponsorships } | { error: string };

/** The deals of the club `club`, read when its finances are shown and when the data is read again. */
export function SponsorshipsGroup({ club, version }: { club: ClubRef; version: number }) {
  const [read, setRead] = useState<Read | null>(null);
  const [open, setOpen] = useOpenRecord<Sponsorship>();

  useEffect(() => {
    let alive = true;
    call<ClubSponsorships>("club_sponsorships", { club: club.uid }).then(
      (view) => alive && setRead({ view }),
      (e) => alive && setRead({ error: describeError(e) }),
    );
    return () => {
      alive = false;
    };
  }, [club.uid, version]);

  const view = read && "view" in read ? read.view : null;
  if (view === null || view.unavailable) {
    return (
      <section className="profile-group sponsorships" aria-busy={read === null}>
        <GroupTitle>{text.title}</GroupTitle>
        {read !== null && "error" in read ? (
          <p className="note invalid" role="alert">
            {read.error}
          </p>
        ) : (
          <p className="note">
            {view === null
              ? text.reading
              : view.unavailable === "unreadable"
                ? text.unavailableUnreadable
                : text.unavailableBuild}
          </p>
        )}
      </section>
    );
  }
  // The deals the game's screen lists first, as they stand in the game; the ended ones after them.
  const deals = [...view.deals.filter((deal) => !deal.ended), ...view.deals.filter((deal) => deal.ended)];
  return (
    <>
      <RecordGroup
        className="sponsorships"
        title={text.title}
        note={text.note}
        none={text.none}
        add={clubRecordText.deals.add}
        onAdd={() => setOpen(null)}
      >
        {deals.map((deal) => (
          <RecordRow
            key={deal.id}
            name={
              <>
                <span data-tip={deal.name === null ? text.unnamedTitle : undefined}>
                  {dealName(deal.kind, deal.name)}
                </span>
                {deal.ended && (
                  <span className="sponsor-ended" data-tip={text.endedTitle}>
                    {text.ended}
                  </span>
                )}
              </>
            }
            value={clubRecordText.perSeason(formatMoney(seasonAmount(deal)))}
            detail={detailOf(deal)}
            over={deal.ended === true}
            onOpen={() => setOpen(deal)}
          />
        ))}
      </RecordGroup>
      {open !== undefined && <DealDialog club={club} deal={open} onClose={() => setOpen(undefined)} />}
    </>
  );
}

/** What a deal is worth in all, its term, and what its percentage does. */
function detailOf(deal: Sponsorship): string {
  return inLine(
    text.inAll(formatMoney(deal.total)),
    formatDateRange(deal.start, deal.end),
    deal.percent > 0 && (deal.rises ? text.rises(deal.percent) : text.falls(deal.percent)),
  );
}

/** The earliest day a deal can start. */
const FIRST_DAY = 20000101;

function DealDialog({ club, deal, onClose }: { club: ClubRef; deal: Sponsorship | null; onClose: () => void }) {
  const base = useId();
  const id = (part: string) => `${base}-${part}`;
  const today = useToday();
  const was =
    deal === null
      ? null
      : {
          kind: deal.kind,
          perSeason: seasonAmount(deal),
          start: deal.start && numberFromDate(deal.start),
          end: deal.end && numberFromDate(deal.end),
        };
  const [typed, setTyped] = useState({
    kind: was?.kind ?? NEW_DEALS[0],
    perSeason: was === null ? "" : String(toShown(was.perSeason)),
    start: isoFromNumber(was === null ? today : (was.start ?? 0)),
    end: isoFromNumber(was === null ? endOfSeason(today, 3) : (was.end ?? 0)),
  });
  const type = (change: Partial<typeof typed>) => setTyped((before) => ({ ...before, ...change }));

  const perSeason = poundsIn(typed.perSeason, was?.perSeason ?? null, MOST_PER_SEASON);
  const start = dayIn(typed.start, FIRST_DAY);
  const end = dayIn(typed.end, (start ?? FIRST_DAY) + 1);
  const terms =
    perSeason === null || start === null || end === null ? null : { kind: typed.kind, perSeason, start, end };
  const ready =
    terms !== null &&
    (was === null
      ? terms.perSeason > 0
      : terms.kind !== was.kind ||
        terms.perSeason !== was.perSeason ||
        terms.start !== was.start ||
        terms.end !== was.end);
  const years = terms === null ? 0 : yearsBetween(terms.start, terms.end);
  return (
    <RecordDialog
      title={deal === null ? clubRecordText.deals.addTitle : clubRecordText.deals.changeTitle}
      about={club.name}
      ready={ready}
      onSave={() => changeClubRecord(club.uid, { list: "deals", id: deal?.id ?? null, terms })}
      onRemove={
        deal === null ? undefined : () => changeClubRecord(club.uid, { list: "deals", id: deal.id, terms: null })
      }
      onClose={onClose}
      foot={
        terms !== null &&
        terms.perSeason > 0 &&
        inLine(text.years(years), text.inAll(formatMoney(terms.perSeason * years)))
      }
    >
      <Term id={id("kind")} label={clubRecordText.kind}>
        <CodeSelect
          id={id("kind")}
          value={typed.kind}
          was={was?.kind ?? null}
          codes={was === null || NEW_DEALS.includes(was.kind) ? NEW_DEALS : [was.kind, ...NEW_DEALS]}
          name={(code) => dealName(code, code === deal?.kind ? deal.name : null)}
          onChange={(kind) => type({ kind })}
        />
      </Term>
      <div className="move-terms">
        <Term id={id("amount")} label={text.perSeason}>
          <MoneyInput
            id={id("amount")}
            value={typed.perSeason}
            verdict={standing(typed.perSeason, perSeason, was?.perSeason ?? null)}
            onChange={(perSeason) => type({ perSeason })}
          />
        </Term>
        <Term id={id("start")} label={clubRecordText.start}>
          <DayInput
            id={id("start")}
            value={typed.start}
            first={FIRST_DAY}
            verdict={standing(typed.start, start, was?.start ?? null)}
            onChange={(start) => type({ start })}
          />
        </Term>
        <Term id={id("end")} label={clubRecordText.end}>
          <DayInput
            id={id("end")}
            value={typed.end}
            first={start ?? FIRST_DAY}
            verdict={standing(typed.end, end, was?.end ?? null)}
            onChange={(end) => type({ end })}
          />
        </Term>
      </div>
    </RecordDialog>
  );
}
