import { useCallback, useEffect, useState } from "react";
import { bridge, errorMessage } from "../bridge";
import { t, type MessageKey } from "../i18n";
import type { PermissionKind } from "../view";

/** How long the page waits after a check before asking again. */
export const PERMISSION_POLL_MS = 1000;
/** How long "Allowed" stays on screen before the window closes. */
export const CLOSE_AFTER_GRANTED_MS = 1500;
/**
 * The bookmark access notice offers "Restart RatelPaw" when access is still
 * refused this long after it opened (macOS may apply Full Disk Access only
 * to a new process).
 */
export const RESTART_OFFER_AFTER_MS = 10_000;

/** What differs between the notices. */
interface Notice {
  /** For the log. */
  readonly name: string;
  readonly title: MessageKey;
  readonly why: MessageKey;
  readonly granted: MessageKey;
  /** Whether the core has the permission now. */
  readonly check: () => Promise<boolean>;
  /** Opens System Settings at the permission's pane. */
  readonly openSettings: () => Promise<void>;
  /** Whether "Restart RatelPaw" is offered after `RESTART_OFFER_AFTER_MS`. */
  readonly offersRestart: boolean;
}

const NOTICES: Readonly<Record<PermissionKind, Notice>> = {
  accessibility: {
    name: "Accessibility",
    title: "permission.title",
    why: "permission.why",
    granted: "permission.granted",
    check: () => bridge.accessibilityStatus(),
    openSettings: () => bridge.openAccessibilitySettings(),
    offersRestart: false,
  },
  bookmarks: {
    name: "bookmark access",
    title: "bookmarkAccess.title",
    why: "bookmarkAccess.why",
    granted: "bookmarkAccess.granted",
    check: () => bridge.bookmarkAccessStatus(),
    openSettings: () => bridge.openFullDiskAccessSettings(),
    offersRestart: true,
  },
};

/** `summary` with the core's reason. */
function failureText(summary: MessageKey, failure: unknown): string {
  return t("common.errorWithDetail", {
    summary: t(summary),
    detail: errorMessage(failure),
  });
}

interface PermissionAppProps {
  readonly kind: PermissionKind;
}

/**
 * A permission notice (macOS): why ratelpaw needs the permission
 * (Accessibility to move windows, Full Disk Access to read bookmarks) and
 * how to grant it. While open it asks the core every second whether the
 * permission was granted; once it is, it says so and closes itself. The
 * bookmark notice also offers a restart if access stays refused.
 */
export function PermissionApp({ kind }: PermissionAppProps) {
  const notice = NOTICES[kind];
  const [granted, setGranted] = useState(false);
  const [offerRestart, setOfferRestart] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (granted) return;
    let stopped = false;
    let timer: number | undefined;
    // One check at a time: the next is scheduled only once the previous
    // answered (the bookmark check reads files and may take a while).
    const check = async () => {
      try {
        const allowed = await notice.check();
        if (stopped) return;
        if (allowed) {
          setGranted(true);
          return;
        }
      } catch (failure) {
        // The next check tries again.
        console.error(`Checking the ${notice.name} permission failed`, failure);
      }
      if (!stopped)
        timer = window.setTimeout(() => void check(), PERMISSION_POLL_MS);
    };
    void check();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [granted, notice]);

  useEffect(() => {
    if (!notice.offersRestart || granted) return;
    const timer = window.setTimeout(
      () => setOfferRestart(true),
      RESTART_OFFER_AFTER_MS,
    );
    return () => window.clearTimeout(timer);
  }, [notice, granted]);

  const close = useCallback(async () => {
    try {
      await bridge.closePermissionWindow();
    } catch (failure) {
      console.error(`Closing the ${notice.name} notice failed`, failure);
      setError(failureText("permission.closeFailed", failure));
    }
  }, [notice]);

  useEffect(() => {
    if (!granted) return;
    const timer = window.setTimeout(() => void close(), CLOSE_AFTER_GRANTED_MS);
    return () => window.clearTimeout(timer);
  }, [granted, close]);

  const openSettings = async () => {
    setError(null);
    try {
      await notice.openSettings();
    } catch (failure) {
      console.error(`Opening the ${notice.name} settings failed`, failure);
      setError(failureText("permission.openFailed", failure));
    }
  };

  const restart = async () => {
    setError(null);
    try {
      await bridge.restartApp();
    } catch (failure) {
      console.error(
        "Restarting from the bookmark access notice failed",
        failure,
      );
      setError(failureText("bookmarkAccess.restartFailed", failure));
    }
  };

  return (
    <main className="permission" aria-labelledby="permission-title">
      <header className="permission-header">
        <span className="paw-glyph permission-glyph" aria-hidden />
        <h1 id="permission-title">{t(notice.title)}</h1>
      </header>
      {granted ? (
        <p className="permission-granted" role="status">
          {t(notice.granted)}
        </p>
      ) : (
        <>
          <p className="permission-why">{t(notice.why)}</p>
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
        {!granted && offerRestart && (
          <button
            type="button"
            className="secondary-button"
            onClick={() => void restart()}
          >
            {t("bookmarkAccess.restart")}
          </button>
        )}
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
