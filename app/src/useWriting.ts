// The writes of a dialog that changes the game one control at a time: while one runs, every control waits, until the
// profile behind the dialog has read the game again.

import { useContext, useEffect, useRef, useState, type RefObject } from "react";
import { describeError } from "./format";
import { EditorContext } from "./useProfileEditing";

export interface Writing {
  /** While a write runs, and until `shown` has changed: the controls wait. */
  busy: boolean;
  /** Why the last write was refused, in words. */
  error: string | null;
  /** Runs `change`, and has the lists, the profile and the change log read the game again. */
  write: (change: () => Promise<unknown>) => Promise<void>;
}

/**
 * The writes of `dialog`, which shows `shown` as read from the game. Once it has been read again, focus goes back to the
 * control that had it, or to `closeButton` when that control went with what it changed.
 */
export function useWriting(
  dialog: RefObject<HTMLElement | null>,
  closeButton: RefObject<HTMLButtonElement | null>,
  shown: unknown,
): Writing {
  const { onEdited } = useContext(EditorContext);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const alive = useRef(true);
  // The control that had focus when a write began: it is disabled while the write runs, which takes focus away.
  const focused = useRef<HTMLElement | null>(null);

  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  useEffect(() => {
    setBusy(false);
  }, [shown]);

  useEffect(() => {
    const control = focused.current;
    if (busy || control === null) {
      return;
    }
    focused.current = null;
    (control.isConnected ? control : closeButton.current)?.focus();
  }, [busy, closeButton]);

  const write = async (change: () => Promise<unknown>) => {
    if (busy) {
      return;
    }
    focused.current = dialog.current?.contains(document.activeElement) ? (document.activeElement as HTMLElement) : null;
    setBusy(true);
    setError(null);
    try {
      await change();
      onEdited();
    } catch (e) {
      if (alive.current) {
        setError(describeError(e));
        setBusy(false);
      }
    }
  };

  return { busy, error, write };
}
