// Settings › My library: the name of this computer, which the library's other computers say when a
// book opens there at the page reached here (docs/READER.md, "This computer").

import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { errorMessage } from "../library";
import { sayFailed } from "../messages";

/** This computer, as `folder/computers.rs` says it: the system's name for it until one is given. */
interface Computer {
  id: string;
  name: string;
}

export function ThisComputer() {
  const { t } = useTranslation();
  const [name, setName] = useState<string | null>(null);
  const [typed, setTyped] = useState<string | null>(null);
  useEffect(() => {
    let gone = false;
    invoke<Computer>("computer").then(
      (found) => !gone && setName(found.name),
      (e: unknown) => console.error("this computer", e),
    );
    return () => {
      gone = true;
    };
  }, []);
  if (name === null) return null;
  // Saved when the field is left or Enter is pressed; what is refused is put back.
  const save = async () => {
    if (typed !== null && typed.trim() !== name) {
      try {
        setName((await invoke<Computer>("set_computer_name", { name: typed })).name);
      } catch (e) {
        sayFailed(errorMessage(e));
      }
    }
    setTyped(null);
  };
  return (
    <section className="panel settings" aria-labelledby="t-computer">
      <h2 id="t-computer">{t("settings.computer.title")}</h2>
      <p id="computer-hint" className="muted">
        {t("settings.computer.hint")}
      </p>
      <label className="owner-field address-field">
        <span className="muted small">{t("settings.computer.name")}</span>
        <input
          type="text"
          dir="auto"
          value={typed ?? name}
          // (as long as the Rust keeps)
          maxLength={60}
          autoComplete="off"
          aria-describedby="computer-hint"
          onChange={(e) => setTyped(e.currentTarget.value)}
          onBlur={() => void save()}
          onKeyDown={(e) => {
            if (e.key === "Enter") e.currentTarget.blur();
          }}
        />
      </label>
    </section>
  );
}
