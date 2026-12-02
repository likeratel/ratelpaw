import { useId } from "react";
import { LANGUAGES, type Language, type Settings } from "../bridge";
import { t } from "../i18n";
import { inputSourceOptions } from "./inputSourceOptions";
import { SettingsBlock, SettingsRow, SettingsSection } from "./layout";
import { useInputSources } from "./useInputSources";

/**
 * Each language's own name, the same whatever language the window shows,
 * so the user can find theirs. "System" is worded in the current language.
 */
const LANGUAGE_NAMES: Readonly<Record<Exclude<Language, "system">, string>> = {
  en: "English",
  ko: "한국어",
};

/** `<select>` value of "Don't change" (no id is empty). */
const NO_INPUT_SOURCE = "";

interface GeneralSectionProps {
  readonly draft: Settings;
  readonly onChange: (change: (current: Settings) => Settings) => void;
}

/** Launch at login, the language, and the panel's input source. */
export function GeneralSection({ draft, onChange }: GeneralSectionProps) {
  const loginId = useId();
  const languageId = useId();
  const inputSourceId = useId();
  const goneId = `${inputSourceId}-gone`;
  const list = useInputSources();
  const { sources, gone } = inputSourceOptions(list, draft.inputSource);

  return (
    <SettingsSection id="general" title={t("settings.general")}>
      <SettingsBlock>
        <div className="settings-group">
          <SettingsRow
            label={
              <label htmlFor={loginId}>{t("settings.launchAtLogin")}</label>
            }
            control={
              <input
                id={loginId}
                type="checkbox"
                className="switch"
                checked={draft.launchAtLogin}
                onChange={(event) => {
                  const launchAtLogin = event.target.checked;
                  onChange((current) => ({ ...current, launchAtLogin }));
                }}
              />
            }
          />
          <SettingsRow
            label={<label htmlFor={languageId}>{t("settings.language")}</label>}
            control={
              <select
                id={languageId}
                value={draft.language}
                onChange={(event) => {
                  const language = event.target.value as Language;
                  onChange((current) => ({ ...current, language }));
                }}
              >
                {LANGUAGES.map((language) =>
                  language === "system" ? (
                    <option key={language} value={language}>
                      {t("settings.language.system")}
                    </option>
                  ) : (
                    <option key={language} value={language} lang={language}>
                      {LANGUAGE_NAMES[language]}
                    </option>
                  ),
                )}
              </select>
            }
          />
          <SettingsRow
            label={
              <label htmlFor={inputSourceId}>{t("settings.inputSource")}</label>
            }
            control={
              <select
                id={inputSourceId}
                value={draft.inputSource ?? NO_INPUT_SOURCE}
                aria-describedby={gone === null ? undefined : goneId}
                aria-invalid={gone === null ? undefined : true}
                onChange={(event) => {
                  const value = event.target.value;
                  const inputSource = value === NO_INPUT_SOURCE ? null : value;
                  onChange((current) => ({ ...current, inputSource }));
                }}
              >
                <option value={NO_INPUT_SOURCE}>
                  {t("settings.inputSource.none")}
                </option>
                {sources.map((source) => (
                  <option key={source.id} value={source.id}>
                    {source.id === gone
                      ? t("settings.inputSource.goneOption", { id: source.id })
                      : source.name}
                  </option>
                ))}
              </select>
            }
            messages={
              <>
                {gone !== null && (
                  <p id={goneId} className="field-error" role="alert">
                    {t("settings.inputSource.gone")}
                  </p>
                )}
                {list.status === "error" && (
                  <p className="field-error" role="alert">
                    {t("settings.inputSource.loadFailed")}
                  </p>
                )}
                {list.status === "ready" && list.sources.length === 0 && (
                  <p className="row-note">{t("settings.inputSource.empty")}</p>
                )}
              </>
            }
          />
        </div>
      </SettingsBlock>
    </SettingsSection>
  );
}
