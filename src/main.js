import { mount } from "svelte";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./app.css";
import Widget from "./Widget.svelte";
import Popup from "./Popup.svelte";
import Settings from "./Settings.svelte";
import Welcome from "./Welcome.svelte";
import Capture from "./Capture.svelte";

const label = getCurrentWindow().label;
const view = label.startsWith("popup") ? "popup" : label === "settings" ? "settings" : label === "welcome" ? "welcome" : label === "capture" ? "capture" : "widget";
document.documentElement.classList.add(view);
const Comp = { popup: Popup, settings: Settings, welcome: Welcome, capture: Capture, widget: Widget }[view];
export default mount(Comp, { target: document.getElementById("app") });

// Manual theme (system/light/dark) for popup and settings.
if (view !== "widget" && view !== "capture") {
  invoke("get_theme").then((t) => {
    if (t !== "system") document.documentElement.dataset.theme = t;
  }).catch(() => {});
}
