import { Trash2 } from "lucide-react";
import { useEffect, useId, useState } from "react";
import {
  bridge,
  defaultExcludedApps,
  errorCode,
  errorMessage,
  INVALID_ARGUMENT_CODE,
  MAX_EXCLUDED_APP_CHARS,
  type Platform,
} from "../bridge";
import { t, type MessageKey } from "../i18n";
import { addExcludedApp } from "./clipboardDraft";
import { PENDING_PREFIX } from "./useSettingsForm";

const PENDING_KEY = `${PENDING_PREFIX}excludedApp`;

/**
 * Inputs limit UTF-16 units; the rule counts characters, which take up to
 * two units each, so the field allows that and the check decides.
 */
const UNITS_PER_CHARACTER = 2;

type Problem =
  | { readonly key: MessageKey; readonly app: string }
  | { readonly detail: string };

interface ExcludedAppsProps {
  readonly apps: readonly string[];
  readonly platform: Platform;
  /** Changes the list, starting from the latest one in the form. */
  readonly onChange: (
    change: (apps: readonly string[]) => readonly string[],
  ) => void;
  /** Whether an app is typed but not added (`false`): Save waits for it. */
  readonly onPendingChange: (key: string, valid: boolean) => void;
}

function sameList(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((app, index) => app === b[index]);
}

/** The apps whose copies are never recorded: remove, add, choose, reset. */
export function ExcludedApps({
  apps,
  platform,
  onChange,
  onPendingChange,
}: ExcludedAppsProps) {
  const [text, setText] = useState("");
  const [problem, setProblem] = useState<Problem | null>(null);
  const [choosing, setChoosing] = useState(false);
  const problemId = useId();
  const mac = platform === "macos";
  const defaults = defaultExcludedApps(platform);

  const typed = text.trim() !== "";
  useEffect(() => {
    onPendingChange(PENDING_KEY, !typed);
  }, [onPendingChange, typed]);
  useEffect(() => () => onPendingChange(PENDING_KEY, true), [onPendingChange]);

  /**
   * Adds `raw` to the latest list in the form (it may have changed while a
   * dialog was open); false, with the reason shown, if it cannot be.
   */
  const add = (raw: string): boolean => {
    let refused: Problem | null = null;
    onChange((latest) => {
      const outcome = addExcludedApp(latest, raw);
      if ("problem" in outcome) {
        refused = { key: outcome.problem, app: outcome.app };
        return latest;
      }
      return outcome.apps;
    });
    setProblem(refused);
    return refused === null;
  };

  const choose = async () => {
    setChoosing(true);
    setProblem(null);
    try {
      const chosen = await bridge.chooseExcludedApp();
      if (chosen !== null) add(chosen);
    } catch (error) {
      console.error("Choosing an app failed", error);
      setProblem({
        detail: t("common.errorWithDetail", {
          // Refused: the app was picked but can't be listed. Anything else
          // (the dialog could not be shown): nothing was picked.
          summary: t(
            errorCode(error) === INVALID_ARGUMENT_CODE
              ? "settings.clipboard.chooseRefused"
              : "settings.clipboard.chooseFailed",
          ),
          detail: errorMessage(error),
        }),
      });
    } finally {
      setChoosing(false);
    }
  };

  return (
    <div className="excluded-apps">
      <h3 id="excluded-heading">{t("settings.clipboard.excluded")}</h3>
      <p className="section-hint">
        {t(
          mac
            ? "settings.clipboard.excludedHint.macos"
            : "settings.clipboard.excludedHint.windows",
        )}
      </p>
      {apps.length === 0 ? (
        <p className="section-hint">{t("settings.clipboard.excludedEmpty")}</p>
      ) : (
        <ul
          className="excluded-list"
          aria-label={t("settings.clipboard.excludedList", {
            count: apps.length,
          })}
        >
          {apps.map((app, index) => (
            // A stored list may hold the same entry twice.
            <li key={`${index}:${app}`} className="excluded-row">
              <span className="excluded-app" title={app}>
                {app}
              </span>
              <button
                type="button"
                className="icon-button"
                aria-label={t("settings.clipboard.excludedRemove", { app })}
                title={t("settings.clipboard.excludedRemove", { app })}
                onClick={() => {
                  setProblem(null);
                  onChange((latest) =>
                    latest.filter((_, other) => other !== index),
                  );
                }}
              >
                <Trash2 size={14} aria-hidden />
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="inline-form">
        <label className="grow-field">
          <span>
            {t(
              mac
                ? "settings.clipboard.excludedNew.macos"
                : "settings.clipboard.excludedNew.windows",
            )}
          </span>
          <input
            type="text"
            value={text}
            maxLength={MAX_EXCLUDED_APP_CHARS * UNITS_PER_CHARACTER}
            spellCheck={false}
            autoCapitalize="off"
            autoCorrect="off"
            placeholder={mac ? "com.example.app" : "Example.exe"}
            aria-invalid={problem === null ? undefined : true}
            aria-describedby={problem === null ? undefined : problemId}
            onChange={(event) => {
              setText(event.target.value);
              setProblem(null);
            }}
            onKeyDown={(event) => {
              // Enter adds the app instead of saving the form.
              const enter =
                event.code === "Enter" || event.code === "NumpadEnter";
              if (!enter || event.nativeEvent.isComposing) return;
              event.preventDefault();
              if (add(text)) setText("");
            }}
          />
        </label>
        <button
          type="button"
          className="secondary-button"
          onClick={() => {
            if (add(text)) setText("");
          }}
        >
          {t("settings.clipboard.excludedAdd")}
        </button>
        <button
          type="button"
          className="secondary-button"
          disabled={choosing}
          onClick={() => void choose()}
        >
          {t("settings.clipboard.excludedChoose")}
        </button>
        <button
          type="button"
          className="secondary-button"
          disabled={sameList(apps, defaults)}
          onClick={() => {
            setProblem(null);
            onChange(() => defaults);
          }}
        >
          {t("settings.clipboard.excludedReset")}
        </button>
      </div>
      {problem !== null && (
        <p id={problemId} className="notice is-error" role="alert">
          {"key" in problem
            ? t(problem.key, { app: problem.app })
            : problem.detail}
        </p>
      )}
    </div>
  );
}
