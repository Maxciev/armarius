// The question the window asks before something that cannot be taken back (`dialogs.ts`): what it
// says, and the button pressed, as a person reads it and answers.

import { screen, waitFor, within } from "@testing-library/react";
import type { UserEvent } from "@testing-library/user-event";
import { expect } from "vitest";

const box = () => document.querySelector<HTMLElement>(".confirming");

/** What the question on screen says, its title and what follows on one line, and its two buttons. */
export async function questionAsked(): Promise<{ says: string; buttons: string[] }> {
  await waitFor(() => expect(box()).not.toBeNull());
  const dialog = await screen.findByRole("dialog", { name: box()!.querySelector("h2")!.textContent! });
  const says = [...dialog.querySelectorAll("h2, p")].map((part) => part.textContent).join(" ");
  return {
    says: says.replace(/\s+/g, " "),
    buttons: within(dialog)
      .getAllByRole("button")
      .map((button) => button.textContent!),
  };
}

/** Presses one of its buttons, and waits for it to be gone. */
export async function answer(user: UserEvent, button: string) {
  await questionAsked();
  await user.click(within(box()!).getByRole("button", { name: button }));
  await waitFor(() => expect(box()).toBeNull());
}
