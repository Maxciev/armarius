// first: the interface's choices kept under the old name are moved before anything reads them
import "./oldNames";
import React from "react";
import ReactDOM from "react-dom/client";
// the titles' typeface, the same on every system: Literata at 600, each script's file read only
// when its letters show (22 kB for Latin); Chinese, Japanese, Korean, Arabic and Hebrew keep the system's
import "@fontsource/literata/600.css";
import { languageReady } from "./i18n";
import App from "./App";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { installDevMock } from "./devMock";
import { applyTheme, storedTheme } from "./theme";
import { applyDesign, storedDesign } from "./design";
import { decodeAvifWhenAsked } from "./avif";
import { forgetEarlyFrame } from "./frame";
import { holdPinch } from "./pinch";

// before the first drawing, so the window does not flash in the other theme (`index.html` painted
// the frame in the colours last shown meanwhile: they give way to the theme's own)
forgetEarlyFrame();
applyTheme(storedTheme());
applyDesign(storedDesign());
// (two fingers spread on a touchpad are for what reads them: the reader, a wall of covers)
holdPinch();

if (import.meta.env.DEV) installDevMock();

// a cover in AVIF, which Armarius cannot read itself, is decoded here whenever it asks
void decodeAvifWhenAsked().catch(() => {});

// (drawn once the words of the language shown are there: at once in English, the moment its own
// file is read in another; the frame of `index.html` stays until then)
void languageReady.then(() =>
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      <ErrorBoundary>
        <App />
      </ErrorBoundary>
    </React.StrictMode>,
  ),
);
