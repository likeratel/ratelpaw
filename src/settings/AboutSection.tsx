import { t } from "../i18n";
import { SettingsBlock, SettingsRow, SettingsSection } from "./layout";

/** The app's version and license. */
export function AboutSection() {
  return (
    <SettingsSection id="about" title={t("settings.about")}>
      <SettingsBlock>
        <div className="settings-group">
          <SettingsRow
            label={<strong>{t("app.name")}</strong>}
            control={
              <span className="row-value">
                {t("settings.about.version", { version: __APP_VERSION__ })}
              </span>
            }
          />
          <SettingsRow
            label={t("settings.about.license")}
            control={
              <span className="row-value">{t("settings.about.copyright")}</span>
            }
            wide
          />
          <SettingsRow
            label={
              <span className="row-muted">{t("settings.about.font")}</span>
            }
          />
        </div>
      </SettingsBlock>
    </SettingsSection>
  );
}
