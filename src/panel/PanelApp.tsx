import { Search } from "lucide-react";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ChangeEvent,
  type CompositionEvent,
  type KeyboardEvent,
} from "react";
import {
  ACCESSIBILITY_REQUIRED_CODE,
  bridge,
  errorCode,
  errorMessage,
  MAX_ARGUMENT_LENGTH,
  MAX_QUERY_LENGTH,
  SCRIPT_MISSED_CODE,
  WINDOW_MISSED_CODE,
  type IpcError,
  type Listener,
  type PanelMode,
  type PanelModePayload,
  type Platform,
  type ScriptOutput,
  type SearchResult,
} from "../bridge";
import { t } from "../i18n";
import { useBridgeEvent } from "../shared/useBridgeEvent";
import {
  IDLE_COMPOSITION,
  isDuplicateEnter,
  isHangul,
  isEarlyOutputEnter,
  moveSelection,
  panelHandlesTab,
  panelKeyAction,
  revealKeyLabel,
  targetIndex,
  type CompositionState,
  type PanelKeyAction,
  type RunMode,
  type RunTarget,
} from "./keys";
import {
  ClipboardView,
  noticeText,
  type IncomingNotice,
  type Notice,
} from "./clipboard/ClipboardView";
import { ResultList } from "./ResultList";
import { ScriptOutputView } from "./ScriptOutputView";
import {
  decideQueuedRun,
  mustQueue,
  QUEUED_RUN_MAX_CHECKS,
  QUEUED_RUN_MAX_WAIT_MS,
  QUEUED_RUN_RETRY_MS,
  retainedSelection,
  type PendingRequest,
} from "./searchState";
import { isFresh, useSearch } from "./useSearch";

const LISTBOX_ID = "panel-results";

/** A run request and the query whose rows it is meant for. */
interface QueuedRun extends PendingRequest {
  readonly target: RunTarget;
  readonly mode: RunMode;
}
/** keyCode the browser reports for a key the IME is handling. */
const IME_PROCESS_KEY_CODE = 229;

/**
 * A request to switch to the mode the panel entered this recently is the
 * same request twice (the launcher's Enter pressed twice), not a request to
 * close the panel.
 */
const SAME_MODE_HIDE_GUARD_MS = 500;

/** What the launcher's footer shows instead of the key hints. */
interface LauncherNotice {
  readonly text: string;
  /** A window command needs the Accessibility permission (macOS). */
  readonly offerAccessibility: boolean;
  /** Not a failure (output copied). */
  readonly info?: boolean;
}

function errorNotice(text: string): LauncherNotice {
  return { text, offerAccessibility: false };
}

const ACCESSIBILITY_NOTICE_KEY = "panel.windowNeedsPermission";

/**
 * Script output that could not be shown when it came (the panel was closed
 * or showed something else) waits, oldest first; past this many the oldest
 * is dropped.
 */
const MAX_PENDING_OUTPUTS = 5;

/** A script started from this page that has not answered yet. */
interface RunningScript {
  readonly token: number;
  readonly title: string;
}

const onPanelShown = (listener: Listener<PanelModePayload>) =>
  bridge.onPanelShown(listener);
const onWindowCommandFailed = (listener: Listener<IpcError>) =>
  bridge.onWindowCommandFailed(listener);
const onPanelModeRequested = (listener: Listener<PanelModePayload>) =>
  bridge.onPanelModeRequested(listener);

function usePlatform(): Platform {
  const [platform, setPlatform] = useState<Platform>("macos");
  useEffect(() => {
    let disposed = false;
    bridge
      .getBootstrap()
      .then((bootstrap) => {
        if (!disposed) setPlatform(bootstrap.platform);
      })
      .catch((error: unknown) => {
        console.error("Loading the platform failed", error);
      });
    return () => {
      disposed = true;
    };
  }, []);
  return platform;
}

