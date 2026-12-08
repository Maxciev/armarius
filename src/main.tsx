// first: the interface's choices kept under the old name are moved before anything reads them
import "./oldNames";
import React from "react";
import ReactDOM from "react-dom/client";
import "./i18n";
import App from "./App";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { installDevMock } from "./devMock";
import { applyTheme, storedTheme } from "./theme";
import { applyDesign, storedDesign } from "./design";
import { decodeAvifWhenAsked } from "./avif";

// before the first drawing, so the window does not flash in the other theme
applyTheme(storedTheme());
applyDesign(storedDesign());

if (import.meta.env.DEV) installDevMock();

// a cover in AVIF, which Armarius cannot read itself, is decoded here whenever it asks
void decodeAvifWhenAsked().catch(() => {});

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>
      <App />
    </ErrorBoundary>
  </React.StrictMode>,
);
