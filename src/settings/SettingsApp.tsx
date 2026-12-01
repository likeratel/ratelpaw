import {
  ClipboardList,
  FileCode,
  Globe,
  Keyboard,
  Link,
  SlidersHorizontal,
  type LucideIcon,
} from "lucide-react";
import type { FormEvent } from "react";
import {
  SHORTCUT_UNAVAILABLE_CODE,
  type ClipboardSettings,
  type Platform,
  type Settings,
  type ShortcutAction,
} from "../bridge";
import { t, type MessageKey } from "../i18n";
import { AboutSection } from "./AboutSection";
import { ClipboardSection } from "./ClipboardSection";
import { QuicklinksSection } from "./QuicklinksSection";
import { ScriptsSection } from "./ScriptsSection";
import { refusedShortcut, shortcutHelp } from "./shortcutHelp";
import { ShortcutsSection } from "./ShortcutsSection";
import { useActiveSection } from "./useActiveSection";
import { useSettingsForm, type SaveStatus } from "./useSettingsForm";
import { WebSearchSection } from "./WebSearchSection";

interface SectionLink {
  readonly id: string;
  readonly label: MessageKey;
  /** The sidebar icon; null for About, which shows the paw. */
  readonly icon: LucideIcon | null;
}

/** The sections, in page order, for the sidebar links. */
const SECTIONS: readonly SectionLink[] = [
  { id: "general", label: "settings.general", icon: SlidersHorizontal },
  { id: "shortcuts", label: "settings.shortcuts", icon: Keyboard },
  { id: "clipboard", label: "settings.clipboard", icon: ClipboardList },
  { id: "scripts", label: "settings.scripts", icon: FileCode },
  { id: "quicklinks", label: "settings.quicklinks", icon: Link },
  { id: "web-search", label: "settings.webSearch", icon: Globe },
  { id: "about", label: "settings.about", icon: null },
];

const SECTION_IDS = SECTIONS.map(({ id }) => id);
const NAV_ICON_SIZE = 16;

function StatusLine({
  status,
  dirty,
  platform,
  saved,
  unavailable,
}: {
  readonly status: SaveStatus;
  readonly dirty: boolean;
  readonly platform: Platform;
  readonly saved: Settings;
  readonly unavailable: readonly ShortcutAction[];
}) {
  switch (status.kind) {
    case "saving":
      return (
        <p className="save-status" role="status">
          {t("settings.saving")}
        </p>
      );
    case "saved":
      return (
        <p className="save-status is-success" role="status">
          {t("settings.saved")}
        </p>
      );
    case "invalid":
      return (
        <div className="save-status is-error" role="alert">
          {status.invalid && <p>{t("settings.invalid")}</p>}
          {status.pending && <p>{t("settings.pending")}</p>}
        </div>
      );
    case "failed":
      return (
        <div className="save-status is-error" role="alert">
          <p>
            {t("common.errorWithDetail", {
              summary: t("settings.saveFailed"),
              detail: status.message,
            })}
          </p>
          {status.code === SHORTCUT_UNAVAILABLE_CODE && (
            <p>
              {t(
                shortcutHelp(
                  refusedShortcut(status.attempted, saved, unavailable),
                  platform,
                ),
              )}
            </p>
          )}
        </div>
      );
    case "idle":
      return (
        <p className="save-status" role="status">
          {dirty ? t("settings.unsaved") : ""}
        </p>
      );
  }
}

