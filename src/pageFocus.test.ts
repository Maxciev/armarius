// @vitest-environment jsdom
// Where a page come to is shown from, when it is come to for one of its parts (`focusWhenThere`).
import { afterEach, describe, expect, it, vi } from "vitest";
import { focusWhenThere } from "./pageFocus";

afterEach(() => {
  document.body.innerHTML = "";
  Reflect.deleteProperty(Element.prototype, "scrollIntoView");
});

describe("a part of Settings asked for", () => {
  it("is brought in sight whole, from its head: its title alone at the foot of the window hid the setting", () => {
    const brought: [Element, unknown][] = [];
    Element.prototype.scrollIntoView = vi.fn(function (this: Element, how: unknown) {
      brought.push([this, how]);
    }) as typeof Element.prototype.scrollIntoView;
    document.body.innerHTML = `<section id="one"><h2>One</h2></section><section id="two"><h2 id="title">Two</h2><input type="checkbox"></section>`;
    const title = document.getElementById("title")!;
    focusWhenThere(() => title, 0, true)();
    expect(document.activeElement).toBe(title);
    expect(brought).toEqual([[document.getElementById("two"), { block: "start" }]]);
    // a page come to by its menu is shown from its top
    brought.length = 0;
    focusWhenThere(() => title, 0)();
    expect(brought).toEqual([]);
  });
});
