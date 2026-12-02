import { useEffect, useLayoutEffect, useRef, type FormEvent } from "react";
import {
  SHORTCUT_UNAVAILABLE_CODE,
  type ClipboardSettings,
  type Platform,
  type Settings,
  type ShortcutAction,
} from "../bridge";
import { t } from "../i18n";
import { AboutSection } from "./AboutSection";
import { ClipboardSection } from "./ClipboardSection";
import { GeneralSection } from "./GeneralSection";
import { ShownSection } from "./layout";
import { QuicklinksSection } from "./QuicklinksSection";
import { ScriptsSection } from "./ScriptsSection";
import { refusalSection, SECTIONS, type SectionId } from "./sections";
import { refusedShortcut, shortcutHelp } from "./shortcutHelp";
import { ShortcutsSection } from "./ShortcutsSection";
import { useSection } from "./useSection";
import { useSettingsForm, type SaveStatus } from "./useSettingsForm";
import { WebSearchSection } from "./WebSearchSection";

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
  const [section, go] = useSection();
  const shown = useRef(section);
  useLayoutEffect(() => {
    shown.current = section;
  }, [section]);
  const content = useRef<HTMLDivElement>(null);
  const ready = load.status === "ready";

  // Each section starts at its top.
  useLayoutEffect(() => {
    content.current?.scrollTo({ top: 0 });
  }, [section, ready]);

  // Opened while a shortcut could not be registered (at launch, with no
  // section asked for): show Shortcuts, where the reason is.
  const unavailableAtLoad = ready && load.unavailable.length > 0;
  const checkedLoad = useRef(false);
  useEffect(() => {
    if (!ready || checkedLoad.current) return;
    checkedLoad.current = true;
    if (unavailableAtLoad && window.location.hash === "") go("shortcuts");
  }, [ready, unavailableAtLoad, go]);

  // Save refused: show the section that says why, and put the focus there.
  const savedSettings = useRef(ready ? load.saved : null);
  useLayoutEffect(() => {
    savedSettings.current = ready ? load.saved : null;
  });
  // Where the focus goes after the move: the first marked field when the
  // form refused (it marks the fields), else the heading. A refusal by the
  // core marks no field, and an older marked shortcut may not be the cause:
  // focusing it would start recording into the wrong shortcut.
  const focusAfterMove = useRef<{
    readonly section: SectionId;
    readonly field: boolean;
  } | null>(null);
  useEffect(() => {
    // Only a new refusal moves the window: the section and the saved
    // settings are read from refs, so changing them later does not.
    const saved = savedSettings.current;
    if (saved === null) return;
    const target = refusalSection(status, saved, shown.current);
    if (target === null) return;
    focusAfterMove.current = {
      section: target,
      field: status.kind === "invalid",
    };
    go(target);
  }, [status, go]);

  useEffect(() => {
    const pending = focusAfterMove.current;
    if (pending?.section !== section) return;
    focusAfterMove.current = null;
    const element = document.getElementById(section);
    const field = pending.field
      ? element?.querySelector<HTMLElement>('[aria-invalid="true"]')
      : null;
    const target = field ?? element?.querySelector<HTMLElement>("h2");
    target?.focus();
  }, [section]);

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
  const shortcutProblem = load.unavailable.length > 0;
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
              aria-current={section === id ? "page" : undefined}
            >
              {Icon ? (
                <Icon size={NAV_ICON_SIZE} aria-hidden />
              ) : (
                <span className="paw-glyph" aria-hidden />
              )}
              {t(label)}
              {id === "shortcuts" && shortcutProblem && (
                <>
                  <span className="nav-problem" aria-hidden />{" "}
                  <span className="visually-hidden">
                    {t("settings.sections.problem")}
                  </span>
                </>
              )}
            </a>
          ))}
        </nav>
      </aside>
      <form className="settings-form" onSubmit={onSubmit} noValidate>
        <div ref={content} className="settings-content">
          <div className="settings-page">
            {load.settingsUnreadable && (
              <p className="notice is-error" role="alert">
                {t("settings.unreadable")}
              </p>
            )}
            {shortcutProblem && section !== "shortcuts" && (
              <p className="notice is-error">
                {load.unavailable.length === 1
                  ? t("settings.shortcutProblem.one")
                  : t("settings.shortcutProblem.many", {
                      count: load.unavailable.length,
                    })}{" "}
                <a href="#shortcuts">{t("settings.shortcutProblem.show")}</a>
              </p>
            )}
            {load.droppedQuicklinks > 0 && (
              <p className="notice is-error" role="alert">
                {t("settings.quicklinks.dropped", {
                  count: load.droppedQuicklinks,
                })}
              </p>
            )}
            <ShownSection.Provider value={section}>
              <GeneralSection draft={draft} onChange={update} />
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
                translator={draft.translator}
                onTranslatorChange={(translator) =>
                  update((current) => ({ ...current, translator }))
                }
                onFieldValidity={setFieldValid}
              />
              <AboutSection />
            </ShownSection.Provider>
          </div>
        </div>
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
    </main>
  );
}
