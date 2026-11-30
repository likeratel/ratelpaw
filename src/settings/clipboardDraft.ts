import { charCount } from "../bridge/quicklink";
import { MAX_EXCLUDED_APP_CHARS, MAX_EXCLUDED_APPS } from "../bridge/types";
import type { MessageKey } from "../i18n";

/** Control characters (Unicode Cc), as the core refuses them. */
const CONTROL_CHARACTER = /[\u0000-\u001f\u007f-\u009f]/;
const WHOLE_NUMBER = /^\d+$/;

/** The whole number `text` holds if it is within `range`, else null. */
export function wholeNumberIn(
  text: string,
  range: { readonly min: number; readonly max: number },
): number | null {
  const trimmed = text.trim();
  if (!WHOLE_NUMBER.test(trimmed)) return null;
  const value = Number(trimmed);
  return value >= range.min && value <= range.max ? value : null;
}

export type ExcludedAppOutcome =
  | { readonly apps: readonly string[] }
  | { readonly problem: MessageKey; readonly app: string };

/**
 * `apps` with `raw` (trimmed) added at the end, or why it cannot be: the
 * core's rules (1–255 characters, no control characters, at most 100
 * entries), and no entry twice (the core compares case-insensitively).
 */
export function addExcludedApp(
  apps: readonly string[],
  raw: string,
): ExcludedAppOutcome {
  const app = raw.trim();
  if (
    app === "" ||
    charCount(app) > MAX_EXCLUDED_APP_CHARS ||
    CONTROL_CHARACTER.test(app)
  )
    return { problem: "settings.clipboard.excludedProblem.invalid", app };
  const folded = app.toLowerCase();
  if (apps.some((other) => other.toLowerCase() === folded))
    return { problem: "settings.clipboard.excludedProblem.duplicate", app };
  if (apps.length >= MAX_EXCLUDED_APPS)
    return { problem: "settings.clipboard.excludedProblem.full", app };
  return { apps: [...apps, app] };
}
