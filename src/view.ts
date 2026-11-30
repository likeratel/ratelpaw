export type View = "panel" | "settings";

/** Which window this page is, from `index.html?view=…`. Defaults to the panel. */
export function viewFromSearch(search: string): View {
  return new URLSearchParams(search).get("view") === "settings"
    ? "settings"
    : "panel";
}
