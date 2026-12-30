// What happened, as the window shows it (see `messages.ts`): the newest message at the bottom of the
// page, and the list of all of them behind the button "Messages" at the bottom of the menu.

import { useEffect, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { useLeaving } from "../leaving";
import { putAway, seen, forgetAll, useSaid, type Next, type Said } from "../messages";
import { OVER, useDismiss } from "../popover";
import { NavIcon } from "./NavIcon";
import { useInRail } from "../narrow";
import { onPageFeet, pageFeet } from "../pageFoot";

/**
 * How long a message stays at the bottom of the page: longer for a failure. It stays in the list,
 * and a failure not seen there is counted on the button "Messages" (a message must not hide what
 * is under it for good).
 */
const SHOWN_FOR = 15_000;
const FAILURE_SHOWN_FOR = 45_000;

/** What may sit at the bottom of the page, with buttons a message must not cover. */
const AT_THE_BOTTOM = ":scope > .selection-bar, :scope > .reading-layer:not([data-away]) .reading-foot";

/**
 * How far above the page's end a message stands where nothing lifts it (`.said-place`), and how
 * far above what lifts it.
 */
const AT_REST = 14;
const CLEAR = 10;

/** Where `there` begins in the window, once the movement it comes with is over (the bar rises into its place). */
function restingTop(there: HTMLElement, page: HTMLElement): number {
  return there.offsetParent === page ? page.getBoundingClientRect().top + page.clientTop + there.offsetTop : there.getBoundingClientRect().top;
}

/**
 * How far above the bottom of the page a message must stand to clear what sits there (the bar of
 * the books chosen, the reader's foot, the bar of a book to organize), followed as they come, go,
 * move and change size; null when nothing is there. Measured, as the bar of the books chosen takes
 * two lines in a narrow window. `which` is the message said: another one is measured again.
 */
function useLift(place: RefObject<HTMLElement | null>, on: boolean, which: number | undefined): number | null {
  const [lift, setLift] = useState<number | null>(null);
  useLayoutEffect(() => {
    const said = place.current;
    const page = said?.parentElement;
    if (!on || !said || !page) return;
    /** The bars inside the page (`pageFoot.ts`), but those under a book's page or a reader. */
    const feet = () => pageFeet().filter((foot) => page.contains(foot) && !foot.closest("[inert]"));
    /**
     * How tall what is said is. Not the place's own height, which a low window stretches down
     * from the page's top: it would change with the lift, and the lift with it, without end.
     */
    const tall = () => {
      const [first, last] = [said.firstElementChild, said.lastElementChild];
      return first && last ? last.getBoundingClientRect().bottom - first.getBoundingClientRect().top : 0;
    };
    const sized = new ResizeObserver(() => measure());
    const measure = () => {
      const bottom = page.getBoundingClientRect().bottom;
      let top = bottom;
      for (const there of page.querySelectorAll<HTMLElement>(AT_THE_BOTTOM)) top = Math.min(top, restingTop(there, page));
      // (a bar inside the page ends with what it is about: in a tall window, higher than the page.
      // It is cleared where a message would stand on it, not where the message is under it)
      const reach = bottom - AT_REST - CLEAR - tall();
      for (const foot of feet()) {
        const box = foot.getBoundingClientRect();
        if (box.bottom > reach && box.top < bottom) top = Math.min(top, box.top);
      }
      setLift(top < bottom ? bottom - top : null);
    };
    const follow = () => {
      sized.disconnect();
      sized.observe(page);
      page.querySelectorAll<HTMLElement>(AT_THE_BOTTOM).forEach((there) => sized.observe(there));
      feet().forEach((foot) => sized.observe(foot));
      measure();
    };
    // (what comes and goes is a child of the page: the bar, the reader; and inside a reader, its
    // foot, drawn once the book is open, after the layer came, and the layer hidden or shown)
    const inside = new MutationObserver(follow);
    const layers = () =>
      page.querySelectorAll(":scope > .reading-layer").forEach((layer) => inside.observe(layer, { childList: true, subtree: true, attributes: true, attributeFilter: ["data-away"] }));
    const came = new MutationObserver(() => {
      layers();
      follow();
    });
    came.observe(page, { childList: true });
    layers();
    // (a bar inside the page says when it comes and goes, and moves as the page is scrolled to its end)
    const forget = onPageFeet(follow);
    const scrolled = () => {
      if (feet().length) measure();
    };
    page.addEventListener("scroll", scrolled, { capture: true, passive: true });
    follow();
    return () => {
      came.disconnect();
      inside.disconnect();
      sized.disconnect();
      forget();
      page.removeEventListener("scroll", scrolled, { capture: true });
    };
  }, [place, on, which]);
  return lift;
}

function When({ at }: { at: number }) {
  const { i18n } = useTranslation();
  const date = new Date(at);
  return (
    <time className="said-time" dateTime={date.toISOString()}>
      {new Intl.DateTimeFormat(i18n.language, { hour: "2-digit", minute: "2-digit" }).format(date)}
    </time>
  );
}

/** One message: what it was about, the sentence, what the system said, what to do next. */
function Body({ said, onNext }: { said: Said; onNext?: () => void }) {
  return (
    <span className="said-body">
      {said.about ? (
        <bdi className="said-about" dir="auto">
          {said.about}
        </bdi>
      ) : null}
      <span className="said-text">{said.text}</span>
      {said.detail ? <span className="said-detail">{said.detail}</span> : null}
      {said.next ? (
        <button
          type="button"
          className="link said-next"
          onClick={() => {
            said.next?.run();
            onNext?.();
          }}
        >
          {said.next.label}
        </button>
      ) : null}
    </span>
  );
}

/** One message at the bottom of the page, which fades as it goes. */
function Toast({ said }: { said: Said }) {
  const { t } = useTranslation();
  const box = useRef<HTMLDivElement>(null);
  useLeaving(box, true);
  return (
    <div ref={box} className={said.failed ? "toast toast-failed" : "toast"} role={said.failed ? "alert" : "status"}>
      <Body said={said} onNext={() => putAway(said.id)} />
      <button type="button" className="toast-close" onClick={() => putAway(said.id)} aria-label={t("add.close")} title={t("add.close")}>
        <span aria-hidden="true">×</span>
      </button>
    </div>
  );
}

/**
 * The newest message, at the bottom of the page, clear of its title and its buttons, of the bar of
 * the books chosen, of the reader's foot and of the bar of a book to organize (`useLift`): read out as it comes (`role="status"`, and
 * `role="alert"` for a failure), and closed with its button. `first`, when there is one, stands
 * above it in the same place, until it is closed (what a version brings: `WhatIsNew.tsx`).
 */
export function SaidNow({ first }: { first?: ReactNode }) {
  const { list, shown } = useSaid();
  const said = shown === null ? undefined : list.find((m) => m.id === shown);
  const place = useRef<HTMLDivElement>(null);
  const lift = useLift(place, !!said || !!first, said?.id);
  useEffect(() => {
    if (!said) return;
    const timer = window.setTimeout(() => putAway(said.id), said.failed ? FAILURE_SHOWN_FOR : SHOWN_FOR);
    return () => window.clearTimeout(timer);
  }, [said]);
  // (the place is always there, so that what comes into it is read out)
  return (
    <div ref={place} className="said-place" aria-live="polite" style={(said || first) && lift !== null ? { bottom: lift + CLEAR } : undefined}>
      {first}
      {said ? <Toast key={said.id} said={said} /> : null}
    </div>
  );
}

/**
 * The button "Messages", and the list it opens: every message since the window opened, newest
 * first. `actions` are offered under the list, beside "Clear the list".
 */
export function SaidList({ actions = [] }: { actions?: Next[] }) {
  const { t } = useTranslation();
  const { list, unseen } = useSaid();
  // (in the narrow column, its sign alone, its name under the pointer: see `narrow.ts`)
  const rail = useInRail();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const close = () => {
    setOpen(false);
    button.current?.focus();
  };
  useDismiss(open, close, box);
  useEffect(() => {
    if (!open) return;
    seen();
    heading.current?.focus();
  }, [open]);
  useEffect(() => {
    // (looked at while it is open: what comes is seen)
    if (open && unseen) seen();
  }, [open, unseen]);
  if (!list.length && !open) return null;
  return (
    <div className="said-list-box" ref={box}>
      <button
        ref={button}
        type="button"
        className="nav-item said-button"
        aria-expanded={open}
        aria-controls="said-list"
        title={rail ? t("said.title") : undefined}
        onClick={() => (open ? close() : setOpen(true))}
      >
        <NavIcon name="messages" />
        <span className="nav-name">{t("said.title")}</span>{" "}
        {unseen ? (
          <span className="said-unseen" title={t("said.unseen", { n: unseen })}>
            <span aria-hidden="true">{unseen}</span>
            <span className="sr-only">{t("said.unseen", { n: unseen })}</span>
          </span>
        ) : null}
      </button>
      {open ? (
        <section id="said-list" className="said-list" aria-labelledby="said-list-title" {...OVER}>
          <h2 id="said-list-title" tabIndex={-1} ref={heading}>
            {t("said.title")}
          </h2>
          {list.length ? (
            <ol>
              {list.map((said) => (
                <li key={said.id} className={said.failed ? "said-item said-item-failed" : "said-item"}>
                  <When at={said.at} />
                  {said.failed ? <span className="sr-only">{t("said.failed")}</span> : null}
                  <Body said={said} onNext={close} />
                </li>
              ))}
            </ol>
          ) : (
            <p className="muted">{t("said.none")}</p>
          )}
          <div className="said-actions">
            {actions.map((action) => (
              <button key={action.label} type="button" className="secondary" onClick={action.run}>
                {action.label}
              </button>
            ))}
            {list.length ? (
              <button type="button" className="secondary" onClick={forgetAll}>
                {t("said.forget")}
              </button>
            ) : null}
          </div>
        </section>
      ) : null}
    </div>
  );
}
