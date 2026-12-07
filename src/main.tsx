import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { Island } from "./island/Island";
import { SettingsApp } from "./settings/SettingsApp";
import "./styles.css";
import "./v2/v2.css";

// One bundle, two windows: the Settings window loads index.html#settings.
const isSettings = location.hash === "#settings";

createRoot(document.getElementById("root")!).render(
  <StrictMode>{isSettings ? <SettingsApp /> : <Island />}</StrictMode>,
);
