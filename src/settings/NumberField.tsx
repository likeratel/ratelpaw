import { useEffect, useId, useState } from "react";
import { t } from "../i18n";
import { wholeNumberIn } from "./clipboardDraft";
import { SettingsRow } from "./layout";

interface NumberFieldProps {
  readonly label: string;
  readonly value: number;
  readonly range: { readonly min: number; readonly max: number };
  readonly onChange: (value: number) => void;
  /** Whether the text typed is a valid value; saving waits until it is. */
  readonly onValidity: (valid: boolean) => void;
}

/**
 * A whole number in `range`. The text may be invalid while typing; the
 * value only changes to valid numbers, and the field says what it needs.
 */
export function NumberField({
  label,
  value,
  range,
  onChange,
  onValidity,
}: NumberFieldProps) {
  const id = useId();
  const problemId = `${id}-problem`;
  const [text, setText] = useState(String(value));
  const valid = wholeNumberIn(text, range) !== null;

  // Another window saved, or the form was saved: show the new value unless
  // the text already means it.
  useEffect(() => {
    setText((current) =>
      wholeNumberIn(current, range) === value ? current : String(value),
    );
  }, [value, range]);

  useEffect(() => {
    onValidity(valid);
  }, [onValidity, valid]);

  // A field that goes away must not keep the form from saving.
  useEffect(() => () => onValidity(true), [onValidity]);

  return (
    <SettingsRow
      label={<label htmlFor={id}>{label}</label>}
      control={
        <input
          id={id}
          type="number"
          inputMode="numeric"
          min={range.min}
          max={range.max}
          step={1}
          value={text}
          aria-invalid={valid ? undefined : true}
          aria-describedby={valid ? undefined : problemId}
          onChange={(event) => {
            const next = event.target.value;
            setText(next);
            const parsed = wholeNumberIn(next, range);
            if (parsed !== null) onChange(parsed);
          }}
        />
      }
      messages={
        !valid && (
          <p id={problemId} className="field-error" role="alert">
            {t("settings.clipboard.numberProblem", {
              min: range.min,
              max: range.max,
            })}
          </p>
        )
      }
    />
  );
}
