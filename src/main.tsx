// first: the interface's choices kept under the old name are moved before anything reads them
import "./oldNames";
import React from "react";
import ReactDOM from "react-dom/client";
import "./i18n";
import App from "./App";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { installDevMock } from "./devMock";
import { applyTheme, storedTheme } from "./theme";

// before the first drawing, so the window does not flash in the other theme
applyTheme(storedTheme());

if (import.meta.env.DEV) installDevMock();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>
      <App />
    </ErrorBoundary>
  </React.StrictMode>,
);
