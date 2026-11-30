import { useCallback, useEffect, useRef, useState } from "react";
import { bridge, errorMessage } from "../../bridge";
import {
  INITIAL_CLIPBOARD_LIST,
  type ClipboardList,
  type ClipboardListState,
} from "./clipboardListState";

export { isClipboardFresh } from "./clipboardListState";

/**
 * Lists clipboard history whenever `query` changes or `reload` is called.
 * An answer that arrives after a newer request was sent is dropped, so the
 * rows never belong to text the user has typed past.
 */
export function useClipboardList(query: string): ClipboardList {
  const [state, setState] = useState<ClipboardListState>(
    INITIAL_CLIPBOARD_LIST,
  );
  const [revision, setRevision] = useState(0);
  const latest = useRef(0);

  useEffect(() => {
    latest.current += 1;
    const request = latest.current;
    bridge
      .listClipboard(query)
      .then((page) => {
        if (request !== latest.current) return;
        setState({
          items: page.items,
          answered: query,
          answeredRevision: revision,
          recording: page.recording,
          pasteAllowed: page.pasteAllowed,
          error: null,
        });
      })
      .catch((error: unknown) => {
        console.error("Listing clipboard history failed", error);
        if (request !== latest.current) return;
        setState((previous) => ({
          ...previous,
          items: [],
          answered: query,
          answeredRevision: revision,
          error: errorMessage(error),
        }));
      });
  }, [query, revision]);

  const reload = useCallback(() => setRevision((value) => value + 1), []);
  return { state, revision, reload };
}
