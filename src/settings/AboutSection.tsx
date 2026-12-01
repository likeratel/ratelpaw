import { t } from "../i18n";

/** The app's version, purpose and license. */
export function AboutSection() {
  return (
    <section
      id="about"
      className="settings-section"
      aria-labelledby="about-heading"
    >
      <h2 id="about-heading">{t("settings.about")}</h2>
      <p className="about-version">
        <strong>{t("app.name")}</strong>{" "}
        {t("settings.about.version", { version: __APP_VERSION__ })}
      </p>
      <p className="section-hint">{t("settings.about.description")}</p>
      <p className="section-hint">
        {t("settings.about.license")} · {t("settings.about.copyright")}
      </p>
      <p className="section-hint">{t("settings.about.font")}</p>
    </section>
  );
}