export function PanelApp() {
  const platform = usePlatform();
  const [mode, setMode] = useState<PanelMode>("launcher");
  const modeRef = useRef<PanelMode>("launcher");
  /** Remounts clipboard history, so every entry starts fresh. */
  const [clipboardOpening, setClipboardOpening] = useState(0);
  /** Clipboard history was opened from the launcher (see ClipboardView). */
  const [clipboardFromLauncher, setClipboardFromLauncher] = useState(false);
  const modeEnteredAt = useRef(0);
  /** A paste failed while the panel was closed; told at the next opening. */
  const missedPaste = useRef(false);
  /**
   * Why a window command failed after the panel closed for it (the user
   * had moved on); told at the next opening.
   */
  const missedWindow = useRef<string | null>(null);
  /** A notice for clipboard history from outside its session. */
  const [incoming, setIncoming] = useState<IncomingNotice | null>(null);
  const incomingCount = useRef(0);
  const [query, setQuery] = useState("");
  const [generation, setGeneration] = useState(0);
  const [selected, setSelected] = useState(0);
  const [notice, setNotice] = useState<LauncherNotice | null>(null);
  const [search, ensureComplete] = useSearch(query, generation);
  const inputRef = useRef<HTMLInputElement>(null);
  const composition = useRef<CompositionState>(IDLE_COMPOSITION);
  /** Enter was pressed mid-syllable; run when the composition ends. */
  const runPending = useRef(false);
  /** When that Enter came, to drop WebView2's duplicate plain Enter. */
  const compositionRunAt = useRef<number | null>(null);
  const compositionTimer = useRef<number | null>(null);
  /** A run asked for while the rows on screen belong to an older query. */
  const queuedRun = useRef<QueuedRun | null>(null);
  /** Settles a queued run whose answer stays incomplete. */
  const queuedRunTimer = useRef<number | null>(null);
  /** How often that timer has fired for the queued run. */
  const queuedRunChecks = useRef(0);
  const running = useRef(false);
  /** Argument mode: the result the typed text goes to. */
  const [argumentFor, setArgumentFor] = useState<SearchResult | null>(null);
  const [argumentText, setArgumentText] = useState("");
  /** An output-mode script's answer, shown instead of the results. */
  const [output, setOutput] = useState<ScriptOutput | null>(null);
  /**
   * When the output on screen appeared, if it came straight from a run (see
   * `isEarlyOutputEnter`); null for output that waited, which no Enter of
   * the run can follow.
   */
  const outputShownAt = useRef<number | null>(null);
  /** The next output set on screen just arrived from a run. */
  const outputFromRun = useRef(false);
  useEffect(() => {
    outputShownAt.current =
      output !== null && outputFromRun.current ? performance.now() : null;
    outputFromRun.current = false;
  }, [output]);
  const [runningScripts, setRunningScripts] = useState<
    readonly RunningScript[]
  >([]);
  const scriptTokens = useRef(0);
  /**
   * Output that came while it could not be shown (panel closed, clipboard
   * history, another output or another argument on screen). Shown one at a
   * time, oldest first, whenever the launcher can show output again.
   */
  const pendingOutputs = useRef<readonly ScriptOutput[]>([]);
  /** Why a silent script failed while the panel was closed. */
  const missedScript = useRef<string | null>(null);

  const results = search.results;
  const fresh = isFresh(search, query, generation);
  const current = Math.min(selected, Math.max(results.length - 1, 0));

  // When more rows arrive for the same query (late file results), keep the
  // row the user has selected, wherever it moved. Runs before paint, so the
  // highlight never jumps to another row.
  const selectedId = useRef<string | null>(null);
  const shownAnswer = useRef(search.answered);
  useLayoutEffect(() => {
    const previous = shownAnswer.current;
    shownAnswer.current = search.answered;
    const sameQuery =
      previous !== null &&
      search.answered !== null &&
      previous.query === search.answered.query &&
      previous.generation === search.answered.generation;
    if (!sameQuery) return;
    // The selected row may have been pushed out: then the first is selected.
    setSelected(retainedSelection(selectedId.current, results));
  }, [search.answered, results]);
  useEffect(() => {
    selectedId.current = results[current]?.id ?? null;
  });

  const focusInput = useCallback(() => inputRef.current?.focus(), []);

  // Also when the launcher comes back from clipboard history: its input
  // mounts again.
  useEffect(() => {
    if (mode !== "launcher") return;
    focusInput();
    window.addEventListener("focus", focusInput);
    return () => window.removeEventListener("focus", focusInput);
  }, [focusInput, mode]);

  const clearPendingRuns = useCallback(() => {
    runPending.current = false;
    compositionRunAt.current = null;
    queuedRun.current = null;
    if (queuedRunTimer.current !== null) {
      window.clearTimeout(queuedRunTimer.current);
      queuedRunTimer.current = null;
    }
    if (compositionTimer.current !== null) {
      window.clearTimeout(compositionTimer.current);
      compositionTimer.current = null;
    }
  }, []);

  /** Clears the launcher, as when the panel opens. */
  const resetLauncher = () => {
    setQuery("");
    setSelected(0);
    setNotice(null);
    setGeneration((value) => value + 1);
    setArgumentFor(null);
    setArgumentText("");
    setOutput(null);
    composition.current = IDLE_COMPOSITION;
    clearPendingRuns();
  };

  /** Shows the oldest output that waited, if any. */
  const showPendingOutput = () => {
    const [next, ...rest] = pendingOutputs.current;
    if (next === undefined) return;
    pendingOutputs.current = rest;
    outputFromRun.current = false;
    setOutput(next);
  };

  const enterMode = (next: PanelMode, fromLauncher: boolean) => {
    setIncoming(null);
    modeRef.current = next;
    modeEnteredAt.current = performance.now();
    setMode(next);
    if (next === "clipboard") {
      setClipboardFromLauncher(fromLauncher);
      setClipboardOpening((value) => value + 1);
    }
  };

  // A fresh start every time the panel opens, in the mode the core asks for.
  useBridgeEvent<PanelModePayload>(onPanelShown, ({ mode: shown }) => {
    resetLauncher();
    const missed = missedPaste.current;
    missedPaste.current = false;
    const missedWindowReason = missedWindow.current;
    missedWindow.current = null;
    const missedScriptReason = missedScript.current;
    missedScript.current = null;
    enterMode(shown, false);
    if (shown === "launcher") showPendingOutput();
    if (missedScriptReason !== null)
      deliver(
        {
          kind: "error",
          text: t("panel.scriptMissed", { detail: missedScriptReason }),
        },
        shown,
      );
    if (missed) deliver({ kind: "missedPaste" }, shown);
    if (missedWindowReason !== null)
      deliver(
        {
          kind: "error",
          text: t("panel.windowMissed", { detail: missedWindowReason }),
        },
        shown,
      );
    if (shown === "launcher") focusInput();
  });

  // The panel is in front and the clipboard shortcut (or the launcher's
  // "Clipboard History" command) asks for a mode: switch to it, or close
  // the panel if it already shows it.
  useBridgeEvent<PanelModePayload>(onPanelModeRequested, ({ mode: wanted }) => {
    if (modeRef.current === wanted) {
      const repeated =
        performance.now() - modeEnteredAt.current < SAME_MODE_HIDE_GUARD_MS;
      if (!repeated) void hide();
      return;
    }
    const fromLauncher = modeRef.current === "launcher";
    resetLauncher();
    enterMode(wanted, fromLauncher);
    if (wanted === "launcher") {
      showPendingOutput();
      focusInput();
    }
  });

  /** Shows `notice` in the panel's current view (`mode`). */
  const deliver = (shown: Notice, mode: PanelMode) => {
    if (mode === "clipboard") {
      incomingCount.current += 1;
      setIncoming({ id: incomingCount.current, notice: shown });
    } else setNotice(errorNotice(noticeText(shown, platform)));
  };
  const latestDeliver = useRef(deliver);
  useEffect(() => {
    latestDeliver.current = deliver;
  });

  /**
   * A paste result that outlived the clipboard session that asked for it.
   * Shown in the panel that is open now; if the panel stayed closed
   * (`focusLost`), at its next opening.
   */
  const onLateNotice = useCallback((notice: Notice) => {
    if (notice.kind === "missedPaste") missedPaste.current = true;
    else latestDeliver.current(notice, modeRef.current);
  }, []);

  /**
   * A window command started by a shortcut failed (the core opened the
   * panel for it, or it was in front already).
   */
  useBridgeEvent<IpcError>(onWindowCommandFailed, (failure) => {
    if (failure.code === WINDOW_MISSED_CODE) {
      missedWindow.current = failure.message;
      return;
    }
    if (failure.code === ACCESSIBILITY_REQUIRED_CODE) {
      if (modeRef.current === "launcher")
        setNotice({
          text: t(ACCESSIBILITY_NOTICE_KEY),
          offerAccessibility: true,
        });
      else deliver({ kind: "windowNeedsPermission" }, modeRef.current);
      return;
    }
    deliver(
      {
        kind: "error",
        text: t("common.errorWithDetail", {
          summary: t("panel.windowFailed"),
          detail: failure.message,
        }),
      },
      modeRef.current,
    );
  });

  /** At the user's request: System Settings › Accessibility. */
  const requestAccessibility = async () => {
    try {
      await bridge.requestPastePermission();
    } catch (error) {
      console.error("Requesting the Accessibility permission failed", error);
      setNotice(
        errorNotice(
          t("common.errorWithDetail", {
            summary: t("panel.permissionFailed"),
            detail: errorMessage(error),
          }),
        ),
      );
    }
  };

  const backToLauncher = () => {
    resetLauncher();
    enterMode("launcher", false);
    showPendingOutput();
  };

  /** Tab, or Enter on a result that cannot run without an argument. */
  const enterArgument = (result: SearchResult) => {
    clearPendingRuns();
    setNotice(null);
    setOutput(null);
    setArgumentFor(result);
    setArgumentText(result.argument?.value ?? "");
  };

  const leaveArgument = () => {
    setArgumentFor(null);
    setArgumentText("");
    setNotice(null);
    showPendingOutput();
  };

  /** Esc or Enter in the output view: back to the results (or the next output). */
  const closeOutput = () => {
    setOutput(null);
    setNotice(null);
    showPendingOutput();
  };

  /**
   * An output-mode script (the result `resultId`) answered. It waits if it
   * cannot be shown now: the panel was closed meanwhile, shows clipboard
   * history or another output, or the user is typing another result's
   * argument.
   */
  const showOutput = (answer: ScriptOutput, resultId: string) => {
    const typingElsewhere = argumentFor !== null && argumentFor.id !== resultId;
    if (
      answer.deferred ||
      modeRef.current !== "launcher" ||
      typingElsewhere ||
      output !== null
    ) {
      pendingOutputs.current = [...pendingOutputs.current, answer].slice(
        -MAX_PENDING_OUTPUTS,
      );
      return;
    }
    setArgumentFor(null);
    setArgumentText("");
    outputFromRun.current = true;
    setOutput(answer);
  };
  const latestShowOutput = useRef(showOutput);
  useEffect(() => {
    latestShowOutput.current = showOutput;
  });

  /**
   * Scripts may run long, so they do not block other results; the core
   * refuses to start one that is still running. A silent script that
   * succeeds closes the panel (the core does that).
   */
  const runScript = async (result: SearchResult, argument: string | null) => {
    scriptTokens.current += 1;
    const token = scriptTokens.current;
    setNotice(null);
    setRunningScripts((list) => [...list, { token, title: result.title }]);
    try {
      const answer = await bridge.runResult(result.id, argument);
      if (answer !== null) latestShowOutput.current(answer, result.id);
    } catch (error) {
      console.error("Running a script failed", error);
      if (errorCode(error) === SCRIPT_MISSED_CODE) {
        missedScript.current = errorMessage(error);
        return;
      }
      // The core's message names the script and says what to do.
      latestDeliver.current(
        { kind: "error", text: errorMessage(error) },
        modeRef.current,
      );
    } finally {
      setRunningScripts((list) => list.filter((item) => item.token !== token));
    }
  };

  const run = async (
    result: SearchResult | undefined,
    mode: RunMode = "run",
    typed?: string,
  ) => {
    if (!result) return;
    if (mode === "argument") {
      if (result.argument !== null) enterArgument(result);
      return;
    }
    // Commands have no folder; ⌘Enter on them does nothing.
    if (mode === "reveal" && !result.revealable) return;
    const chosen =
      mode === "run" ? (typed ?? result.argument?.value ?? null) : null;
    // An empty optional argument is no argument.
    const argument = chosen === "" ? null : chosen;
    if (
      mode === "run" &&
      result.argument?.required === true &&
      (argument === null || argument.trim() === "")
    ) {
      if (argumentFor === null) enterArgument(result);
      else
        setNotice(
          errorNotice(t("panel.argumentNeeded", { title: result.title })),
        );
      return;
    }
    if (mode === "run" && result.kind === "script") {
      void runScript(result, argument);
      return;
    }
    if (running.current) return;
    running.current = true;
    setNotice(null);
    try {
      if (mode === "reveal") await bridge.revealResult(result.id);
      else await bridge.runResult(result.id, argument);
    } catch (error) {
      console.error("Running a result failed", error);
      const code = errorCode(error);
      if (code === WINDOW_MISSED_CODE) {
        // The panel closed and the user moved on: told at the next opening.
        missedWindow.current = errorMessage(error);
        return;
      }
      if (code === ACCESSIBILITY_REQUIRED_CODE) {
        setNotice({
          text: t(ACCESSIBILITY_NOTICE_KEY),
          offerAccessibility: true,
        });
        return;
      }
      const summary =
        mode === "reveal"
          ? t("panel.revealFailed", { title: result.title })
          : t("panel.runFailed", { title: result.title });
      setNotice(
        errorNotice(
          t("common.errorWithDetail", {
            summary,
            detail: errorMessage(error),
          }),
        ),
      );
    } finally {
      running.current = false;
    }
  };

  /** Enter in argument mode: run the result with what was typed. */
  const submitArgument = () => {
    if (argumentFor !== null) void run(argumentFor, "run", argumentText);
  };
  const latestSubmitArgument = useRef(submitArgument);
  useEffect(() => {
    latestSubmitArgument.current = submitArgument;
  });

  const copyOutput = async () => {
    if (output === null) return;
    try {
      await navigator.clipboard.writeText(output.output);
      setNotice({
        text: t("output.copied"),
        offerAccessibility: false,
        info: true,
      });
    } catch (error) {
      console.error("Copying the output failed", error);
      setNotice(
        errorNotice(
          t("common.errorWithDetail", {
            summary: t("output.copyFailed"),
            detail: errorMessage(error),
          }),
        ),
      );
    }
  };

  /**
   * Runs now if the rows on screen answer the current query, else once the
   * answer is complete (see `decideQueuedRun`).
   */
  const requestRun = (target: RunTarget, mode: RunMode = "run") => {
    if (mustQueue(search, query, generation)) {
      queuedRun.current = {
        target,
        mode,
        query,
        generation,
        queuedAt: performance.now(),
      };
      if (queuedRunTimer.current !== null)
        window.clearTimeout(queuedRunTimer.current);
      queuedRunChecks.current = 0;
      queuedRunTimer.current = window.setTimeout(
        () => latestCheckQueued.current(),
        QUEUED_RUN_MAX_WAIT_MS,
      );
      return;
    }
    queuedRun.current = null;
    void run(results[targetIndex(target, current)], mode);
  };
  const latestRequestRun = useRef(requestRun);
  useEffect(() => {
    latestRequestRun.current = requestRun;
  });

  // Run what was asked while the rows loaded, once the answer for that very
  // query is complete (or has rows and waited long enough). A failed
  // search, more typing or a reopened panel drops the request.
  const settleQueued = () => {
    const queued = queuedRun.current;
    if (queued === null) return;
    const decision = decideQueuedRun(
      search,
      queued,
      query,
      generation,
      performance.now(),
    );
    if (decision === "wait") return;
    queuedRun.current = null;
    if (queuedRunTimer.current !== null) {
      window.clearTimeout(queuedRunTimer.current);
      queuedRunTimer.current = null;
    }
    if (decision === "run")
      void run(results[targetIndex(queued.target, current)], queued.mode);
  };
  const latestSettleQueued = useRef(settleQueued);
  useEffect(() => {
    latestSettleQueued.current = settleQueued;
  });

  /**
   * The queued run has waited its limit. Settle it if it can be; otherwise
   * push the answer on: search the query once more, then treat the answer
   * on screen as complete, then give up if no answer came at all. A run
   * never stays pending.
   */
  const checkQueued = () => {
    queuedRunTimer.current = null;
    settleQueued();
    if (queuedRun.current === null) return;
    queuedRunChecks.current += 1;
    if (queuedRunChecks.current >= QUEUED_RUN_MAX_CHECKS) {
      queuedRun.current = null;
      return;
    }
    ensureComplete();
    queuedRunTimer.current = window.setTimeout(
      () => latestCheckQueued.current(),
      QUEUED_RUN_RETRY_MS,
    );
  };
  const latestCheckQueued = useRef(checkQueued);
  useEffect(() => {
    latestCheckQueued.current = checkQueued;
  });
  useEffect(() => {
    latestSettleQueued.current();
  }, [search, query, generation]);

  const hide = useCallback(async () => {
    try {
      await bridge.hidePanel();
    } catch (error) {
      console.error("Hiding the panel failed", error);
      setNotice(
        errorNotice(
          t("common.errorWithDetail", {
            summary: t("panel.hideFailed"),
            detail: errorMessage(error),
          }),
        ),
      );
    }
  }, []);

  const onChange = (event: ChangeEvent<HTMLInputElement>) => {
    const value = event.target.value;
    if (argumentFor !== null) {
      setArgumentText(value);
      setNotice(null);
      return;
    }
    // Typing goes back from a script's output to the results.
    setOutput(null);
    // Fires for every composition update too, so Hangul being typed
    // narrows the results before the syllable is committed.
    // A run waiting for the old query's rows is no longer what the user
    // wants. Safe for Hangul: WebKit sends compositionend and input before
    // the committing Enter (keyCode 229), so that Enter queues afterwards;
    // Chrome's Enter waits in `runPending`, which this does not touch.
    if (value !== query) queuedRun.current = null;
    setQuery(value);
    setSelected(0);
    setNotice(null);
  };

  /** Keys while typing a result's argument. */
  const onArgumentKey = (action: PanelKeyAction) => {
    switch (action.type) {
      case "run":
        if (runPending.current || compositionTimer.current !== null) return;
        if (isDuplicateEnter(performance.now(), compositionRunAt.current)) {
          compositionRunAt.current = null;
          return;
        }
        compositionRunAt.current = null;
        submitArgument();
        return;
      case "runAfterComposition":
        runPending.current = true;
        compositionRunAt.current = performance.now();
        return;
      case "hide":
      case "leaveArgument":
        leaveArgument();
        return;
      case "move":
      case "runIndex":
      case "reveal":
      case "argument":
        return;
    }
  };

  /**
   * Keys while a script's output is shown: Esc and Enter go back, ⌘Enter
   * (Ctrl+Enter) copies. The results are hidden, so the keys that act on
   * them do nothing.
   */
  const onOutputKey = (action: PanelKeyAction) => {
    switch (action.type) {
      case "run":
        // A second press of the Enter that ran the script.
        if (isEarlyOutputEnter(performance.now(), outputShownAt.current))
          return;
        closeOutput();
        return;
      case "hide":
        closeOutput();
        return;
      case "reveal":
        void copyOutput();
        return;
      case "runAfterComposition":
      case "move":
      case "runIndex":
      case "argument":
      case "leaveArgument":
        return;
    }
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    const native = event.nativeEvent;
    const composing =
      native.isComposing || native.keyCode === IME_PROCESS_KEY_CODE;
    if (
      argumentFor !== null &&
      event.code === "Backspace" &&
      argumentText === "" &&
      !composing &&
      !event.metaKey &&
      !event.ctrlKey &&
      !event.altKey
    ) {
      event.preventDefault();
      leaveArgument();
      return;
    }
    const action = panelKeyAction(
      {
        code: event.code,
        metaKey: event.metaKey,
        ctrlKey: event.ctrlKey,
        altKey: event.altKey,
        shiftKey: event.shiftKey,
        composing,
      },
      composition.current,
      platform,
    );
    if (action === null) return;
    const tabContext = {
      inArgument: argumentFor !== null,
      showingOutput: output !== null,
      selectedTakesArgument: fresh && results[current]?.argument != null,
      rowsPending: !fresh && query.trim() !== "",
    };
    // Otherwise Tab moves the focus, as on any page.
    if (!panelHandlesTab(action, tabContext)) return;
    event.preventDefault();
    if (argumentFor !== null) {
      onArgumentKey(action);
      return;
    }
    if (output !== null) {
      onOutputKey(action);
      return;
    }
    switch (action.type) {
      case "move":
        setSelected(moveSelection(current, action.delta, results.length));
        return;
      case "run":
        // A run is already scheduled for this Enter (WebView2 sends it twice).
        if (runPending.current || compositionTimer.current !== null) return;
        if (isDuplicateEnter(performance.now(), compositionRunAt.current)) {
          // Swallow one duplicate only, so later Enters always run.
          compositionRunAt.current = null;
          return;
        }
        compositionRunAt.current = null;
        requestRun({ kind: "selected" });
        return;
      case "runAfterComposition":
        runPending.current = true;
        compositionRunAt.current = performance.now();
        return;
      case "runIndex":
        clearPendingRuns();
        requestRun({ kind: "index", index: action.index });
        return;
      case "reveal":
        clearPendingRuns();
        requestRun({ kind: "selected" }, "reveal");
        return;
      case "argument":
        clearPendingRuns();
        requestRun({ kind: "selected" }, "argument");
        return;
      case "leaveArgument":
        return;
      case "hide":
        void hide();
        return;
    }
  };

  /**
   * An Enter waiting for a composition that never ended must not swallow
   * later Enters: a new composition or leaving the input forgets it.
   */
  const forgetCompositionRun = () => {
    runPending.current = false;
    compositionRunAt.current = null;
  };

  const onCompositionStart = () => {
    forgetCompositionRun();
    composition.current = { active: true, hangul: false };
  };

  const onBlur = () => {
    forgetCompositionRun();
    composition.current = IDLE_COMPOSITION;
  };

  const onCompositionUpdate = (event: CompositionEvent<HTMLInputElement>) => {
    composition.current = { active: true, hangul: isHangul(event.data) };
  };

  const onCompositionEnd = (event: CompositionEvent<HTMLInputElement>) => {
    composition.current = {
      active: false,
      hangul: composition.current.hangul || isHangul(event.data),
    };
    if (!runPending.current) return;
    runPending.current = false;
    // Let the committed text reach the query first; if its rows are not in
    // yet, the request waits for them.
    const inArgument = argumentFor !== null;
    compositionTimer.current = window.setTimeout(() => {
      compositionTimer.current = null;
      if (inArgument) latestSubmitArgument.current();
      else latestRequestRun.current({ kind: "selected" });
    }, 0);
  };

  if (mode === "clipboard")
    return (
      <ClipboardView
        key={clipboardOpening}
        platform={platform}
        onBack={backToLauncher}
        guardEntryKeys={clipboardFromLauncher}
        incoming={incoming}
        onLateNotice={onLateNotice}
      />
    );

  const inArgument = argumentFor !== null;
  const showingOutput = output !== null && !inArgument;
  // In argument mode the one row shows what is being typed.
  const listed =
    argumentFor !== null
      ? [
          {
            ...argumentFor,
            argument:
              argumentFor.argument === null
                ? null
                : {
                    ...argumentFor.argument,
                    value: argumentText === "" ? null : argumentText,
                  },
          },
        ]
      : results;
  const listedIndex = inArgument ? 0 : current;
  const activeId =
    !showingOutput && listed[listedIndex]
      ? `${LISTBOX_ID}-${listedIndex}`
      : undefined;
  const canReveal = fresh && results[current]?.revealable === true;
  const canArgument = fresh && results[current]?.argument != null;
  const runningTitle = runningScripts[runningScripts.length - 1]?.title;

  return (
    <main className="panel" aria-label={t("panel.label")}>
      <div className="panel-search">
        <Search size={20} aria-hidden className="panel-search-icon" />
        {argumentFor !== null && (
          <span className="panel-argument-chip">{argumentFor.title}</span>
        )}
        <input
          ref={inputRef}
          className="panel-input"
          type="text"
          role="combobox"
          aria-label={
            argumentFor !== null
              ? t("panel.argumentFor", { title: argumentFor.title })
              : t("panel.search")
          }
          aria-expanded={!showingOutput && listed.length > 0}
          aria-controls={LISTBOX_ID}
          aria-activedescendant={activeId}
          aria-autocomplete="list"
          placeholder={
            argumentFor !== null
              ? (argumentFor.argument?.placeholder ?? "")
              : t("panel.placeholder")
          }
          autoComplete="off"
          autoCorrect="off"
          autoCapitalize="off"
          spellCheck={false}
          maxLength={inArgument ? MAX_ARGUMENT_LENGTH : MAX_QUERY_LENGTH}
          value={argumentFor !== null ? argumentText : query}
          onChange={onChange}
          onKeyDown={onKeyDown}
          onBlur={onBlur}
          onCompositionStart={onCompositionStart}
          onCompositionUpdate={onCompositionUpdate}
          onCompositionEnd={onCompositionEnd}
        />
      </div>
      {showingOutput ? (
        <ScriptOutputView output={output} onCopy={() => void copyOutput()} />
      ) : (
        <ResultList
          id={LISTBOX_ID}
          results={listed}
          selected={listedIndex}
          platform={platform}
          pending={!inArgument && (!fresh || !search.complete)}
          searchError={inArgument ? null : search.error}
          onHover={(index) => {
            if (!inArgument) setSelected(index);
          }}
          onRun={(index) => {
            if (inArgument) submitArgument();
            else void run(results[index]);
          }}
        />
      )}
      <footer className="panel-footer">
        {runningTitle !== undefined && (
          <p className="panel-running" role="status">
            {t("panel.scriptRunning", { title: runningTitle })}
          </p>
        )}
        {notice?.offerAccessibility ? (
          <div className="panel-notice" role="alert">
            <p>{notice.text}</p>
            <button
              type="button"
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => void requestAccessibility()}
            >
              {t("panel.openAccessibility")}
            </button>
          </div>
        ) : notice?.info ? (
          <p className="panel-info" role="status">
            {notice.text}
          </p>
        ) : notice ? (
          <p className="panel-error" role="alert">
            {notice.text}
          </p>
        ) : inArgument ? (
          <p className="panel-hints">
            <kbd>↵</kbd> {t("panel.hint.run")} <kbd>esc</kbd>{" "}
            {t("panel.hint.back")}
          </p>
        ) : showingOutput ? (
          <p className="panel-hints">
            <kbd>{revealKeyLabel(platform)}</kbd> {t("panel.hint.copy")}{" "}
            <kbd>↵</kbd> <kbd>esc</kbd> {t("panel.hint.back")}
          </p>
        ) : (
          <p className="panel-hints">
            <kbd>↑↓</kbd> {t("panel.hint.select")} <kbd>↵</kbd>{" "}
            {t("panel.hint.run")}{" "}
            {canArgument && (
              <>
                <kbd>⇥</kbd> {t("panel.hint.argument")}{" "}
              </>
            )}
            {canReveal && (
              <>
                <kbd>{revealKeyLabel(platform)}</kbd>{" "}
                {platform === "macos"
                  ? t("panel.hint.revealFinder")
                  : t("panel.hint.revealExplorer")}{" "}
              </>
            )}
            <kbd>esc</kbd> {t("panel.hint.close")}
          </p>
        )}
      </footer>
    </main>
  );
}
