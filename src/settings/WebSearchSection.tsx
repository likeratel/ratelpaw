import { useEffect, useId } from "react";
import {
  MAX_QUICKLINK_URL,
  SEARCH_ENGINES,
  TRANSLATORS,
  webTemplateProblem,
  type SearchEngine,
  type Translator,
  type WebSearchSettings,
} from "../bridge";
import { t, type MessageKey } from "../i18n";

/** `setFieldValid` key of the custom search URL. */
const CUSTOM_URL_FIELD = "webSearch.customUrl";

const ENGINE_LABELS: Readonly<Record<SearchEngine, MessageKey>> = {
  google: "settings.webSearch.engine.google",
  naver: "settings.webSearch.engine.naver",
  duckDuckGo: "settings.webSearch.engine.duckDuckGo",
  bing: "settings.webSearch.engine.bing",
  custom: "settings.webSearch.engine.custom",
  off: "settings.webSearch.engine.off",
};

const TRANSLATOR_LABELS: Readonly<Record<Translator, MessageKey>> = {
  google: "settings.translator.google",
  papago: "settings.translator.papago",
  deepl: "settings.translator.deepl",
};

type Problem = NonNullable<ReturnType<typeof webTemplateProblem>>;

const PROBLEMS: Readonly<Record<Problem, MessageKey>> = {
  empty: "settings.webSearch.problem.empty",
  length: "settings.webSearch.problem.length",
  spaces: "settings.quicklinks.problem.spaces",
  scheme: "settings.webSearch.problem.scheme",
  host: "settings.quicklinks.problem.host",
  invalid: "settings.quicklinks.problem.invalid",
  query: "settings.webSearch.problem.query",
};

/** Inputs limit UTF-16 units; the rules count characters (up to two units). */
const UNITS_PER_CHARACTER = 2;

interface WebSearchSectionProps {
  readonly webSearch: WebSearchSettings;
  readonly onChange: (webSearch: WebSearchSettings) => void;
  /** Whether the custom URL can be saved; Save waits until it can. */
  readonly onFieldValidity: (field: string, valid: boolean) => void;
  /** The site `tr <text>` opens. */
  readonly translator: Translator;
  readonly onTranslatorChange: (translator: Translator) => void;
}

/**
 * The engine of the panel's web search items, or Off. A custom engine is
 * a URL template with {query}, held to the quicklink rules (http and https
 * only). The custom URL stays in the form while another engine is chosen.
 * Also the site that translates `tr <text>`.
 */
export function WebSearchSection({
  webSearch,
  onChange,
  onFieldValidity,
  translator,
  onTranslatorChange,
}: WebSearchSectionProps) {
  const engineId = useId();
  const translatorId = useId();
  const urlId = useId();
  const problemId = `${urlId}-problem`;
  const custom = webSearch.engine === "custom";
  const problem = custom ? webTemplateProblem(webSearch.customUrl) : null;

  useEffect(() => {
    onFieldValidity(CUSTOM_URL_FIELD, problem === null);
  }, [onFieldValidity, problem]);
  // A field that goes away must not keep the form from saving.
  useEffect(
    () => () => onFieldValidity(CUSTOM_URL_FIELD, true),
    [onFieldValidity],
  );

  return (
    <section
      id="web-search"
      className="settings-section"
      aria-labelledby="web-search-heading"
    >
      <h2 id="web-search-heading">{t("settings.webSearch")}</h2>
      <p className="section-hint">{t("settings.webSearch.hint")}</p>
      <div className="inline-form">
        <div className="number-field">
          <label htmlFor={engineId}>{t("settings.webSearch.engine")}</label>
          <select
            id={engineId}
            value={webSearch.engine}
            onChange={(event) =>
              onChange({
                ...webSearch,
                engine: event.target.value as SearchEngine,
              })
            }
          >
            {SEARCH_ENGINES.map((engine) => (
              <option key={engine} value={engine}>
                {t(ENGINE_LABELS[engine])}
              </option>
            ))}
          </select>
        </div>
        {custom && (
          <div className="number-field grow-field">
            <label htmlFor={urlId}>{t("settings.webSearch.customUrl")}</label>
            <input
              id={urlId}
              type="text"
              spellCheck={false}
              autoComplete="off"
              maxLength={MAX_QUICKLINK_URL * UNITS_PER_CHARACTER}
              placeholder="https://example.com/search?q={query}"
              value={webSearch.customUrl}
              aria-invalid={problem === null ? undefined : true}
              aria-describedby={problem === null ? undefined : problemId}
              onChange={(event) =>
                onChange({ ...webSearch, customUrl: event.target.value })
              }
            />
          </div>
        )}
      </div>
      {problem !== null && (
        <p id={problemId} className="field-error" role="alert">
          {t(PROBLEMS[problem])}
        </p>
      )}
      <p className="section-hint">{t("settings.translator.hint")}</p>
      <div className="inline-form">
        <div className="number-field">
          <label htmlFor={translatorId}>{t("settings.translator")}</label>
          <select
            id={translatorId}
            value={translator}
            onChange={(event) =>
              onTranslatorChange(event.target.value as Translator)
            }
          >
            {TRANSLATORS.map((site) => (
              <option key={site} value={site}>
                {t(TRANSLATOR_LABELS[site])}
              </option>
            ))}
          </select>
        </div>
      </div>
    </section>
  );
}
