import { RotateCcw, X } from "lucide-react";
import { useId, useState, type KeyboardEvent, type ReactNode } from "react";
import type { Platform } from "../bridge";
import { t, type MessageKey } from "../i18n";
import { acceleratorFromEvent, formatAccelerator } from "./accelerator";

interface ShortcutFieldProps {
  /** The field's name, complete without the group's title. */
  readonly label: string;
  /** What the row shows, under its group's title; part of `label`. */
  readonly shortLabel: string;
  readonly value: string;
  /** What "Reset" puts back. */
  readonly defaultValue: string;
  readonly platform: Platform;
  readonly onChange: (value: string) => void;
  /** Id of an element that explains a problem with the saved shortcut. */
  readonly problemId?: string;
  /** That explanation, shown under the row. */
  readonly problem?: ReactNode;
}

const HINTS: Readonly<Record<"needsModifier" | "unsupported", MessageKey>> = {
  needsModifier: "settings.shortcut.needsModifier",
  unsupported: "settings.shortcut.unsupported",
};

const ICON_SIZE = 14;

function isPlainTab(event: KeyboardEvent): boolean {
  return (
    event.key === "Tab" && !event.metaKey && !event.ctrlKey && !event.altKey
  );
}

/**
 * Records a key combination as a Tauri accelerator when focused. Keys are
 * read by physical position, so recording works with Korean input on.
 */
export function ShortcutField({
  label,
  shortLabel,
  value,
  defaultValue,
  platform,
  onChange,
  problemId,
  problem,
}: ShortcutFieldProps) {
  const resetLabel =
    defaultValue === ""
      ? t("settings.shortcut.resetDisabled", { name: label })
      : t("settings.shortcut.reset", {
          name: label,
          shortcut: formatAccelerator(defaultValue, platform),
        });
  const id = useId();
  const [recording, setRecording] = useState(false);
  const [hint, setHint] = useState<MessageKey | null>(null);
  const hintId = `${id}-hint`;
  const describedBy =
    [hint ? hintId : null, problemId ?? null]
      .filter((part): part is string => part !== null)
      .join(" ") || undefined;

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (isPlainTab(event)) return;
    event.preventDefault();
    const result = acceleratorFromEvent(event, platform);
    if (result.kind === "pending") return;
    if (result.kind === "ok") {
      setHint(null);
      onChange(result.accelerator);
      return;
    }
    setHint(HINTS[result.kind]);
  };

  return (
    <div className="settings-row">
      <div className="row-label">
        <label htmlFor={id}>{shortLabel}</label>
      </div>
      <div className="row-control">
        <input
          id={id}
          className="shortcut-input"
          aria-label={label}
          readOnly
          value={formatAccelerator(value, platform)}
          data-accelerator={value}
          placeholder={t(
            recording
              ? "settings.shortcut.recording"
              : "settings.shortcut.disabled",
          )}
          aria-describedby={describedBy}
          aria-invalid={hint || problemId ? true : undefined}
          onKeyDown={handleKeyDown}
          onFocus={() => setRecording(true)}
          onBlur={() => {
            setRecording(false);
            setHint(null);
          }}
        />
        <button
          type="button"
          className="icon-button"
          aria-label={t("settings.shortcut.clear", { name: label })}
          title={t("settings.shortcut.clear", { name: label })}
          disabled={value === ""}
          onClick={() => onChange("")}
        >
          <X size={ICON_SIZE} aria-hidden />
        </button>
        <button
          type="button"
          className="icon-button"
          aria-label={resetLabel}
          title={resetLabel}
          disabled={value === defaultValue}
          onClick={() => {
            setHint(null);
            onChange(defaultValue);
          }}
        >
          <RotateCcw size={ICON_SIZE} aria-hidden />
        </button>
      </div>
      {hint && (
        <p id={hintId} className="field-error" role="alert">
          {t(hint)}
        </p>
      )}
      {problem}
    </div>
  );
}
