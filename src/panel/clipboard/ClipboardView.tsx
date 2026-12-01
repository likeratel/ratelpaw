import { ArrowLeft, Pause, Play } from "lucide-react";
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type ChangeEvent,
  type CompositionEvent,
  type KeyboardEvent,
} from "react";
import {
  bridge,
  errorMessage,
  MAX_QUERY_LENGTH,
  type ClipboardItem,
  type Platform,
} from "../../bridge";
import { t, type MessageKey } from "../../i18n";
import {
  IDLE_COMPOSITION,
  isDuplicateEnter,
  isHangul,
  moveSelection,
  type CompositionState,
} from "../keys";
import { EmptyState } from "../EmptyState";
import { KeyHint } from "../KeyHint";
import { ClipboardItems, ClipboardPreview } from "./ClipboardItems";
import { clipboardKeyAction, clipboardKeyLabels } from "./clipboardKeys";
import { isClipboardFresh, useClipboardList } from "./useClipboardList";

const LISTBOX_ID = "clipboard-items";
const CONFIRM_TITLE_ID = "clipboard-confirm-title";
const IME_PROCESS_KEY_CODE = 229;
/** Relative times ("3 minutes ago") are refreshed this often. */
const CLOCK_TICK_MS = 30_000;
/**
 * Opened by the launcher's Enter: keys this soon after are the same Enter
 * pressed twice, not a choice made in a list the user has not seen yet.
 */
export const ENTRY_KEY_GUARD_MS = 400;

type ItemAction = "paste" | "copy" | "delete";

/** What the footer shows instead of the key hints. */
export type Notice =
  | { readonly kind: "error"; readonly text: string }
  /** Copied, but pasting needs the Accessibility permission. */
  | { readonly kind: "needsPermission" }
  /** Copied, but no app was in front to paste into. */
  | { readonly kind: "noTarget" }
  /** A paste failed while the panel was closed (`focusLost`). */
  | { readonly kind: "missedPaste" }
  /** A window command needs the Accessibility permission. */
  | { readonly kind: "windowNeedsPermission" };

/** A notice as plain text, for the launcher's footer. */
export function noticeText(notice: Notice, platform: Platform): string {
  const keys = clipboardKeyLabels(platform);
  switch (notice.kind) {
    case "error":
      return notice.text;
    case "needsPermission":
      return t("clipboard.copiedNeedsPermission", { keys: keys.paste });
    case "noTarget":
      return t("clipboard.copiedNoTarget", { keys: keys.paste });
    case "missedPaste":
      return t("clipboard.pasteMissed", { keys: keys.paste });
    case "windowNeedsPermission":
      return t("panel.windowNeedsPermission");
  }
}

/** A notice for this view from outside it; `id` tells repeats apart. */
export interface IncomingNotice {
  readonly id: number;
  readonly notice: Notice;
}

/** An action asked for while the rows on screen answer an older query. */
interface QueuedAction {
  readonly action: ItemAction;
  readonly query: string;
}

const FAILURES: Readonly<Record<ItemAction, MessageKey>> = {
  paste: "clipboard.pasteFailed",
  copy: "clipboard.copyFailed",
  delete: "clipboard.deleteFailed",
};

function failure(summary: MessageKey, error: unknown): Notice {
  return {
    kind: "error",
    text: t("common.errorWithDetail", {
      summary: t(summary),
      detail: errorMessage(error),
    }),
  };
}

function useNow(): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), CLOCK_TICK_MS);
    return () => window.clearInterval(timer);
  }, []);
  return now;
}

interface ClipboardViewProps {
  readonly platform: Platform;
  /** Back to the launcher (Esc, or ⌫ on an empty input). */
  readonly onBack: () => void;
  /** Opened from the launcher, whose keys may still be coming in. */
  readonly guardEntryKeys: boolean;
  /** A notice the panel passes on (an earlier session's paste result). */
  readonly incoming: IncomingNotice | null;
  /**
   * A paste answer arrived after this view's session ended (the panel was
   * reopened or the mode changed meanwhile), or said the panel stayed
   * closed (`focusLost`): the panel shows it instead.
   */
  readonly onLateNotice: (notice: Notice) => void;
}

/**
 * Clipboard history in the panel: search, a list with a preview of the
 * selected item, and paste (⏎), copy, delete and clear all.
 */