export function SettingsApp() {
  const { load, status, dirty, update, save, setFieldValid } =
    useSettingsForm();
  const [activeSection, setActiveSection] = useActiveSection(
    SECTION_IDS,
    load.status === "ready",
  );

  if (load.status === "loading")
    return (
      <main className="settings">
        <p role="status">{t("settings.loading")}</p>
      </main>
    );
  if (load.status === "error")
    return (
      <main className="settings">
        <p className="save-status is-error" role="alert">
          {t("common.errorWithDetail", {
            summary: t("settings.loadFailed"),
            detail: load.message,
          })}
        </p>
      </main>
    );

  const onSubmit = (event: FormEvent) => {
    event.preventDefault();
    void save();
  };
  const { draft, saved, platform } = load;
  const updateClipboard = (change: Partial<ClipboardSettings>) =>
    update((current) => ({
      ...current,
      clipboard: { ...current.clipboard, ...change },
    }));

  return (
    <main className="settings has-sidebar">
      <aside className="settings-sidebar">
        <div className="settings-brand">
          <span className="paw-glyph" aria-hidden />
          <h1>{t("settings.title")}</h1>
        </div>
        <nav className="section-nav" aria-label={t("settings.sections")}>
          {SECTIONS.map(({ id, label, icon: Icon }) => (
            <a
              key={id}
              href={`#${id}`}
              aria-current={activeSection === id ? "location" : undefined}
              onClick={() => setActiveSection(id)}
            >
              {Icon ? (
                <Icon size={NAV_ICON_SIZE} aria-hidden />
              ) : (
                <span className="paw-glyph" aria-hidden />
              )}
              {t(label)}
            </a>
          ))}
        </nav>
      </aside>
      <div className="settings-content">
        {load.settingsUnreadable && (
          <p className="notice is-error" role="alert">
            {t("settings.unreadable")}
          </p>
        )}
        {load.droppedQuicklinks > 0 && (
          <p className="notice is-error" role="alert">
            {t("settings.quicklinks.dropped", {
              count: load.droppedQuicklinks,
            })}
          </p>
        )}
        <form onSubmit={onSubmit} noValidate>
          <section
            id="general"
            className="settings-section"
            aria-labelledby="general-heading"
          >
            <h2 id="general-heading">{t("settings.general")}</h2>
            <label className="checkbox-field">
              <input
                type="checkbox"
                checked={draft.launchAtLogin}
                onChange={(event) => {
                  const launchAtLogin = event.target.checked;
                  update((current) => ({ ...current, launchAtLogin }));
                }}
              />
              <span>{t("settings.launchAtLogin")}</span>
            </label>
          </section>
          <ShortcutsSection
            draft={draft}
            saved={saved}
            platform={platform}
            unavailable={load.unavailable}
            windowManagers={load.windowManagers}
            onChange={(action, accelerator) =>
              update((current) => ({
                ...current,
                shortcuts: { ...current.shortcuts, [action]: accelerator },
              }))
            }
          />
          <ClipboardSection
            clipboard={draft.clipboard}
            platform={platform}
            onChange={updateClipboard}
            onExcludedAppsChange={(change) =>
              update((current) => ({
                ...current,
                clipboard: {
                  ...current.clipboard,
                  excludedApps: [...change(current.clipboard.excludedApps)],
                },
              }))
            }
            onFieldValidity={setFieldValid}
          />
          <ScriptsSection
            draftFolder={draft.scripts.folder}
            savedFolder={saved.scripts.folder}
            folderInUse={load.scriptFolder}
            defaultFolder={load.defaultScriptFolder}
            shared={load.scriptFolderShared}
            leftOut={load.scriptsLeftOut}
            leftOutTotal={load.scriptsLeftOutTotal}
            platform={platform}
            onChange={(folder) =>
              update((current) => ({ ...current, scripts: { folder } }))
            }
          />
          <QuicklinksSection
            onPendingChange={setFieldValid}
            links={draft.quicklinks}
            onChange={(quicklinks) =>
              update((current) => ({ ...current, quicklinks }))
            }
          />
          <WebSearchSection
            webSearch={draft.webSearch}
            onChange={(webSearch) =>
              update((current) => ({ ...current, webSearch }))
            }
            onFieldValidity={setFieldValid}
          />
          <AboutSection />
          <footer className="settings-footer">
            <StatusLine
              status={status}
              dirty={dirty}
              platform={platform}
              saved={saved}
              unavailable={load.unavailable}
            />
            <button
              type="submit"
              className="primary-button"
              disabled={status.kind === "saving"}
            >
              {t("settings.save")}
            </button>
          </footer>
        </form>
      </div>
    </main>
  );
}
