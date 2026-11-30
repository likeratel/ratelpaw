import type { Settings } from "../bridge";

type Json = unknown;

function isRecord(value: Json): value is Record<string, Json> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function same(a: Json, b: Json): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/**
 * Field by field: what the user has not edited (`draft` still equals
 * `oldSaved`) follows `newSaved`; an edit is kept. Lists, such as excluded
 * apps, count as one field.
 */
function rebase(draft: Json, oldSaved: Json, newSaved: Json): Json {
  if (isRecord(draft) && isRecord(oldSaved) && isRecord(newSaved)) {
    const merged: Record<string, Json> = {};
    for (const key of Object.keys(newSaved))
      merged[key] =
        key in draft
          ? rebase(draft[key], oldSaved[key], newSaved[key])
          : newSaved[key];
    return merged;
  }
  return same(draft, oldSaved) ? newSaved : draft;
}

/**
 * The form after another window saved `newSaved` while the form held
 * `draft`, edited from `oldSaved`: the unsaved edits stay, everything else
 * (such as recording paused from the panel) is taken from the new save, so
 * saving the form later does not undo it.
 */
export function rebaseDraft(
  draft: Settings,
  oldSaved: Settings,
  newSaved: Settings,
): Settings {
  return rebase(draft, oldSaved, newSaved) as Settings;
}
