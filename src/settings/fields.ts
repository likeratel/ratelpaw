/** `setFieldValid` keys for sub-forms with an entry not yet added. */
export const PENDING_PREFIX = "pending:";

/** The `setFieldValid` keys of the form's fields and sub-forms. */
export const FIELD_KEYS = {
  maxDays: "clipboard.maxDays",
  maxItems: "clipboard.maxItems",
  customUrl: "webSearch.customUrl",
  excludedAppPending: `${PENDING_PREFIX}excludedApp`,
  quicklinkPending: `${PENDING_PREFIX}quicklink`,
} as const;
