import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getVersion } from "@tauri-apps/api/app";
import { sayingClock, sayingVersion } from "../consoleStrip";

/**
 * The bar over the window in the dress "tiles" (`styles/22-tiles.css`), as a tiled desktop has one:
 * the day and the time in its middle, the version of Armarius at its end, both true. What is drawn
 * at its start is drawn by the stylesheet and says nothing. The time turns with the minute.
 */
export function TileBar() {
  const { i18n } = useTranslation();
  const [version, setVersion] = useState("");
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    let gone = false;
    // (outside the application window, in the preview, there is no version: the time alone)
    getVersion().then(
      (v) => !gone && setVersion(v),
      () => {},
    );
    return () => {
      gone = true;
    };
  }, []);
  useEffect(() => {
    // (a little after the minute turns)
    const timer = window.setTimeout(() => setNow(new Date()), 60_000 - (now.getTime() % 60_000) + 50);
    // (a computer that slept: looked at again when the window is)
    const looked = () => setNow(new Date());
    window.addEventListener("focus", looked);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("focus", looked);
    };
  }, [now]);
  return (
    <div className="tile-bar">
      <span className="tile-bar-spaces" aria-hidden="true" />
      <time>{sayingClock(now, i18n.language)}</time>
      <span className="tile-bar-version" dir="ltr">
        {version ? sayingVersion(version) : null}
      </span>
    </div>
  );
}
