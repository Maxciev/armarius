// @vitest-environment jsdom
// The question asked before something that cannot be taken back lightly: drawn by the window itself
// in every theme, answered by its buttons, Escape a no; the system's own box only where the window
// draws nothing. And the line a dress writes over a page's title.
import "./testing/window";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { describe, expect, it } from "vitest";
import { Confirming } from "./components/Confirming";
import { confirmFirst, titleOf } from "./dialogs";
import { answer, questionAsked } from "./testing/question";
import "./i18n";
import { sayingDay, sayingVersion } from "./consoleStrip";

describe("a question before something is taken away", () => {
  it("is drawn with its words, and waits for the button pressed", async () => {
    const user = userEvent.setup();
    render(<Confirming />);
    let said: boolean | null = null;
    act(() => void confirmFirst("Remove “Mort” from your library? Its folder goes to the bin.", { yes: "Remove", no: "Cancel", danger: true }).then((yes) => (said = yes)));
    expect(await questionAsked()).toEqual({ says: "Remove “Mort” from your library? Its folder goes to the bin.", buttons: ["Cancel", "Remove"] });
    // what it takes away is not one Enter away
    expect(document.activeElement?.textContent).toBe("Cancel");
    expect(said).toBeNull();
    await answer(user, "Remove");
    expect(said).toBe(true);
  });

  it("takes Escape for a no, and asks one question after the other", async () => {
    const user = userEvent.setup();
    render(<Confirming />);
    const said: boolean[] = [];
    act(() => {
      for (const message of ["Convert it?", "Convert it?", "Send it?"]) void confirmFirst(message).then((yes) => said.push(yes));
    });
    expect((await questionAsked()).says).toBe("Convert it?");
    expect(document.activeElement?.textContent).toBe("Yes");
    await user.keyboard("{Escape}");
    expect(document.activeElement?.textContent).toBe("Yes");
    await user.keyboard("{Enter}");
    expect((await questionAsked()).says).toBe("Send it?");
    await user.keyboard("{Escape}");
    expect(said).toEqual([false, true, false]);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("does nothing when what draws it goes, and asks the system's box where nothing draws it", async () => {
    const { unmount } = render(<Confirming />);
    let left: Promise<boolean>;
    act(() => void (left = confirmFirst("Send it?")));
    unmount();
    expect(await left!).toBe(false);
    const asked: unknown[] = [];
    mockIPC((cmd, args) => (asked.push([cmd, (args as { message?: string }).message]), "Yes"));
    expect(await confirmFirst("Send it?")).toBe(true);
    expect(asked).toEqual([["plugin:dialog|message", "Send it?"]]);
  });

  it("has its first sentence for a title, a question mark in a book's title aside", () => {
    expect(titleOf("Retirer « Qui ? » de la liste ? Rien n’est effacé.")).toEqual(["Retirer « Qui ? » de la liste ?", "Rien n’est effacé."]);
    expect(titleOf("„Wer?“ entfernen? Der Ordner bleibt.")).toEqual(["„Wer?“ entfernen?", "Der Ordner bleibt."]);
    expect(titleOf("「誰？」を削除しますか？元に戻せません。")).toEqual(["「誰？」を削除しますか？", "元に戻せません。"]);
    expect(titleOf("Two books will be converted. Convert them?")).toEqual(["Two books will be converted. Convert them?", ""]);
  });
});

describe("the version and the day over a page's title", () => {
  it("are short, in the order of the language", () => {
    expect(["1.0.0", "0.9.1", "1.2.0"].map(sayingVersion)).toEqual(["V1.0", "V0.9.1", "V1.2"]);
    const day = new Date(2026, 11, 21);
    expect(["fr", "de", "en", "ja", "ar", "he"].map((language) => sayingDay(day, language))).toEqual(["21-12-2026", "21-12-2026", "12-21-2026", "2026-12-21", "21-12-2026", "21-12-2026"]);
  });
});
