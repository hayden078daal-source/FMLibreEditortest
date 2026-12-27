// A search that is always open: a box with its best matches in a list under it, for a club (`ClubSearch`) or a person
// (`PersonSearch`). It lists the first ones there are until something is typed. The arrows move through the list, Enter
// or a click picks a row, and Escape gives up. Focus stays in the box.

import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { describeError } from "./format";
import { moveText } from "./labels";

/** How many rows the list shows. */
export const RESULT_LIMIT = 8;

/** How long the search waits after the last key, so that a burst of keys asks the game once. */
const SEARCH_DELAY = 150;

/** The best matches of a text, and how many there are in all. */
export interface Matches<T> {
  rows: T[];
  total: number;
}

/** What the search answered for the text it was asked with: the matches, or why it failed. */
type Found<T> = { query: string; page: Matches<T> } | { query: string; error: string };

interface RowSearchProps<T> {
  /** The box's name for assistive technology. */
  label: string;
  placeholder: string;
  /** The matches of a text. It is asked again when this changes, so keep it the same between draws. */
  ask: (query: string) => Promise<Matches<T>>;
  keyOf: (row: T) => string | number;
  children: (row: T) => ReactNode;
  /** The words for its list, while it looks, for a search that failed and for one with no match. */
  words: {
    results: string;
    searching: string;
    failed: (reason: string) => string;
    empty: (query: string) => string;
  };
  onPick: (row: T) => void;
  /** Escape in the box. */
  onCancel: () => void;
}

export function RowSearch<T>({ label, placeholder, ask, keyOf, children, words, onPick, onCancel }: RowSearchProps<T>) {
  const base = useId();
  const id = (part: string) => `${base}-${part}`;
  const box = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const results = useRef<HTMLUListElement>(null);
  const keyboardMoved = useRef(false);
  const [query, setQuery] = useState("");
  const [found, setFound] = useState<Found<T> | null>(null);
  const [active, setActive] = useState(0);

  useEffect(() => {
    input.current?.focus();
    // The whole list in view, where it opens at the foot of a dialog that scrolls.
    box.current?.scrollIntoView?.({ block: "nearest" });
  }, []);

  // The rows are asked for a moment after the last key; an answer that comes after the text changed is dropped.
  useEffect(() => {
    let cancelled = false;
    const answer = (next: Found<T>) => {
      if (!cancelled) {
        setFound(next);
        setActive(0);
      }
    };
    const timer = setTimeout(
      () => {
        ask(query).then(
          (page) => answer({ query, page }),
          (e) => answer({ query, error: describeError(e) }),
        );
      },
      // The first look, at the best there are, needs no wait.
      query === "" ? 0 : SEARCH_DELAY,
    );
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [query, ask]);

  useEffect(() => {
    if (keyboardMoved.current) {
      keyboardMoved.current = false;
      results.current?.children[active]?.scrollIntoView?.({ block: "nearest" });
    }
  }, [active]);

  const rows = found !== null && "page" in found ? found.page.rows : [];
  const settled = found !== null && found.query === query;
  const note =
    found === null
      ? words.searching
      : !settled
        ? ""
        : "error" in found
          ? words.failed(found.error)
          : found.page.rows.length === 0
            ? words.empty(query)
            : found.page.total > found.page.rows.length
              ? moveText.more(found.page.total - found.page.rows.length)
              : "";
  const noteIsError = found !== null && settled && "error" in found;

  const keyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.nativeEvent.isComposing) {
      return;
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      // The arrows move through the rows, not the caret.
      event.preventDefault();
      if (rows.length > 0) {
        const step = event.key === "ArrowDown" ? 1 : -1;
        keyboardMoved.current = true;
        setActive((index) => (index + step + rows.length) % rows.length);
      }
    } else if (event.key === "Enter") {
      event.preventDefault();
      const row = rows[active];
      if (settled && row) {
        onPick(row);
      }
    } else if (event.key === "Escape") {
      // Only the search goes: the dialog around it stays.
      event.preventDefault();
      event.stopPropagation();
      onCancel();
    }
  };

  return (
    <div ref={box} className="club-search">
      <label className="search move-search">
        <svg viewBox="0 0 20 20" aria-hidden="true">
          <circle cx="8.5" cy="8.5" r="5.5" />
          <path d="m13 13 4.5 4.5" />
        </svg>
        <input
          ref={input}
          role="combobox"
          aria-label={label}
          aria-autocomplete="list"
          aria-expanded={rows.length > 0}
          aria-controls={id("rows")}
          aria-activedescendant={rows.length > 0 ? id(`row-${active}`) : undefined}
          value={query}
          placeholder={placeholder}
          spellCheck={false}
          autoComplete="off"
          // Escape gives up the search, not the dialog around it (see `useModal`).
          data-takes-escape=""
          onChange={(e) => setQuery(e.currentTarget.value)}
          onKeyDown={keyDown}
        />
      </label>
      {/* The box keeps the room of a full list, so that the dialog does not jump as results come and go. */}
      <div className="move-results-box" aria-busy={!settled || undefined}>
        <ul ref={results} id={id("rows")} className="move-results" role="listbox" aria-label={words.results}>
          {rows.map((row, index) => (
            <li
              key={keyOf(row)}
              id={id(`row-${index}`)}
              className={index === active ? "move-option active" : "move-option"}
              role="option"
              aria-selected={index === active}
              // Focus stays in the search box: a click only picks.
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => onPick(row)}
            >
              {children(row)}
            </li>
          ))}
        </ul>
        <p className={noteIsError ? "move-results-note error" : "move-results-note"} role="status">
          {note}
        </p>
      </div>
    </div>
  );
}
