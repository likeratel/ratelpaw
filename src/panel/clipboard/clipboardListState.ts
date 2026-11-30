import type { ClipboardItem } from "../../bridge/types";

export interface ClipboardListState {
  readonly items: readonly ClipboardItem[];
  /** The query `items` answer; null before the first answer. */
  readonly answered: string | null;
  /** The reload `items` answer (see `useClipboardList`'s `revision`). */
  readonly answeredRevision: number;
  readonly recording: boolean;
  readonly pasteAllowed: boolean;
  readonly error: string | null;
}

export const INITIAL_CLIPBOARD_LIST: ClipboardListState = {
  items: [],
  answered: null,
  answeredRevision: 0,
  recording: true,
  pasteAllowed: true,
  error: null,
};

/**
 * Whether the rows on screen answer exactly `query` as of the latest reload
 * (`revision`), so they may be acted on. Rows from before a reload (after a
 * paste, delete or clear) may be gone or in another order.
 */
export function isClipboardFresh(
  state: ClipboardListState,
  query: string,
  revision: number,
): boolean {
  return (
    state.error === null &&
    state.answered === query &&
    state.answeredRevision === revision
  );
}

export interface ClipboardList {
  readonly state: ClipboardListState;
  /** Counts reloads; compare with `state.answeredRevision`. */
  readonly revision: number;
  readonly reload: () => void;
}
