export type View = "panel" | "settings" | "permission";

const VIEWS: readonly View[] = ["panel", "settings", "permission"];

/** Which window this page is, from `index.html?view=…`. Defaults to the panel. */
export function viewFromSearch(search: string): View {
  const view = new URLSearchParams(search).get("view");
  return VIEWS.find((known) => known === view) ?? "panel";
}
