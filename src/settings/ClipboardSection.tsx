import { useCallback, useId } from "react";
import {
  MAX_DAYS_RANGE,
  MAX_ITEMS_RANGE,
  type ClipboardSettings,
  type Platform,
} from "../bridge";
import { t } from "../i18n";
import { ClearHistory } from "./ClearHistory";
import { ExcludedApps } from "./ExcludedApps";
import { FIELD_KEYS } from "./fields";
import { SettingsBlock, SettingsRow, SettingsSection } from "./layout";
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
  const recordId = useId();
  const daysValidity = useCallback(
    (valid: boolean) => onFieldValidity(FIELD_KEYS.maxDays, valid),
    [onFieldValidity],
  );
  const itemsValidity = useCallback(
    (valid: boolean) => onFieldValidity(FIELD_KEYS.maxItems, valid),
    [onFieldValidity],
  );
  return (
    <SettingsSection id="clipboard" title={t("settings.clipboard")}>
      <SettingsBlock>
        <div className="settings-group">
          <SettingsRow
            label={
              <label htmlFor={recordId}>{t("settings.clipboard.record")}</label>
            }
            control={
              <input
                id={recordId}
                type="checkbox"
                className="switch"
                checked={clipboard.enabled}
                onChange={(event) =>
                  onChange({ enabled: event.target.checked })
                }
              />
            }
          />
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
        </div>
      </SettingsBlock>
      <ExcludedApps
        apps={clipboard.excludedApps}
        platform={platform}
        onChange={onExcludedAppsChange}
        onPendingChange={onFieldValidity}
      />
      <SettingsBlock>
        <ClearHistory />
      </SettingsBlock>
    </SettingsSection>
  );
}
