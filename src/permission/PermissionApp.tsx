import { useCallback, useEffect, useState } from "react";
import { bridge, errorMessage } from "../bridge";
import { t, type MessageKey } from "../i18n";

/** How often the page asks whether the permission was granted. */
export const PERMISSION_POLL_MS = 1000;
/** How long "Allowed" stays on screen before the window closes. */
export const CLOSE_AFTER_GRANTED_MS = 1500;

/** `summary` with the core's reason. */
function failureText(summary: MessageKey, failure: unknown): string {
  return t("common.errorWithDetail", {
    summary: t(summary),
    detail: errorMessage(failure),
  });
}

/**
 * The Accessibility notice (macOS): why ratelpaw needs the permission and
 * how to grant it. While open it asks the core every second whether the
 * permission was granted; once it is, it says so and closes itself.
 */
export function PermissionApp() {
  const [granted, setGranted] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (granted) return;
    let stopped = false;
    const check = async () => {
      try {
        const allowed = await bridge.accessibilityStatus();
        if (!stopped && allowed) setGranted(true);
      } catch (failure) {
        // The next check tries again.
        console.error("Checking the Accessibility permission failed", failure);
      }
    };
    void check();
    const timer = window.setInterval(() => void check(), PERMISSION_POLL_MS);
    return () => {
      stopped = true;
      window.clearInterval(timer);
    };
  }, [granted]);

  const close = useCallback(async () => {
    try {
      await bridge.closePermissionWindow();
    } catch (failure) {
      console.error("Closing the Accessibility notice failed", failure);
      setError(failureText("permission.closeFailed", failure));
    }
  }, []);

  useEffect(() => {
    if (!granted) return;
    const timer = window.setTimeout(() => void close(), CLOSE_AFTER_GRANTED_MS);
    return () => window.clearTimeout(timer);
  }, [granted, close]);

  const openSettings = async () => {
    setError(null);
    try {
      await bridge.openAccessibilitySettings();
    } catch (failure) {
      console.error("Opening the Accessibility settings failed", failure);
      setError(failureText("permission.openFailed", failure));
    }
  };

  return (
    <main className="permission" aria-labelledby="permission-title">
      <header className="permission-header">
        <span className="paw-glyph permission-glyph" aria-hidden />
        <h1 id="permission-title">{t("permission.title")}</h1>
      </header>
      {granted ? (
        <p className="permission-granted" role="status">
          {t("permission.granted")}
        </p>
      ) : (
        <>
          <p className="permission-why">{t("permission.why")}</p>
          <p className="permission-note">{t("permission.note")}</p>
        </>
      )}
      {error !== null && (
        <p className="permission-error" role="alert">
          {error}
        </p>
      )}
      <div className="permission-actions">
        <button
          type="button"
          className="secondary-button"
          onClick={() => void close()}
        >
          {t("permission.close")}
        </button>
        {!granted && (
          <button
            type="button"
            className="primary-button"
            autoFocus
            onClick={() => void openSettings()}
          >
            {t("permission.open")}
          </button>
        )}
      </div>
    </main>
  );
}
