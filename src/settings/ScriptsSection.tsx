import { useState } from "react";
import { bridge, errorMessage, type Bootstrap, type Platform } from "../bridge";
import { t, type MessageKey } from "../i18n";
import { SettingsBlock, SettingsRow, SettingsSection } from "./layout";
import { leftOutMessage } from "./leftOut";

interface ScriptsSectionProps {
  /** `Settings.scripts.folder` in the form (null: the default). */
  readonly draftFolder: string | null;
  /** The same, as saved. */
  readonly savedFolder: string | null;
  /** The folder in use now (the saved one, or the default). */
  readonly folderInUse: string;
  readonly defaultFolder: string;
  readonly shared: boolean;
  readonly leftOut: Bootstrap["scriptsLeftOut"];
  readonly leftOutTotal: number;
  readonly platform: Platform;
  readonly onChange: (folder: string | null) => void;
}

/**
 * The script folder: choose one with the system's folder dialog (the core
 * shows it), go back to the default, or show it in Finder/Explorer. The
 * dialog was chosen over a text field: it only offers folders that exist,
 * and the path cannot be mistyped. A new folder is saved with the form.
 */
export function ScriptsSection({
  draftFolder,
  savedFolder,
  folderInUse,
  defaultFolder,
  shared,
  leftOut,
  leftOutTotal,
  platform,
  onChange,
}: ScriptsSectionProps) {
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const pending = draftFolder !== savedFolder;
  const shown = pending ? (draftFolder ?? defaultFolder) : folderInUse;

  const act = async (summary: MessageKey, work: () => Promise<void>) => {
    setBusy(true);
    setProblem(null);
    try {
      await work();
    } catch (error) {
      console.error("The script folder action failed", error);
      setProblem(
        t("common.errorWithDetail", {
          summary: t(summary),
          detail: errorMessage(error),
        }),
      );
    } finally {
      setBusy(false);
    }
  };

  const choose = () =>
    act("settings.scripts.chooseFailed", async () => {
      const folder = await bridge.chooseScriptFolder();
      if (folder !== null) onChange(folder === defaultFolder ? null : folder);
    });

  const open = () =>
    act("settings.scripts.openFailed", () => bridge.openScriptFolder());

  return (
    <SettingsSection id="scripts" title={t("settings.scripts")}>
      <SettingsBlock>
        <div className="settings-group">
          <SettingsRow
            wide
            label={
              <span id="script-folder-label">
                {t(
                  draftFolder === null
                    ? "settings.scripts.default"
                    : "settings.scripts.custom",
                )}
              </span>
            }
            control={
              <p
                className="script-folder"
                aria-labelledby="script-folder-label"
                aria-describedby={pending ? "script-folder-pending" : undefined}
              >
                {shown}
              </p>
            }
            messages={
              pending && (
                <p
                  id="script-folder-pending"
                  className="row-note"
                  role="status"
                >
                  {t("settings.scripts.pending")}
                </p>
              )
            }
          />
        </div>
        <p className="block-note">{t("settings.scripts.hint")}</p>
        <div className="group-actions">
          <button
            type="button"
            className="secondary-button"
            disabled={busy}
            onClick={() => void choose()}
          >
            {t("settings.scripts.choose")}
          </button>
          <button
            type="button"
            className="secondary-button"
            disabled={busy || pending}
            title={pending ? t("settings.scripts.openPending") : undefined}
            onClick={() => void open()}
          >
            {t(
              platform === "windows"
                ? "settings.scripts.openExplorer"
                : "settings.scripts.openFinder",
            )}
          </button>
          <button
            type="button"
            className="secondary-button"
            disabled={busy || draftFolder === null}
            onClick={() => {
              setProblem(null);
              onChange(null);
            }}
          >
            {t("settings.scripts.useDefault")}
          </button>
        </div>
        {problem !== null && (
          <p className="notice is-error" role="alert">
            {problem}
          </p>
        )}
        {shared && (
          <p className="notice is-error" role="alert">
            {t("settings.scripts.shared")}
          </p>
        )}
        {leftOut.length > 0 && (
          <p className="notice is-error" role="alert">
            {leftOutMessage(leftOut, leftOutTotal)}
          </p>
        )}
      </SettingsBlock>
    </SettingsSection>
  );
}
