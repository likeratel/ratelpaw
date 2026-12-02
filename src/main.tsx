import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { bridge } from "./bridge";
import { currentLocale, setLanguage, subscribeLocale, useLocale } from "./i18n";
import { PanelApp } from "./panel/PanelApp";
import { PermissionApp } from "./permission/PermissionApp";
import { SettingsApp } from "./settings/SettingsApp";
import { followLanguage } from "./shared/followLanguage";
import { permissionKindFromSearch, viewFromSearch } from "./view";
import "pretendard/dist/web/variable/pretendardvariable-dynamic-subset.css";
import "./styles/base.css";
import "./styles/panel.css";
import "./styles/settings.css";
import "./styles/permission.css";

const view = viewFromSearch(window.location.search);
document.documentElement.lang = currentLocale();
document.documentElement.dataset.view = view;
subscribeLocale(() => {
  document.documentElement.lang = currentLocale();
});
followLanguage(bridge, setLanguage);

const root = document.getElementById("root");
if (!root) throw new Error("Missing #root element");

/** Renders the whole page again when the language changes. */
function Root() {
  useLocale();
  switch (view) {
    case "settings":
      return <SettingsApp />;
    case "permission":
      return (
        <PermissionApp
          kind={permissionKindFromSearch(window.location.search)}
        />
      );
    case "panel":
      return <PanelApp />;
  }
}

createRoot(root).render(
  <StrictMode>
    <Root />
  </StrictMode>,
);
