import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getVersion } from "@tauri-apps/api/app";
import { sayingDay, sayingVersion } from "../consoleStrip";

/**
 * The strip over the page in the dress "grid" (`styles/20-grid.css`): the version of Armarius and
 * today's date, both true. The date turns at midnight in a window left open.
 */
export function ConsoleStrip() {
  const { i18n } = useTranslation();
  const [version, setVersion] = useState("");
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    let gone = false;
    // (outside the application window, in the preview, there is no version: the date alone)
    getVersion().then(
      (v) => !gone && setVersion(v),
      () => {},
    );
    return () => {
      gone = true;
    };
  }, []);
  useEffect(() => {
    const midnight = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
    const timer = window.setTimeout(() => setNow(new Date()), Math.max(1000, midnight.getTime() - Date.now()));
    // (a computer that slept through it: looked at again when the window is)
    const looked = () => new Date().toDateString() !== now.toDateString() && setNow(new Date());
    window.addEventListener("focus", looked);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("focus", looked);
    };
  }, [now]);
  return (
    <p className="console-strip" dir="ltr">
      {version ? (
        <>
          {sayingVersion(version)}
          <span aria-hidden="true">{"  //  "}</span>
        </>
      ) : null}
      <time>{sayingDay(now, i18n.language)}</time>
    </p>
  );
}
