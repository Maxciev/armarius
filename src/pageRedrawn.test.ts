// @vitest-environment jsdom
// The page drawn again while its chapter is still being opened (seen in the window, 2026-12-31): the
// window's size changed, or the frame's, before the new chapter has a page of its own.
import { afterEach, beforeEach, expect, it, vi } from "vitest";

type Shown = HTMLElement & { open(book: unknown): void; goTo(to: { index: number; anchor?: number }): Promise<void>; render(): void };

let roots: ShadowRoot[];

beforeEach(() => {
  roots = [];
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  vi.stubGlobal("matchMedia", () => ({ matches: false, addEventListener() {}, removeEventListener() {} }));
  // the chapter is asked for, and never comes
  vi.spyOn(HTMLIFrameElement.prototype, "src", "set").mockImplementation(() => {});
  const attach = Element.prototype.attachShadow;
  vi.spyOn(Element.prototype, "attachShadow").mockImplementation(function (this: Element, how) {
    const root = attach.call(this, how);
    roots.push(root);
    return root;
  });
});
afterEach(() => {
  document.body.replaceChildren();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

it("a page asked for again before its chapter is there waits for it, and fails nothing", async () => {
  // @ts-expect-error -- foliate-js is not typed but for what the reader takes from it (view.d.ts)
  await import("./vendor/foliate-js/paginator.js");
  const shown = document.createElement("foliate-paginator") as Shown;
  document.body.append(shown);
  shown.open({ sections: [{ load: async () => "about:blank" }] });
  void shown.goTo({ index: 0, anchor: 0 });
  const frame = await vi.waitFor(() => {
    const found = roots[0].querySelector("iframe");
    if (!found?.contentDocument) throw new Error("no frame yet");
    return found;
  });
  // (its document is there, and holds nothing yet)
  frame.contentDocument!.replaceChildren();
  expect(() => shown.render()).not.toThrow();
});
