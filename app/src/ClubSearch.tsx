// A search for a club: a box that lists the best clubs by reputation until something is typed, then the best matches
// of it (see `RowSearch`). The Transfer dialog has a search of its own, which keeps to the clubs a player can move to;
// this one lists them all, or the men's or the women's clubs, and can leave one out.

import { useCallback } from "react";
import { call } from "./api";
import { clubListText, moveText } from "./labels";
import { ClubLine } from "./MoveDialog";
import { ReputationMeter } from "./ProfileParts";
import { RESULT_LIMIT, RowSearch } from "./RowSearch";
import type { ClubPage, ClubSummary } from "./types";

interface ClubSearchProps {
  /** The box's name for assistive technology. */
  label: string;
  onPick: (club: ClubSummary) => void;
  /** Escape in the box. */
  onCancel: () => void;
  /** Only women's clubs (true) or only men's clubs (false); all of them when left out. */
  women?: boolean;
  /** A club the search leaves out, such as the one the dialog is about. */
  except?: number;
}

const WORDS = {
  results: moveText.resultsLabel,
  searching: moveText.searching,
  failed: moveText.searchFailed,
  empty: (query: string) => clubListText.empty(query, false),
};

/** `page` without the club `except`, and no longer than the list: the search asks for one more to make up for it. */
function without(page: ClubPage, except: number | undefined): ClubPage {
  if (except === undefined) {
    return page;
  }
  const rows = page.rows.filter((row) => row.uid !== except);
  return { ...page, rows: rows.slice(0, RESULT_LIMIT), total: page.total - (page.rows.length - rows.length) };
}

export function ClubSearch({ label, onPick, onCancel, women, except }: ClubSearchProps) {
  const ask = useCallback(
    async (query: string) => {
      const limit = RESULT_LIMIT + (except === undefined ? 0 : 1);
      const page = await call<ClubPage>("search_clubs", { query, limit, filter: women === undefined ? {} : { women } });
      return without(page, except);
    },
    [women, except],
  );
  return (
    <RowSearch
      label={label}
      placeholder={clubListText.search}
      ask={ask}
      keyOf={(club) => club.uid}
      words={WORDS}
      onPick={onPick}
      onCancel={onCancel}
    >
      {(club) => (
        <>
          <ClubLine uid={club.uid} name={club.name} women={club.women} />
          <ReputationMeter value={club.reputation} />
        </>
      )}
    </RowSearch>
  );
}
