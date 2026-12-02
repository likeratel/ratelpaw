import { useEffect, useId, useRef, useState } from "react";
import { bridge, errorMessage } from "../bridge";
import { t } from "../i18n";

type ClearState =
  | { readonly kind: "idle" }
  | { readonly kind: "confirming" }
  | { readonly kind: "clearing" }
  | { readonly kind: "cleared" }
  | { readonly kind: "failed"; readonly message: string };

/**
 * "Clear clipboard history", asked for in place (not `window.confirm`):
 * Cancel is focused, Esc cancels, and the focus goes back to the button.
 * Clearing happens at once; it is not part of the form's Save.
 */
export function ClearHistory() {
  const [state, setState] = useState<ClearState>({ kind: "idle" });
  const trigger = useRef<HTMLButtonElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  const questionId = useId();
  const confirming = state.kind === "confirming";
  const busy = confirming || state.kind === "clearing";
  /** The confirmation closed: the button gets the focus back once enabled. */
  const returnFocus = useRef(false);

  useEffect(() => {
    if (confirming) cancel.current?.focus();
    else if (!busy && returnFocus.current) {
      returnFocus.current = false;
      trigger.current?.focus();
    }
  }, [confirming, busy]);

  const close = () => {
    returnFocus.current = true;
    setState({ kind: "idle" });
  };

  const clear = async () => {
    returnFocus.current = true;
    setState({ kind: "clearing" });
    try {
      await bridge.clearClipboard();
      setState({ kind: "cleared" });
    } catch (error) {
      console.error("Clearing clipboard history failed", error);
      setState({ kind: "failed", message: errorMessage(error) });
    }
  };

  return (
    <>
      <div className="group-actions">
        <button
          ref={trigger}
          type="button"
          className="danger-button"
          disabled={busy}
          onClick={() => setState({ kind: "confirming" })}
        >
          {t("settings.clipboard.clear")}
        </button>
      </div>
      {confirming && (
        <div
          className="confirm-box"
          role="group"
          aria-labelledby={questionId}
          onKeyDown={(event) => {
            if (event.key !== "Escape") return;
            event.preventDefault();
            close();
          }}
        >
          <p id={questionId}>{t("settings.clipboard.confirmClear")}</p>
          <div className="confirm-actions">
            <button
              ref={cancel}
              type="button"
              className="secondary-button"
              onClick={close}
            >
              {t("settings.clipboard.cancel")}
            </button>
            <button
              type="button"
              className="danger-button is-strong"
              onClick={() => void clear()}
            >
              {t("settings.clipboard.confirmClearAction")}
            </button>
          </div>
        </div>
      )}
      {state.kind === "clearing" && (
        <p className="save-status" role="status">
          {t("settings.clipboard.clearing")}
        </p>
      )}
      {state.kind === "cleared" && (
        <p className="save-status is-success" role="status">
          {t("settings.clipboard.cleared")}
        </p>
      )}
      {state.kind === "failed" && (
        <p className="notice is-error" role="alert">
          {t("common.errorWithDetail", {
            summary: t("settings.clipboard.clearFailed"),
            detail: state.message,
          })}
        </p>
      )}
    </>
  );
}
