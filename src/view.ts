export type View = "panel" | "settings" | "permission";

const VIEWS: readonly View[] = ["panel", "settings", "permission"];

/** Which window this page is, from `index.html?view=…`. Defaults to the panel. */
export function viewFromSearch(search: string): View {
  const view = new URLSearchParams(search).get("view");
  return VIEWS.find((known) => known === view) ?? "panel";
}

/** Which permission notice a `permission` page is. */
export type PermissionKind = "accessibility" | "bookmarks";

const PERMISSION_KINDS: readonly PermissionKind[] = [
  "accessibility",
  "bookmarks",
];

/**
 * The notice a `permission` page shows, from `…&kind=…`. Defaults to the
 * Accessibility notice, whose URL has no kind.
 */
export function permissionKindFromSearch(search: string): PermissionKind {
  const kind = new URLSearchParams(search).get("kind");
  return PERMISSION_KINDS.find((known) => known === kind) ?? "accessibility";
}
