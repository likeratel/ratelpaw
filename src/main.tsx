import { StrictMode, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { locale } from "./i18n";
import { PanelApp } from "./panel/PanelApp";
import { SettingsApp } from "./settings/SettingsApp";
import { viewFromSearch } from "./view";
import "pretendard/dist/web/variable/pretendardvariable-dynamic-subset.css";
import "./styles/base.css";
import "./styles/panel.css";
import "./styles/settings.css";

const view = viewFromSearch(window.location.search);
document.documentElement.lang = locale;
document.documentElement.dataset.view = view;

const root = document.getElementById("root");
if (!root) throw new Error("Missing #root element");

const app: ReactNode = view === "settings" ? <SettingsApp /> : <PanelApp />;
createRoot(root).render(<StrictMode>{app}</StrictMode>);
