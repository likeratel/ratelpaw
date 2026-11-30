import { useCallback } from "react";
import {
  MAX_DAYS_RANGE,
  MAX_ITEMS_RANGE,
  type ClipboardSettings,
  type Platform,
} from "../bridge";
import { t } from "../i18n";
import { ClearHistory } from "./ClearHistory";
import { ExcludedApps } from "./ExcludedApps";
import { NumberField } from "./NumberField";

interface ClipboardSectionProps {
  readonly clipboard: ClipboardSettings;
  readonly platform: Platform;
  readonly onChange: (change: Partial<ClipboardSettings>) => void;
  /** Changes the excluded apps from the latest list in the form. */
  readonly onExcludedAppsChange: (
    change: (apps: readonly string[]) => readonly string[],
  ) => void;
  readonly onFieldValidity: (field: string, valid: boolean) => void;
}

/** Recording, retention, excluded apps and clearing the history. */
export function ClipboardSection({
  clipboard,
  platform,
  onChange,
  onExcludedAppsChange,
  onFieldValidity,
}: ClipboardSectionProps) {
  const daysValidity = useCallback(
    (valid: boolean) => onFieldValidity("clipboard.maxDays", valid),
    [onFieldValidity],
  );
  const itemsValidity = useCallback(
    (valid: boolean) => onFieldValidity("clipboard.maxItems", valid),
    [onFieldValidity],
  );
  return (
    <section
      id="clipboard"
      className="settings-section"
      aria-labelledby="clipboard-heading"
    >
      <h2 id="clipboard-heading">{t("settings.clipboard")}</h2>
      <p className="section-hint">
        {t("settings.clipboard.hint", {
          days: clipboard.maxDays,
          items: clipboard.maxItems,
        })}
      </p>
      <label className="checkbox-field">
        <input
          type="checkbox"
          checked={clipboard.enabled}
          onChange={(event) => onChange({ enabled: event.target.checked })}
        />
        <span>{t("settings.clipboard.record")}</span>
      </label>
      <fieldset className="retention">
        <legend>{t("settings.clipboard.retention")}</legend>
        <NumberField
          label={t("settings.clipboard.maxDays")}
          value={clipboard.maxDays}
          range={MAX_DAYS_RANGE}
          onChange={(maxDays) => onChange({ maxDays })}
          onValidity={daysValidity}
        />
        <NumberField
          label={t("settings.clipboard.maxItems")}
          value={clipboard.maxItems}
          range={MAX_ITEMS_RANGE}
          onChange={(maxItems) => onChange({ maxItems })}
          onValidity={itemsValidity}
        />
      </fieldset>
      <ExcludedApps
        apps={clipboard.excludedApps}
        platform={platform}
        onChange={onExcludedAppsChange}
        onPendingChange={onFieldValidity}
      />
      <ClearHistory />
    </section>
  );
}
