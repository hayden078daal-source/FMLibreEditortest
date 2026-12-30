// Whom a set of changes is for, picked in a line: a select for the kind of place, and a box that searches the nations
// or the leagues where it is one of them. The scenarios and a template for many ask for it (see `PackageView`).

import { useEffect, useMemo, useState } from "react";
import { packagePlaces } from "./editing";
import { packageText as text } from "./labels";
import { Picker, type Suggestion } from "./Suggest";
import type { NamedThing, PackagePlaces, Whom } from "./types";

/** The kinds of places there are, by what the select calls them. */
export type PlaceKind = keyof typeof text.places;

/** A place that is picked, or a nation or a league still to be picked (`uid` null). */
export interface Place {
  kind: PlaceKind;
  uid: number | null;
}

/** The nations and leagues there are, read once the dialog is up; null until then. */
export function usePlaces(onError: (error: unknown) => void): PackagePlaces | null {
  const [places, setPlaces] = useState<PackagePlaces | null>(null);
  useEffect(() => {
    let current = true;
    packagePlaces().then(
      (read) => current && setPlaces(read),
      (e) => current && onError(e),
    );
    return () => {
      current = false;
    };
    // Read once: what an error does may be another function each time.
  }, []);
  return places;
}

/** A place of `kind` to start from: the user's own nation or league, where it is one. */
export const placeOf = (kind: PlaceKind, places: PackagePlaces): Place => ({
  kind,
  uid: kind === "nation" ? places.nation : kind === "league" ? places.league : null,
});

/** The nation or the league that is picked, by name. */
export function pickedThing(place: Place, places: PackagePlaces): NamedThing | null {
  const list = place.kind === "nation" ? places.nations : place.kind === "league" ? places.leagues : [];
  const found = list.find((one) => one.uid === place.uid);
  return found ? { uid: found.uid, name: found.name } : null;
}

/** Whom `place` stands for in a package; null while a nation or a league is still to be picked. */
export function whomOf(place: Place, places: PackagePlaces): Whom | null {
  switch (place.kind) {
    case "everyone":
      return {};
    case "myClubs":
      return { myClubs: true };
    case "topDivisions":
      return { division: "top" };
    default: {
      const picked = pickedThing(place, places);
      return picked && (place.kind === "nation" ? { nations: [picked] } : { leagues: [picked] });
    }
  }
}

/** A league or a competition for a `Picker`: under its nation, whose name finds it too. */
export function inNation(uid: number, label: string, nation: string | null): Suggestion {
  return { value: String(uid), label, group: nation ?? undefined, words: nation ?? undefined };
}

interface WhomPickerProps {
  /** The kinds to choose from; with one alone there is no select. */
  kinds: readonly PlaceKind[];
  places: PackagePlaces;
  value: Place;
  onChange: (place: Place) => void;
}

export function WhomPicker({ kinds, places, value, onChange }: WhomPickerProps) {
  const nations = useMemo(
    () => places.nations.map(({ uid, name }): Suggestion => ({ value: String(uid), label: name })),
    [places],
  );
  // The leagues stand under their nations, and are found by them too: many have the same name.
  const leagues = useMemo(
    () => places.leagues.map(({ uid, name, nation }) => inNation(uid, name, nation)),
    [places],
  );
  const named = value.kind === "nation" || value.kind === "league" ? value.kind : null;
  const label = named === "league" ? text.league : text.nation;
  const picker = named !== null && (
    <Picker
      key={named}
      label={label}
      placeholder={text.pick}
      value={value.uid === null ? "" : String(value.uid)}
      options={named === "nation" ? nations : leagues}
      onChange={(uid) => onChange({ kind: named, uid: Number(uid) })}
    />
  );
  return kinds.length > 1 ? (
    <span className="package-choice">
      <label>
        <span>{text.for}</span>
        <select
          name="place"
          value={value.kind}
          onChange={(e) => onChange(placeOf(e.currentTarget.value as PlaceKind, places))}
        >
          {kinds.map((kind) => (
            <option key={kind} value={kind}>
              {text.places[kind]}
            </option>
          ))}
        </select>
      </label>
      {picker}
    </span>
  ) : (
    <span className="package-choice">
      <span>{label}</span>
      {picker}
    </span>
  );
}
