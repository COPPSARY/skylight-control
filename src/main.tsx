import { native } from "./api";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { OsdView } from "./Osd";
import "./app.css";
import "./workspace.css";

// The same bundle serves the panel and the hotkey indicator window (#osd).
const osd = location.hash === "#osd";
if (!native && !osd) document.documentElement.classList.add("preview-page");
if (osd) document.documentElement.classList.add("osd-page");

createRoot(document.getElementById("root")!).render(<StrictMode>{osd ? <OsdView /> : <App />}</StrictMode>);
