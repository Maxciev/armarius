// @vitest-environment jsdom
// One dialog for every window over the page (session 56 of the audit): the focus goes in, stays
// in, comes back; Escape closes it and only it; its title names it. And the five dialogs that
// each kept the focus their own way use it.
import "./testing/window";
import { readFileSync } from "node:fs";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Dialog } from "./components/Dialog";

function Opener({ inner = false }: { inner?: boolean }) {
  const [open, setOpen] = useState(false);
  const [second, setSecond] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Open
      </button>
      <button type="button">Beside</button>
      {open ? (
        <Dialog as="form" className="panel" labelledBy="title" first="input" onClose={() => setOpen(false)} onSubmit={(e) => e.preventDefault()}>
          <h2 id="title">Rename the tag</h2>
          <input aria-label="Name" />
          <button type="button" disabled>
            Not now
          </button>
          {inner ? (
            <button type="button" onClick={() => setSecond(true)}>
              Look closer
            </button>
          ) : null}
          <button type="submit">Rename</button>
          {second ? (
            <Dialog className="viewer" veil={false} label="The cover" first="button" onClose={() => setSecond(false)}>
              <button type="button">Close</button>
            </Dialog>
          ) : null}
        </Dialog>
      ) : null}
    </>
  );
}

describe("a dialog", () => {
  it("is named by its title, takes the focus, keeps it in going round, and gives it back on Escape", async () => {
    const user = userEvent.setup();
    let heard = 0;
    const listen = (e: KeyboardEvent) => e.key === "Escape" && heard++;
    window.addEventListener("keydown", listen);
    render(<Opener />);
    await user.click(screen.getByRole("button", { name: "Open" }));

    const dialog = screen.getByRole("dialog", { name: "Rename the tag" });
    expect(dialog.getAttribute("aria-modal")).toBe("true");
    expect(document.activeElement).toBe(screen.getByRole("textbox", { name: "Name" }));
    // round, the button that cannot be pressed passed over, both ways
    await user.tab();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Rename" }));
    await user.tab();
    expect(document.activeElement).toBe(screen.getByRole("textbox", { name: "Name" }));
    await user.tab({ shift: true });
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Rename" }));

    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    // (the page under it never heard the key)
    expect(heard).toBe(0);
    window.removeEventListener("keydown", listen);
    await new Promise((done) => setTimeout(done, 0));
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Open" }));
  });

  it("closes when the veil beside it is clicked", async () => {
    const user = userEvent.setup();
    render(<Opener />);
    await user.click(screen.getByRole("button", { name: "Open" }));
    await user.pointer({ keys: "[MouseLeft]", target: document.querySelector(".veil")! });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("opened over another, has the keys alone, and gives them back once closed", async () => {
    const user = userEvent.setup();
    render(<Opener inner />);
    await user.click(screen.getByRole("button", { name: "Open" }));
    await user.click(screen.getByRole("button", { name: "Look closer" }));
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Close" }));
    // Tab stays in the one on top
    await user.tab();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Close" }));

    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog", { name: "The cover" })).toBeNull();
    expect(screen.getByRole("dialog", { name: "Rename the tag" })).toBeTruthy();
    await new Promise((done) => setTimeout(done, 0));
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Look closer" }));
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("the five dialogs", () => {
  it("are the one dialog: none keeps the focus its own way", () => {
    for (const name of ["EditDialog", "MergeDialog", "TagsPage", "WallpaperImport", "CoverViewer"]) {
      const code = readFileSync(`src/components/${name}.tsx`, "utf8");
      expect(code, name).toMatch(/<Dialog\b/);
      expect(code, name).not.toMatch(/role="dialog"/);
      expect(code, name).not.toMatch(/e\.key === "Tab"/);
    }
  });
});
