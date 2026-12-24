import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./app/App";
import { reloadWhenReplaced } from "./app/upToDate";
import "./index.css";

const root = document.getElementById("root");
if (!root) throw new Error("L'élément #root manque dans index.html.");
reloadWhenReplaced();
createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
