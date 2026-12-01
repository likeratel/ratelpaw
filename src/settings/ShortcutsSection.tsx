import {
  defaultSettings,
  SHORTCUT_ACTIONS,
  type Platform,
  type Settings,
  type ShortcutAction,
} from "../bridge";
import { t, type MessageKey } from "../i18n";
import { formatAccelerator } from "./accelerator";
import { shortcutHelp } from "./shortcutHelp";
import { ShortcutField } from "./ShortcutField";

const PROBLEM_IDS: Readonly<Record<ShortcutAction, string>> = {
  togglePanel: "toggle-panel-problem",
  clipboardHistory: "clipboard-history-problem",
  fileSearch: "file-search-problem",
  windowLeftHalf: "window-left-half-problem",
  windowRightHalf: "window-right-half-problem",
  windowTopHalf: "window-top-half-problem",
  windowBottomHalf: "window-bottom-half-problem",
  windowMaximize: "window-maximize-problem",
  windowCenter: "window-center-problem",
  windowNextDisplay: "window-next-display-problem",
  windowTopLeftQuarter: "window-top-left-quarter-problem",
  windowTopRightQuarter: "window-top-right-quarter-problem",
  windowBottomLeftQuarter: "window-bottom-left-quarter-problem",
  windowBottomRightQuarter: "window-bottom-right-quarter-problem",
  windowFirstThird: "window-first-third-problem",
  windowCenterThird: "window-center-third-problem",
  windowLastThird: "window-last-third-problem",
  windowFirstTwoThirds: "window-first-two-thirds-problem",
  windowLastTwoThirds: "window-last-two-thirds-problem",
};

const UNAVAILABLE_MESSAGES: Readonly<Record<ShortcutAction, MessageKey>> = {
  togglePanel: "settings.shortcut.unavailable",
  clipboardHistory: "settings.shortcut.unavailableClipboard",
  fileSearch: "settings.shortcut.unavailableFileSearch",
  windowLeftHalf: "settings.shortcut.unavailableWindow",
  windowRightHalf: "settings.shortcut.unavailableWindow",
  windowTopHalf: "settings.shortcut.unavailableWindow",
  windowBottomHalf: "settings.shortcut.unavailableWindow",
  windowMaximize: "settings.shortcut.unavailableWindow",
  windowCenter: "settings.shortcut.unavailableWindow",
  windowNextDisplay: "settings.shortcut.unavailableWindow",
  windowTopLeftQuarter: "settings.shortcut.unavailableWindow",
  windowTopRightQuarter: "settings.shortcut.unavailableWindow",
  windowBottomLeftQuarter: "settings.shortcut.unavailableWindow",
  windowBottomRightQuarter: "settings.shortcut.unavailableWindow",
  windowFirstThird: "settings.shortcut.unavailableWindow",
  windowCenterThird: "settings.shortcut.unavailableWindow",
  windowLastThird: "settings.shortcut.unavailableWindow",
  windowFirstTwoThirds: "settings.shortcut.unavailableWindow",
  windowLastTwoThirds: "settings.shortcut.unavailableWindow",
};

const SHORTCUT_LABELS: Readonly<Record<ShortcutAction, MessageKey>> = {
  togglePanel: "settings.shortcut.togglePanel",
  clipboardHistory: "settings.shortcut.clipboardHistory",
  fileSearch: "settings.shortcut.fileSearch",
  windowLeftHalf: "settings.shortcut.windowLeftHalf",
  windowRightHalf: "settings.shortcut.windowRightHalf",
  windowTopHalf: "settings.shortcut.windowTopHalf",
  windowBottomHalf: "settings.shortcut.windowBottomHalf",
  windowMaximize: "settings.shortcut.windowMaximize",
  windowCenter: "settings.shortcut.windowCenter",
  windowNextDisplay: "settings.shortcut.windowNextDisplay",
  windowTopLeftQuarter: "settings.shortcut.windowTopLeftQuarter",
  windowTopRightQuarter: "settings.shortcut.windowTopRightQuarter",
  windowBottomLeftQuarter: "settings.shortcut.windowBottomLeftQuarter",
  windowBottomRightQuarter: "settings.shortcut.windowBottomRightQuarter",
  windowFirstThird: "settings.shortcut.windowFirstThird",
  windowCenterThird: "settings.shortcut.windowCenterThird",
  windowLastThird: "settings.shortcut.windowLastThird",
  windowFirstTwoThirds: "settings.shortcut.windowFirstTwoThirds",
  windowLastTwoThirds: "settings.shortcut.windowLastTwoThirds",
};

/** Shown while the saved shortcut is not registered, until a save fixes it. */
function ShortcutProblem({
  action,
  saved,
  platform,
}: {
  readonly action: ShortcutAction;
  readonly saved: Settings;
  readonly platform: Platform;
}) {
  const accelerator = saved.shortcuts[action];
  return (
    <div id={PROBLEM_IDS[action]} className="notice is-error" role="alert">
      <p>
        {t(UNAVAILABLE_MESSAGES[action], {
          shortcut: formatAccelerator(accelerator, platform),
        })}
      </p>
      <p>{t(shortcutHelp(accelerator, platform))}</p>
    </div>
  );
}

interface ShortcutsSectionProps {
  readonly draft: Settings;
  readonly saved: Settings;
  readonly platform: Platform;
  /** Saved shortcuts the system refused to register. */
  readonly unavailable: readonly ShortcutAction[];
  /** Running window management apps whose shortcuts may overlap. */
  readonly windowManagers: readonly string[];
  readonly onChange: (action: ShortcutAction, accelerator: string) => void;
}

/** The global shortcuts: record, clear, or reset each one. */
export function ShortcutsSection({
  draft,
  saved,
  platform,
  unavailable,
  windowManagers,
  onChange,
}: ShortcutsSectionProps) {
  const defaults = defaultSettings(platform).shortcuts;
  return (
    <section
      id="shortcuts"
      className="settings-section"
      aria-labelledby="shortcuts-heading"
    >
      <h2 id="shortcuts-heading">{t("settings.shortcuts")}</h2>
      <p className="section-hint">{t("settings.shortcutsHint")}</p>
      {windowManagers.map((app) => (
        <p key={app} className="notice" role="status">
          {t("settings.windowManagerRunning", { app })}
        </p>
      ))}
      {SHORTCUT_ACTIONS.map((action) => {
        const taken = unavailable.includes(action);
        return (
          <div key={action}>
            {taken && (
              <ShortcutProblem
                action={action}
                saved={saved}
                platform={platform}
              />
            )}
            <ShortcutField
              label={t(SHORTCUT_LABELS[action])}
              value={draft.shortcuts[action]}
              defaultValue={defaults[action]}
              platform={platform}
              problemId={taken ? PROBLEM_IDS[action] : undefined}
              onChange={(accelerator) => onChange(action, accelerator)}
            />
          </div>
        );
      })}
    </section>
  );
}