export function ClipboardView({
  platform,
  onBack,
  guardEntryKeys,
  incoming,
  onLateNotice,
}: ClipboardViewProps) {
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(0);
  const [notice, setNotice] = useState<Notice | null>(null);
  /** False once this view's session has ended (it unmounted). */
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);
  useEffect(() => {
    if (incoming !== null) setNotice(incoming.notice);
  }, [incoming]);
  const [confirming, setConfirming] = useState(false);
  const { state: list, revision, reload } = useClipboardList(query);
  const [openedAt] = useState(() => performance.now());
  const now = useNow();
  const inputRef = useRef<HTMLInputElement>(null);
  const composition = useRef<CompositionState>(IDLE_COMPOSITION);
  const pastePending = useRef(false);
  const compositionPasteAt = useRef<number | null>(null);
  const queued = useRef<QueuedAction | null>(null);
  const busy = useRef(false);
  const keys = clipboardKeyLabels(platform);

  const items = list.items;
  const fresh = isClipboardFresh(list, query, revision);
  const current = Math.min(selected, Math.max(items.length - 1, 0));
  const selectedItem: ClipboardItem | undefined = items[current];

  const focusInput = useCallback(() => inputRef.current?.focus(), []);

  useEffect(() => {
    if (confirming) return;
    focusInput();
    window.addEventListener("focus", focusInput);
    return () => window.removeEventListener("focus", focusInput);
  }, [confirming, focusInput]);

  /** Shown here while this session lasts, else by the panel. */
  const show = useCallback(
    (shown: Notice) => {
      if (live.current) setNotice(shown);
      else onLateNotice(shown);
    },
    [onLateNotice],
  );

  const act = useCallback(
    async (action: ItemAction, item: ClipboardItem | undefined) => {
      if (!item || busy.current) return;
      busy.current = true;
      setNotice(null);
      try {
        if (action === "paste") {
          const outcome = await bridge.pasteClip(item.id);
          if (outcome.reason === "focusLost")
            onLateNotice({ kind: "missedPaste" });
          else if (!outcome.pasted)
            show({
              kind:
                outcome.reason === "accessibility"
                  ? "needsPermission"
                  : "noTarget",
            });
          // The item moved to the top.
          reload();
        } else if (action === "copy") {
          await bridge.copyClip(item.id);
        } else {
          await bridge.deleteClip(item.id);
          reload();
        }
      } catch (error) {
        console.error(`Clipboard ${action} failed`, error);
        show(failure(FAILURES[action], error));
        // The item may be gone (deleted or expired): show what is left.
        reload();
      } finally {
        busy.current = false;
      }
    },
    [reload, onLateNotice, show],
  );

  /**
   * Acts on the selected row now, or once the rows answer this query.
   * Opened from the launcher, keys pressed before the first rows arrived or
   * right after the launcher's Enter are dropped: they are that Enter
   * pressed twice, and the user has not seen the rows. Opened by the
   * shortcut, keys typed ahead wait for the first rows. Nothing waits on a
   * list that failed.
   */
  const request = (action: ItemAction, fromKey = false) => {
    if (list.answered === null) {
      queued.current = fromKey && !guardEntryKeys ? { action, query } : null;
      return;
    }
    if (
      fromKey &&
      guardEntryKeys &&
      performance.now() - openedAt < ENTRY_KEY_GUARD_MS
    )
      return;
    if (!fresh) {
      queued.current = list.error === null ? { action, query } : null;
      return;
    }
    queued.current = null;
    void act(action, selectedItem);
  };
  const latestRequest = useRef(request);
  useEffect(() => {
    latestRequest.current = request;
  });

  useEffect(() => {
    const waiting = queued.current;
    if (waiting === null) return;
    if (waiting.query !== query || list.error !== null) {
      queued.current = null;
      return;
    }
    if (!isClipboardFresh(list, query, revision)) return;
    queued.current = null;
    void act(waiting.action, list.items[current]);
  }, [list, query, revision, current, act]);

  const toggleRecording = async () => {
    setNotice(null);
    try {
      await bridge.setClipboardRecording(!list.recording);
      reload();
    } catch (error) {
      console.error("Changing clipboard recording failed", error);
      setNotice(failure("clipboard.recordingFailed", error));
    }
  };

  const requestPermission = async () => {
    try {
      await bridge.requestPastePermission();
    } catch (error) {
      console.error("Requesting the Accessibility permission failed", error);
      setNotice(failure("clipboard.permissionFailed", error));
    }
  };

  const clearAll = async () => {
    try {
      await bridge.clearClipboard();
      setNotice(null);
      setSelected(0);
    } catch (error) {
      console.error("Clearing clipboard history failed", error);
      setNotice(failure("clipboard.clearFailed", error));
    } finally {
      setConfirming(false);
      reload();
    }
  };

  const askToClear = () => {
    if (items.length === 0 && query === "") return;
    setNotice(null);
    setConfirming(true);
  };

  const cancelClear = () => {
    setConfirming(false);
    focusInput();
  };

  const onChange = (event: ChangeEvent<HTMLInputElement>) => {
    const value = event.target.value;
    if (value !== query) queued.current = null;
    setQuery(value);
    setSelected(0);
    setNotice(null);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    const native = event.nativeEvent;
    const action = clipboardKeyAction(
      {
        code: event.code,
        metaKey: event.metaKey,
        ctrlKey: event.ctrlKey,
        altKey: event.altKey,
        shiftKey: event.shiftKey,
        composing:
          native.isComposing || native.keyCode === IME_PROCESS_KEY_CODE,
        repeat: native.repeat,
      },
      composition.current,
      platform,
      query === "",
    );
    if (action === null) return;
    event.preventDefault();
    switch (action.type) {
      case "move":
        setSelected(moveSelection(current, action.delta, items.length));
        return;
      case "paste":
        if (pastePending.current) return;
        if (isDuplicateEnter(performance.now(), compositionPasteAt.current)) {
          compositionPasteAt.current = null;
          return;
        }
        compositionPasteAt.current = null;
        request("paste", true);
        return;
      case "pasteAfterComposition":
        pastePending.current = true;
        compositionPasteAt.current = performance.now();
        return;
      case "copy":
        request("copy", true);
        return;
      case "delete":
        request("delete", true);
        return;
      case "clearAll":
        askToClear();
        return;
      case "back":
        onBack();
        return;
    }
  };

  const onCompositionStart = () => {
    pastePending.current = false;
    compositionPasteAt.current = null;
    composition.current = { active: true, hangul: false };
  };

  const onCompositionUpdate = (event: CompositionEvent<HTMLInputElement>) => {
    composition.current = { active: true, hangul: isHangul(event.data) };
  };

  const onCompositionEnd = (event: CompositionEvent<HTMLInputElement>) => {
    composition.current = {
      active: false,
      hangul: composition.current.hangul || isHangul(event.data),
    };
    if (!pastePending.current) return;
    pastePending.current = false;
    // Let the committed text reach the query first.
    window.setTimeout(() => latestRequest.current("paste", true), 0);
  };

  const onBlur = () => {
    pastePending.current = false;
    compositionPasteAt.current = null;
    composition.current = IDLE_COMPOSITION;
  };

  const activeId = selectedItem ? `${LISTBOX_ID}-${current}` : undefined;
  const emptyMessage = list.error
    ? null
    : list.answered === null
      ? t("clipboard.loading")
      : query === ""
        ? t("clipboard.empty")
        : t("clipboard.noMatches");

  return (
    <main
      className="panel"
      data-platform={platform}
      aria-label={t("clipboard.label")}
    >
      <div className="panel-search">
        <button
          type="button"
          className="clipboard-icon-button"
          aria-label={t("clipboard.back")}
          title={t("clipboard.back")}
          onMouseDown={(event) => event.preventDefault()}
          onClick={onBack}
        >
          <ArrowLeft size={18} aria-hidden />
        </button>
        <input
          ref={inputRef}
          className="panel-input"
          type="text"
          role="combobox"
          aria-label={t("clipboard.search")}
          aria-expanded={items.length > 0}
          aria-controls={LISTBOX_ID}
          aria-activedescendant={activeId}
          aria-autocomplete="list"
          placeholder={t("clipboard.placeholder")}
          autoComplete="off"
          autoCorrect="off"
          autoCapitalize="off"
          spellCheck={false}
          maxLength={MAX_QUERY_LENGTH}
          value={query}
          onChange={onChange}
          onKeyDown={onKeyDown}
          onBlur={onBlur}
          onCompositionStart={onCompositionStart}
          onCompositionUpdate={onCompositionUpdate}
          onCompositionEnd={onCompositionEnd}
        />
        <button
          type="button"
          className="clipboard-recording"
          aria-pressed={!list.recording}
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => void toggleRecording()}
        >
          {list.recording ? (
            <Pause size={14} aria-hidden />
          ) : (
            <Play size={14} aria-hidden />
          )}
          {list.recording ? t("clipboard.pause") : t("clipboard.resume")}
        </button>
      </div>
      {!list.recording && (
        <p className="clipboard-banner" role="status">
          {t("clipboard.paused")}
        </p>
      )}
      {list.error ? (
        <div className="panel-message is-error" role="alert">
          {t("common.errorWithDetail", {
            summary: t("clipboard.loadFailed"),
            detail: list.error,
          })}
        </div>
      ) : items.length === 0 ? (
        list.answered === null ? (
          <div className="panel-message" role="status">
            {emptyMessage}
          </div>
        ) : (
          <EmptyState role="status">{emptyMessage}</EmptyState>
        )
      ) : (
        <div className="clipboard-body">
          <ClipboardItems
            id={LISTBOX_ID}
            items={items}
            selected={current}
            now={now}
            onHover={setSelected}
            onPick={(index) => {
              setSelected(index);
              void act("paste", items[index]);
            }}
          />
          {selectedItem && (
            <div className="clipboard-side">
              <ClipboardPreview item={selectedItem} now={now} />
              <div
                className="clipboard-actions"
                role="group"
                aria-label={t("clipboard.actions")}
              >
                {(
                  [
                    ["paste", "clipboard.action.paste"],
                    ["copy", "clipboard.action.copy"],
                    ["delete", "clipboard.action.delete"],
                  ] as const
                ).map(([action, label]) => (
                  <button
                    key={action}
                    type="button"
                    onMouseDown={(event) => event.preventDefault()}
                    onClick={() => request(action)}
                  >
                    {t(label)}
                  </button>
                ))}
                <button
                  type="button"
                  className="is-danger"
                  onMouseDown={(event) => event.preventDefault()}
                  onClick={askToClear}
                >
                  {t("clipboard.action.clearAll")}
                </button>
              </div>
            </div>
          )}
        </div>
      )}
      <footer className="panel-footer">
        {confirming ? (
          <div
            className="clipboard-confirm"
            role="alertdialog"
            aria-labelledby={CONFIRM_TITLE_ID}
            onKeyDown={(event) => {
              if (event.code === "Escape") {
                event.preventDefault();
                cancelClear();
              }
            }}
          >
            <p id={CONFIRM_TITLE_ID}>{t("clipboard.confirmClear")}</p>
            <button type="button" autoFocus onClick={cancelClear}>
              {t("clipboard.cancel")}
            </button>
            <button
              type="button"
              className="is-danger"
              onClick={() => void clearAll()}
            >
              {t("clipboard.confirmClearAction")}
            </button>
          </div>
        ) : notice?.kind === "error" ? (
          <p className="panel-error" role="alert">
            {notice.text}
          </p>
        ) : notice?.kind === "needsPermission" ? (
          <div className="clipboard-notice" role="alert">
            <p>{t("clipboard.copiedNeedsPermission", { keys: keys.paste })}</p>
            <button type="button" onClick={() => void requestPermission()}>
              {t("clipboard.openAccessibility")}
            </button>
          </div>
        ) : notice?.kind === "windowNeedsPermission" ? (
          <div className="clipboard-notice" role="alert">
            <p>{t("panel.windowNeedsPermission")}</p>
            <button type="button" onClick={() => void requestPermission()}>
              {t("clipboard.openAccessibility")}
            </button>
          </div>
        ) : notice?.kind === "noTarget" ? (
          <p className="clipboard-notice" role="alert">
            {t("clipboard.copiedNoTarget", { keys: keys.paste })}
          </p>
        ) : notice?.kind === "missedPaste" ? (
          <p className="clipboard-notice" role="alert">
            {t("clipboard.pasteMissed", { keys: keys.paste })}
          </p>
        ) : (
          <div className="clipboard-hints">
            <p className="panel-hints">
              <KeyHint
                keys={["↵"]}
                label={
                  list.pasteAllowed
                    ? t("clipboard.hint.paste")
                    : t("clipboard.hint.copy")
                }
              />{" "}
              <KeyHint keys={[keys.copy]} label={t("clipboard.hint.copy")} />{" "}
              <KeyHint
                keys={[keys.delete]}
                label={t("clipboard.hint.delete")}
              />{" "}
              <KeyHint
                keys={[keys.clearAll]}
                label={t("clipboard.hint.clear")}
              />{" "}
              <KeyHint keys={["esc"]} label={t("clipboard.hint.back")} />
            </p>
            {!list.pasteAllowed && (
              <p className="clipboard-permission">
                {t("clipboard.pasteNeedsPermission")}{" "}
                <button
                  type="button"
                  className="link-button"
                  onMouseDown={(event) => event.preventDefault()}
                  onClick={() => void requestPermission()}
                >
                  {t("clipboard.openAccessibility")}
                </button>
              </p>
            )}
          </div>
        )}
      </footer>
    </main>
  );
}
