// Every language looked at (session 62 of docs/AUDIT.md): what the page is given to look at the
// words it draws, and the run that takes it through every page and every dialog of the interface.
//
// It is `node scripts/window-run.mjs words …` (its head says how to start it). Two ways:
//
// - in a browser (Edge, headless), on `pnpm dev` and its stand-in for the Rust side: a page is
//   opened, every control it has is pressed once, what opens is looked at, and what it holds is
//   pressed in its turn. At each state the 17 languages are shown one after the other in the same
//   page, at each size: nothing is loaded again between two languages;
// - in the application's own window (without `--url`), on a copy of a made-up library: the pages,
//   the menus and the dialogs that change nothing, each language chosen in Settings › Language.
//
// What is looked for, in each text drawn (`lookAtWords`):
//   cut        a text that goes past the box that hides what overflows, and nothing says so
//              (an ellipsis, a fold of so many lines); a placeholder or a choice wider than its field
//   out        a text that runs out of the button, the chip or the panel it is written on, or out of the window
//   over       two texts, or two controls, one over the other
//   split      a word cut in two at the end of a line, without a hyphen
//   sideways   a place that has to be scrolled sideways
//   english    a string of the interface still in English (or a part of one)
//   bare       a {{…}} left as it is, or a key in place of its words
//   letters    Arabic letters set apart (letter-spacing), or a slanted Arabic, Hebrew, Chinese, Japanese, Korean
//   side       a text of a language written from the right, set to the left

import { spawn, spawnSync } from "node:child_process";
import { copyFileSync, cpSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { crc32, deflateSync } from "node:zlib";
import { runCopy } from "./run-copy.mjs";

export const SIZES = [
  [1280, 820],
  [900, 600],
];

// ---------------------------------------------------------------- The words of the languages

const PLURAL = /_(zero|one|two|few|many|other)$/;

/** The strings of a language's file, by key ("nav.library"). */
export function flat(tree, prefix = "") {
  return Object.entries(tree).flatMap(([key, value]) => (typeof value === "string" ? [[prefix + key, value]] : flat(value, `${prefix}${key}.`)));
}

/** What is drawn as it is written: a string without its {{variables}} and its <tags>, in pieces. */
export function pieces(text) {
  return text
    .split(/\{\{[^}]*\}\}|<\/?[^>]+>/)
    .map((piece) => piece.replace(/\s+/g, " ").trim())
    .filter((piece) => /\p{L}/u.test(piece));
}

/**
 * The pieces of English that have no business in `other`: those of the strings it translates
 * otherwise, and that none of its own strings holds (a name kept as it is: "Kindle", "Open
 * Library"). `whole` are looked for as a whole text, `within` (longer: they can be nothing else)
 * anywhere in one.
 */
export function englishLeft(en, other) {
  const theirs = new Map(flat(other));
  const own = [...theirs.values()].join("\n");
  const whole = new Set();
  const within = new Set();
  for (const [key, text] of flat(en)) {
    const their = theirs.get(key) ?? theirs.get(key.replace(PLURAL, "_other"));
    if (their === text) continue;
    for (const piece of pieces(text)) {
      if (own.includes(piece) || piece.length < 3) continue;
      if (piece.length >= 12 && piece.includes(" ")) within.add(piece);
      else whole.add(piece);
    }
  }
  return { whole: [...whole], within: [...within] };
}

/** The strings of `other` that are the English ones, letter for letter, and say more than a name. */
export function sameAsEnglish(en, other) {
  const theirs = new Map(flat(other));
  return flat(en).filter(([key, text]) => theirs.get(key) === text && pieces(text).some((piece) => /\p{L}{3,}/u.test(piece)));
}

// ---------------------------------------------------------------- In the page

/**
 * Given to the page before its own script: `window.__words`. `given.english`: by language,
 * `englishLeft`; `given.data`: the library's own words (titles, names), not the interface's;
 * `given.keys`: the interface's keys.
 */
export function lookAtWords(given) {
  /* global window, document, getComputedStyle, NodeFilter, MutationObserver, innerWidth, innerHeight */
  if (document.contentType !== "text/html") return;
  const W = (window.__words = { asked: [], pending: 0 });
  const data = new Set(given.data);
  const keys = new Set(given.keys);
  const english = Object.fromEntries(Object.entries(given.english).map(([lang, e]) => [lang, { whole: new Set(e.whole), within: e.within }]));

  // a question asked in a box of the system: its words kept, answered "yes" at once
  window.confirm = (message) => {
    W.asked.push(String(message));
    return true;
  };
  window.alert = (message) => void W.asked.push(String(message));

  // the commands under way, so that a page is looked at once what it waits for has come
  // (in the application's window the bridge is there already, and is Tauri's own)
  let bridge;
  if (!window.__TAURI_INTERNALS__)
    Object.defineProperty(window, "__TAURI_INTERNALS__", {
      configurable: true,
      get: () => bridge,
      set(value) {
        bridge = value;
        const invoke = value.invoke;
        value.invoke = (...args) => {
          W.pending++;
          const over = () => void W.pending--;
          const answer = Promise.resolve(invoke.apply(value, args));
          answer.then(over, over);
          return answer;
        };
      },
    });

  let changed = 0;
  const watch = () => new MutationObserver(() => (changed = performance.now())).observe(document, { subtree: true, childList: true, characterData: true, attributes: true });
  watch();
  // (a page or a dialog read when it is asked for: its files coming are something under way)
  new window.PerformanceObserver(() => (changed = performance.now())).observe({ type: "resource" });
  const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
  /** Waits until nothing has been drawn for `quiet` ms and no command is under way; false after `most` ms. */
  W.still = async (quiet = 120, most = 5000) => {
    const started = performance.now();
    await sleep(30);
    while (performance.now() - started < most) {
      if (!W.pending && performance.now() - changed > quiet) return true;
      await sleep(20);
    }
    return false;
  };
  /** An element, waited for while the page fills. */
  W.at = async (selector) => {
    for (let i = 0; i < 100; i++) {
      const one = document.querySelector(selector);
      if (one) return one;
      await sleep(50);
    }
    throw new Error(`not there: ${selector}`);
  };
  /** The next frame drawn (or 60 ms: a page in the background draws none). */
  W.frame = () => new Promise((done) => (window.requestAnimationFrame(() => setTimeout(done, 0)), setTimeout(done, 60)));

  const canvas = document.createElement("canvas").getContext("2d");
  const inks = new Map();
  /** How far the letters of `text` go over and under their line's base, and the typeface's own height. */
  const inkOf = (text, style) => {
    const font = `${style.fontStyle} ${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
    const key = `${font}|${text}`;
    let ink = inks.get(key);
    if (!ink) {
      canvas.font = font;
      const m = canvas.measureText(text);
      ink = { up: m.actualBoundingBoxAscent, down: m.actualBoundingBoxDescent, rise: m.fontBoundingBoxAscent, fall: m.fontBoundingBoxDescent, width: m.width };
      inks.set(key, ink);
    }
    return ink;
  };

  const isData = (text) => data.has(text) || !/\p{L}/u.test(text) || text.split(/, | · | \/ /).every((one) => data.has(one) || !/\p{L}/u.test(one));
  const place = (element) => {
    const one = (e) => {
      const names = [...e.classList].slice(0, 2).join(".");
      const role = !names && e.getAttribute("role");
      return `${e.tagName.toLowerCase()}${names ? `.${names}` : ""}${role ? `[${role}]` : ""}`;
    };
    const line = [one(element)];
    for (let e = element.parentElement; e && line.length < 4 && e !== document.body; e = e.parentElement) if (e.classList.length || e.getAttribute("role")) line.unshift(one(e));
    return line.join(" > ");
  };

  const RTL = /[\u0590-\u08ff\ufb1d-\ufeff]/;
  const ARABIC = /[\u0600-\u06ff\u0750-\u077f\ufb50-\ufeff]/;
  const NOT_SLANTED = /[\u0590-\u08ff\u3040-\u30ff\u3400-\u9fff\uac00-\ud7af]/;
  // the writings whose words are cut anywhere at the end of a line, by their own rules
  const ANYWHERE = /[\u0e00-\u0e7f\u1100-\u11ff\u3040-\u30ff\u3400-\u9fff\uac00-\ud7af]/;

  /** Every text drawn looked at: what is wrong with it, in `lang`. `only`: a selector, what to look at (else the whole page). */
  W.look = (lang, only = null) => {
    const found = [];
    const say = (kind, element, text, detail = "") => found.push({ kind, text: text.replace(/\s+/g, " ").trim().slice(0, 160), where: place(element), detail });
    const left = english[lang];
    const styles = new Map();
    const styleOf = (e) => {
      let s = styles.get(e);
      if (!s) styles.set(e, (s = getComputedStyle(e)));
      return s;
    };
    const boxes = new Map();
    const boxOf = (e) => {
      let b = boxes.get(e);
      if (!b) boxes.set(e, (b = e.getBoundingClientRect()));
      return b;
    };
    const clear = (color) => color === "transparent" || /[,/]\s*0\)$/.test(color);
    const drawn = (e) => {
      if (/^(BUTTON|SELECT|TH|TD)$/.test(e.tagName)) return true;
      const s = styleOf(e);
      if (s.display === "inline" || s.display === "contents") return false;
      return !clear(s.backgroundColor) || ["Top", "Right", "Bottom", "Left"].filter((side) => parseFloat(s[`border${side}Width`]) > 0 && !clear(s[`border${side}Color`])).length === 4;
    };
    /** The box that holds an element: its parent, or what it is placed by. */
    const holder = (e) => {
      const p = styleOf(e).position;
      return p === "fixed" ? null : p === "absolute" ? e.offsetParent : e.parentElement;
    };
    const layerOf = (e) => {
      for (let a = e; a; a = a.parentElement) {
        const s = styleOf(a);
        if (s.position === "fixed" || s.position === "sticky" || (s.position === "absolute" && s.zIndex !== "auto") || a.matches('[role="dialog"], [role="menu"]')) return a;
      }
      return document.body;
    };

    /** Whether `plain` holds these words, and not the end of a longer one ("con Hardcover:"). */
    const holdsWhole = (plain, piece) => {
      const latin = /\p{Script=Latin}/u;
      for (let at = plain.indexOf(piece); at >= 0; at = plain.indexOf(piece, at + 1)) if (!latin.test(plain[at - 1] ?? "") && !latin.test(plain[at + piece.length] ?? "")) return true;
      return false;
    };

    const words = (text, element, attribute = null) => {
      const plain = text.replace(/\s+/g, " ").trim();
      if (!plain) return;
      if (/\{\{|\}\}|\$t\(/.test(plain) || keys.has(plain)) say("bare", element, plain, attribute ?? "");
      if (!left || isData(plain)) return;
      if (left.whole.has(plain)) say("english", element, plain, attribute ?? "");
      else {
        const piece = left.within.find((p) => holdsWhole(plain, p));
        if (piece) say("english", element, plain, `${attribute ? `${attribute}, ` : ""}“${piece}”`);
      }
    };

    const root = only ? [...document.querySelectorAll(only)] : [document.body];
    const texts = [];
    for (const top of root) {
      const walker = document.createTreeWalker(top, NodeFilter.SHOW_TEXT);
      for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        const text = node.data;
        const element = node.parentElement;
        if (!text.trim() || !element || /^(SCRIPT|STYLE|OPTION|TEXTAREA|NOSCRIPT)$/.test(element.tagName)) continue;
        // (the licences, as their authors wrote them: 457 kB of English, not the interface's words)
        if (element.matches("pre[lang]")) continue;
        if (!element.checkVisibility({ opacityProperty: true, visibilityProperty: true, contentVisibilityAuto: true })) continue;
        const range = document.createRange();
        const trimmed = text.length - text.trimStart().length;
        range.setStart(node, trimmed);
        range.setEnd(node, text.trimEnd().length);
        const lines = [...range.getClientRects()].filter((r) => r.width > 0.5);
        words(text, element);
        if (!lines.length) continue;
        texts.push({ node, text: text.trim(), element, lines, range });
      }
      for (const element of top.querySelectorAll("[aria-label], [title], [placeholder], [alt], [aria-description]")) {
        for (const name of ["aria-label", "title", "placeholder", "alt", "aria-description"]) if (element.hasAttribute(name)) words(element.getAttribute(name), element, name);
      }
      for (const option of top.querySelectorAll("option")) words(option.textContent, option.parentElement);
    }

    /** Whether what is at [x, y] of `element` is scrolled or folded out of sight there. */
    const hiddenAt = (element, [x, y]) => {
      for (let e = element; e && e !== document.body; e = holder(e)) {
        const s = styleOf(e);
        if (s.overflowX === "visible" && s.overflowY === "visible") continue;
        const box = boxOf(e);
        if (x < box.left || x > box.right || y < box.top || y > box.bottom) return true;
      }
      return false;
    };

    const flowing = [];
    for (const { text, element, lines, node } of texts) {
      const style = styleOf(element);
      const ours = !isData(text);
      // a Latin title too long for its box loses its end, never its beginning
      if (document.documentElement.dir === "rtl" && !RTL.test(text)) {
        let block = element;
        while (styleOf(block).display === "inline" && block.parentElement) block = block.parentElement;
        const s = styleOf(block);
        if (s.direction === "rtl" && s.textOverflow === "ellipsis" && block.scrollWidth > block.clientWidth + 1 && block.textContent.trim() === text)
          say("side", element, text, "its beginning is cut, not its end");
      }
      // (a book's title too long is the same in every language: said once, in English)
      if (!ours && lang !== "en") {
        // a title in Latin letters stays on the side the page is read from, among its other lines
        if (document.documentElement.dir === "rtl") {
          let block = element;
          while (styleOf(block).display === "inline" && block.parentElement) block = block.parentElement;
          const s = styleOf(block);
          const room = lines.length === 1 ? boxOf(block).right - parseFloat(s.paddingRight) - parseFloat(s.borderRightWidth) - lines[0].right : 0;
          if (s.direction === "ltr" && /^(start|left)$/.test(s.textAlign) && room > 8 && !/flex|grid/.test(s.display) && !/^(DIV|LI|PRE)$/.test(block.tagName))
            say("side", element, text, `${Math.round(room)} px from the side the page is read from`);
        }
        flowing.push({ element, lines, text, ours });
        continue;
      }
      const ink = inkOf(text, style);
      const inked = lines.map((r) => {
        const base = r.top + (r.height - ink.rise - ink.fall) / 2 + ink.rise;
        return { left: r.left, right: r.right, base, top: Math.min(base - ink.up, base), bottom: base + Math.max(0, ink.down), lineTop: r.top, lineBottom: r.bottom };
      });
      let seen = true;
      let said = false;
      let boxed = false;
      const free = { x: true, y: true };
      let steps = 0;
      for (let e = element; e && e !== document.documentElement; e = holder(e)) {
        const s = styleOf(e);
        const box = boxOf(e);
        if (s.display === "inline" || s.display === "contents") continue;
        const hides = { x: s.overflowX !== "visible", y: s.overflowY !== "visible" };
        const scrolls = { x: /auto|scroll/.test(s.overflowX), y: /auto|scroll/.test(s.overflowY) };
        if (hides.x || hides.y) {
          // (hidden from the eye, said to a screen reader)
          if (box.width <= 2 || box.height <= 2) {
            seen = false;
            break;
          }
          const says = (s.textOverflow === "ellipsis" && hides.x) || (s.webkitLineClamp && s.webkitLineClamp !== "none");
          if (says) said = true;
          const inner = { left: box.left + e.clientLeft, top: box.top + e.clientTop };
          inner.right = inner.left + e.clientWidth;
          inner.bottom = inner.top + e.clientHeight;
          if (free.x && hides.x && !scrolls.x) {
            const past = Math.max(...inked.filter((r) => r.lineTop < inner.bottom - 2 && r.lineBottom > inner.top + 2).map((r) => Math.max(r.right - inner.right, inner.left - r.left)), 0);
            if (past > 1.5 && !says) say("cut", element, text, `${Math.round(past)} px past ${place(e)}`);
            else if (past > 1.5 && ours && !given.long.some((d) => text.includes(d)) && !element.closest(".table-cell") && !element.closest("[title]"))
              say("shortened", element, text, `${Math.round(past)} px`);
            if (past > 1.5) free.x = false;
          }
          if (free.y && hides.y && !scrolls.y) {
            const past = Math.max(
              ...inked.map((r) => {
                // (a line under the fold is not cut: the ellipsis before it says there is more)
                if (says && r.base > inner.bottom) return 0;
                if (r.lineTop >= inner.bottom - 1 || r.lineBottom <= inner.top + 1) return r.bottom > inner.bottom ? r.bottom - inner.bottom : inner.top - r.top;
                return Math.max(r.bottom - inner.bottom, inner.top - r.top);
              }),
              0,
            );
            if (past > 1.5) {
              say("cut", element, text, `${Math.round(past)} px over or under ${place(e)}`);
              free.y = false;
            }
          }
          if (scrolls.x) free.x = false;
          if (scrolls.y) free.y = false;
        }
        if (!boxed && !said && steps < 5 && (free.x || free.y) && drawn(e)) {
          boxed = true;
          const past = Math.max(...inked.map((r) => Math.max(free.x ? Math.max(r.right - box.right, box.left - r.left) : 0, free.y ? Math.max(r.bottom - box.bottom, box.top - r.top) : 0)), 0);
          if (past > 1.5) say("out", element, text, `${Math.round(past)} px out of ${place(e)}`);
        }
        steps++;
        if (!free.x && !free.y) break;
      }
      if (!seen) continue;
      const past = Math.max(...inked.map((r) => Math.max(free.x ? Math.max(r.right - innerWidth, -r.left) : 0, free.y ? Math.max(r.bottom - innerHeight, -r.top) : 0)), 0);
      if (past > 1.5) say("out", element, text, `${Math.round(past)} px out of the window`);
      flowing.push({ element, lines, text, ours });

      if (ours) {
        if (ARABIC.test(text) && parseFloat(style.letterSpacing)) say("letters", element, text, `letter-spacing ${style.letterSpacing}`);
        if (NOT_SLANTED.test(text) && style.fontStyle !== "normal") say("letters", element, text, style.fontStyle);
        if (
          document.documentElement.dir === "rtl" &&
          RTL.test(text) &&
          ((style.textAlign === "left" && styleOf(element.parentElement).textAlign !== "end") || (style.direction === "ltr" && style.textAlign !== "center"))
        )
          say("side", element, text, `${style.direction}, ${style.textAlign}`);
        if (lines.length > 1 && style.hyphens !== "auto") {
          for (const word of node.data.matchAll(/[\p{L}\p{M}]{4,}/gu)) {
            if (ANYWHERE.test(word[0])) continue;
            const range = document.createRange();
            range.setStart(node, word.index);
            range.setEnd(node, word.index + word[0].length);
            const tops = new Set([...range.getClientRects()].filter((r) => r.width > 0.5).map((r) => Math.round(r.top / 4)));
            if (tops.size > 1) say("split", element, text, `“${word[0]}”`);
          }
        }
      }
    }

    // two texts one over the other, in the same layer
    const spots = flowing.flatMap((t) => t.lines.map((r) => ({ ...t, r, layer: null }))).sort((a, b) => a.r.top - b.r.top);
    const layered = (s) => (s.layer ??= layerOf(s.element));
    for (let i = 0; i < spots.length; i++) {
      const a = spots[i];
      for (let j = i + 1; j < spots.length && spots[j].r.top < a.r.bottom; j++) {
        const b = spots[j];
        if (a.element === b.element || (!a.ours && !b.ours)) continue;
        const wide = Math.min(a.r.right, b.r.right) - Math.max(a.r.left, b.r.left);
        const high = Math.min(a.r.bottom, b.r.bottom) - Math.max(a.r.top, b.r.top);
        if (wide < 3 || high < 0.4 * Math.min(a.r.height, b.r.height) || layered(a) !== layered(b)) continue;
        // (one of them hidden by its own scroller, or folded away: not drawn there)
        const middle = [Math.max(a.r.left, b.r.left) + wide / 2, Math.max(a.r.top, b.r.top) + high / 2];
        const hidden = [a, b].some((s) => hiddenAt(s.element, middle));
        if (!hidden) say("over", a.element, a.text, `“${b.text.slice(0, 80)}” (${place(b.element)})`);
      }
    }
    for (const top of root) {
      const controls = [...top.querySelectorAll("button, select, input:not([type=hidden])")].filter(
        (e) => e.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && boxOf(e).width > 4,
      );
      controls.sort((a, b) => boxOf(a).top - boxOf(b).top);
      for (let i = 0; i < controls.length; i++) {
        const a = boxOf(controls[i]);
        for (let j = i + 1; j < controls.length && boxOf(controls[j]).top < a.bottom - 3; j++) {
          const b = boxOf(controls[j]);
          if (Math.min(a.right, b.right) - Math.max(a.left, b.left) < 3) continue;
          if (controls[i].contains(controls[j]) || controls[j].contains(controls[i]) || layerOf(controls[i]) !== layerOf(controls[j])) continue;
          // (a control laid over a card on purpose, its cover's tick)
          if (styleOf(controls[i]).position === "absolute" || styleOf(controls[j]).position === "absolute") continue;
          const middle = [(Math.max(a.left, b.left) + Math.min(a.right, b.right)) / 2, (Math.max(a.top, b.top) + Math.min(a.bottom, b.bottom)) / 2];
          if (hiddenAt(controls[i], middle) || hiddenAt(controls[j], middle)) continue;
          say(
            "over",
            controls[i],
            controls[i].textContent || controls[i].ariaLabel || controls[i].placeholder || "",
            `the control “${(controls[j].textContent || controls[j].ariaLabel || controls[j].placeholder || "").slice(0, 60)}”`,
          );
        }
      }
      // a field's own words, wider than it
      for (const field of top.querySelectorAll('input[placeholder], input[type="text"], select')) {
        if (!field.checkVisibility({ opacityProperty: true, visibilityProperty: true }) || field.clientWidth < 20) continue;
        const s = styleOf(field);
        const text = field.tagName === "SELECT" ? (field.selectedOptions[0]?.textContent ?? "") : field.value || field.placeholder;
        if (field.tagName !== "SELECT" && !field.value && RTL.test(field.placeholder) && s.direction === "ltr") say("side", field, field.placeholder, "a placeholder set from the left");
        if (!text || (isData(text) && field.tagName !== "SELECT")) continue;
        const room = field.clientWidth - parseFloat(s.paddingLeft) - parseFloat(s.paddingRight) - (field.tagName === "SELECT" && s.appearance !== "none" ? 16 : 0);
        // (a placeholder has a style of its own)
        // (measured in the page: a canvas takes other letters than a page in Japanese does)
        const as = field.tagName === "SELECT" || field.value ? s : getComputedStyle(field, "::placeholder");
        const measure = document.createElement("span");
        measure.style.cssText = `position: absolute; visibility: hidden; white-space: pre; font: ${as.font}`;
        measure.textContent = text;
        document.body.append(measure);
        const wide = measure.getBoundingClientRect().width;
        measure.remove();
        if (wide > room + 1.5 && s.textOverflow !== "ellipsis") say("cut", field, text, `${Math.round(wide - room)} px wider than its field`);
        else if (wide > room + 1.5) say("shortened", field, text, `${Math.round(wide - room)} px`);
      }
      for (const e of [top, ...top.querySelectorAll("*")]) {
        if (e.scrollWidth <= e.clientWidth + 1 || !e.clientWidth) continue;
        // (the home page's rows of covers are made to be scrolled sideways, by their own arrows)
        if (/auto|scroll/.test(styleOf(e).overflowX) && e.checkVisibility() && !e.matches(".home-covers")) {
          const far = (one) => Math.max(boxOf(one).right - boxOf(e).right, boxOf(e).left - boxOf(one).left);
          const widest = [...e.querySelectorAll("*")].reduce((most, one) => (!most || far(one) > far(most) ? one : most), null);
          say("sideways", e, "", `${e.scrollWidth - e.clientWidth} px${widest && far(widest) > 0 ? `, ${place(widest)}` : ""}`);
        }
      }
    }
    return found;
  };

  /** Every text the page draws or says now (the interface's strings seen, for the list of those never seen). */
  W.texts = () => {
    const all = new Set();
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) if (node.data.trim()) all.add(node.data.replace(/\s+/g, " ").trim());
    for (const e of document.querySelectorAll("[aria-label], [title], [placeholder]")) for (const n of ["aria-label", "title", "placeholder"]) if (e.hasAttribute(n)) all.add(e.getAttribute(n));
    // (a line of several elements is one string of the interface: its words in bold, its names)
    for (const e of document.querySelectorAll("p, li, dd, dt, label, button, h1, h2, h3, legend, small, span"))
      if (e.childNodes.length > 1 && e.textContent.length < 600) all.add(e.textContent.replace(/\s+/g, " ").trim());
    return [...all, ...W.asked];
  };

  /**
   * What can be pressed now: its kind, its place among those of its kind, and its name, the same for
   * two controls that do the same thing (the library's words and the figures left out). A control
   * pressed once is not again.
   */
  W.controls = () => {
    const ranks = new Map();
    // (a dialog or a menu open: what it holds, not the page under it)
    const over = [...document.querySelectorAll('[role="dialog"], [role="menu"]')].filter((e) => e.checkVisibility()).at(-1) ?? document;
    return [...over.querySelectorAll('button, summary, [role="menuitem"], [role="tab"], [data-book] .cover, input[type="checkbox"], input[type="radio"]')]
      .filter((e) => !e.disabled && e.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && !e.closest("[inert]"))
      .map((e) => {
        const said = (e.getAttribute("aria-label") ?? e.textContent ?? "").replace(/\s+/g, " ").trim();
        const pieces = [...e.querySelectorAll("*")].filter((c) => !c.children.length && data.has(c.textContent.trim())).map((c) => c.textContent.trim());
        // (a book, a series, a wood, a colour: one stands for all)
        let name = data.has(said) || e.closest("[data-book], .book-card, .series-card, .book-volume-cover") || e.matches(".material, .swatch, .theme-card, .table-cell, .tab-open") ? "" : said;
        for (const piece of pieces) name = name.replace(piece, "¤");
        name = plain(name);
        const group = e.closest('[role="dialog"], [role="menu"], .panel, nav, header, main')?.className ?? "";
        const kind = `${group}|${e.className.replace(/\b(active|selected|open)\b/g, "").trim()}`;
        const rank = ranks.get(kind) ?? 0;
        ranks.set(kind, rank + 1);
        return { element: e, kind, rank, name: `${kind}|${name}` };
      });
  };
  /** Presses a control found again: by its name (in English), else by its kind and its place. */
  W.press = async ({ kind, rank, name }) => {
    // (the page may still be filling: its name is waited for, its place taken only once all is there)
    let one;
    for (let i = 0; i < 40 && !(one = W.controls().find((c) => c.name === name)); i++) await sleep(50);
    one ??= W.controls().find((c) => c.kind === kind && c.rank === rank);
    if (!one) return false;
    one.element.scrollIntoView({ block: "nearest" });
    one.element.click();
    return true;
  };
  /** Each message of the interface (what failed, what was done) said as the page says it, and looked at. */
  W.messages = async (lang, more = []) => {
    const { say, sayFailed, forgetAll } = await import("/src/messages.ts");
    const i18n = (await import("/src/i18n.ts")).default;
    const found = [];
    const texts = [];
    await i18n.changeLanguage(lang);
    for (const key of [...given.keys.filter((k) => /^(errors|said|gesture)\./.test(k)), ...more]) {
      const one = key.replace(/_(one|other)$/, "");
      const names = [...String(i18n.getResource("en", "translation", key)).matchAll(/\{\{\s*(\w+)/g)].map((m) => m[1]);
      const values = Object.fromEntries(names.map((name) => [name, /^(count|n|done|total|left)$/.test(name) ? 12 : "Jauchèrdint Praunrâlais"]));
      const text = i18n.t(one, { count: 12, n: 12, ...values });
      texts.push(text);
      // (a failure is a line of the window's, and under it what the system said)
      if (key.startsWith("errors")) sayFailed(i18n.t("said.failed"), { code: one.slice(7), detail: "D:/Books/Armarius/Jauchèrdint Praunrâlais/book.json" });
      else say(text, { about: "Jauchèrdint Praunrâlais Nê Groisoul Paijor", next: { label: i18n.t("gesture.undo"), run() {} } });
      await W.frame();
      found.push(...W.look(lang, ".said-place"));
      if (texts.length % 60 === 0) {
        document.querySelector(".said-button")?.click();
        await W.still(60, 600);
        found.push(...W.look(lang, ".said-list"));
        document.querySelector(".said-button")?.click();
        forgetAll();
        await W.frame();
      }
    }
    return found;
  };
  const plain = (text) => {
    for (const known of given.long) if (text.includes(known)) text = text.replaceAll(known, "¤");
    return text.replace(/[\d.,]+/g, "#");
  };
  /** What the messages say now, the figures and the library's words left out. */
  W.said = () =>
    [...document.querySelectorAll(".toast, .said-list li")].map((e) => {
      return plain(e.textContent.replace(/\s+/g, " ").trim());
    });
  /** The interface's texts drawn now, the same way. */
  W.shown = () => {
    const all = new Set();
    if (!document.body) return [];
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) if (!isData(node.data.trim()) && node.parentElement?.checkVisibility()) all.add(plain(node.data.replace(/\s+/g, " ").trim()));
    return [...all];
  };
  /** The page as it is, in short: the same twice when a press changed nothing. */
  W.shape = () => {
    const texts = [];
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) texts.push(node.data);
    return `${document.querySelectorAll("*").length}|${texts.join("¦")}`;
  };
}

/**
 * One made-up fault of each kind, put on the application's own page before the run: one that is not
 * found, or something found where nothing is wrong, and the run stops there.
 */
export const madeUpFaults = [
  { kind: "cut", lang: "en", html: `<div style="width: 60px; overflow: hidden; white-space: nowrap">Praunralais Jaucherdint</div>` },
  { kind: "shortened", lang: "en", html: `<div style="width: 60px; overflow: hidden; white-space: nowrap; text-overflow: ellipsis">Praunralais Jaucherdint</div>` },
  { kind: "out", lang: "en", html: `<button style="width: 60px; padding: 0; white-space: nowrap; display: block">Praunralais Jaucherdint</button>` },
  { kind: "over", lang: "en", html: `<div style="height: 20px">Praunralais</div><div style="margin-top: -18px">Jaucherdint</div>` },
  { kind: "split", lang: "en", html: `<div style="width: 60px; overflow-wrap: anywhere">Praunralaisjaucherdint</div>` },
  { kind: "sideways", lang: "en", html: `<div style="width: 60px; overflow-x: auto; white-space: nowrap">Praunralais Jaucherdint</div>` },
  { kind: "english", lang: "de", html: `<p>Read the folder again</p>` },
  { kind: "bare", lang: "en", html: `<p>{{count}} praunralais</p>` },
  { kind: "letters", lang: "ar", html: `<p style="letter-spacing: 1px !important">مكتبة</p>` },
  { kind: "side", lang: "ar", html: `<p style="direction: ltr">مكتبة</p>` },
  { kind: "side", lang: "ar", html: `<p style="width: 60px; overflow: hidden; white-space: nowrap; text-overflow: ellipsis">Praunralais Jaucherdint</p>` },
  { kind: "side", lang: "ar", html: `<input dir="ltr" placeholder="مكتبة" />` },
];
const NOTHING_WRONG = [
  { lang: "en", html: `<button>Praunralais Jaucherdint</button><p style="width: 120px">Praunralais Jaucherdint</p>` },
  { lang: "ar", html: `<button>مكتبة</button><p>مكتبة Kindle</p>` },
  // (a string of the interface that begins inside a longer word: "on Hardcover:" in "con Hardcover:")
  { lang: "de", html: `<p>PraunRead the folder again</p>` },
];

// ---------------------------------------------------------------- A made-up public/dev

/** A zip of `files` (name, text or bytes), nothing compressed: an EPUB is one. */
export function zipped(files) {
  const parts = [];
  const directory = [];
  let at = 0;
  for (const [name, text] of files) {
    const bytes = Buffer.from(text);
    const label = Buffer.from(name, "utf8");
    const head = Buffer.alloc(26);
    head.writeUInt16LE(20, 0);
    head.writeUInt32LE(crc32(bytes), 10);
    head.writeUInt32LE(bytes.length, 14);
    head.writeUInt32LE(bytes.length, 18);
    head.writeUInt16LE(label.length, 22);
    const local = Buffer.concat([Buffer.from("PK\x03\x04", "latin1"), head, label, bytes]);
    const entry = Buffer.alloc(16);
    entry.writeUInt32LE(at, 12);
    directory.push(Buffer.concat([Buffer.from("PK\x01\x02\x14\x00", "latin1"), head, entry.subarray(2), label]));
    parts.push(local);
    at += local.length;
  }
  const table = Buffer.concat(directory);
  const end = Buffer.alloc(18);
  end.writeUInt16LE(files.length, 4);
  end.writeUInt16LE(files.length, 6);
  end.writeUInt32LE(table.length, 8);
  end.writeUInt32LE(at, 12);
  return Buffer.concat([...parts, table, Buffer.from("PK\x05\x06", "latin1"), end]);
}

/** A book of four chapters, made up, for the reader; its first page calls a note. */
export function madeUpEpub(title) {
  const line = "Greauspâr cair praul leauproir éxchail èdul san quaipilgrex codêmoul fânt iral. Cher râin vouaun chi namèmir moint iral trégrêr nêquégon gaurisi faucoin. ";
  const chapters = [1, 2, 3, 4];
  const page = (n) =>
    `<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>${n}</title></head><body><h1>Praunrâlais ${n}</h1>${n === 1 ? `<p>Cher râin vouaun <a id="call" epub:type="noteref" href="#n1">1</a></p>` : ""}${`<p>${line.repeat(4)}</p>`.repeat(14)}${n === 1 ? `<aside id="n1" epub:type="footnote"><p>${line}</p></aside>` : ""}</body></html>`;
  return zipped([
    ["mimetype", "application/epub+zip"],
    [
      "META-INF/container.xml",
      `<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>`,
    ],
    [
      "book.opf",
      `<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">made-up</dc:identifier><dc:title>${title}</dc:title><dc:language>fr</dc:language></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>${chapters.map((n) => `<item id="c${n}" href="c${n}.xhtml" media-type="application/xhtml+xml"/>`).join("")}</manifest><spine>${chapters.map((n) => `<itemref idref="c${n}"/>`).join("")}</spine></package>`,
    ],
    [
      "nav.xhtml",
      `<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>nav</title></head><body><nav epub:type="toc"><ol>${chapters.map((n) => `<li><a href="c${n}.xhtml">Praunrâlais ${n}</a></li>`).join("")}</ol></nav></body></html>`,
    ],
    ...chapters.map((n) => [`c${n}.xhtml`, page(n)]),
  ]);
}

/** A page of a comic, a PNG: a frame, two panels, and as many dots as its number. */
function drawn(number) {
  const [width, height] = [600, 900];
  const row = width * 3 + 1;
  const pixels = Buffer.alloc(row * height);
  const ink = [
    [70, 60, 90],
    [150, 80, 60],
    [60, 110, 100],
    [120, 100, 50],
  ][number % 4];
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const edge = x < 24 || y < 24 || x >= width - 24 || y >= height - 24;
      const between = y > 430 && y < 450;
      const dot = y > 60 && y < 100 && x > 60 && (x - 60) % 60 < 40 && (x - 60) / 60 < number;
      const colour = edge || between ? [245, 242, 235] : dot ? [250, 250, 250] : ink.map((v) => Math.min(255, v + Math.round(((x + y) / (width + height)) * 60)));
      pixels.set(colour, y * row + 1 + x * 3);
    }
  }
  const chunk = (name, bytes) => {
    const body = Buffer.concat([Buffer.from(name, "latin1"), bytes]);
    const [size, sum] = [Buffer.alloc(4), Buffer.alloc(4)];
    size.writeUInt32BE(bytes.length);
    sum.writeUInt32BE(crc32(body));
    return Buffer.concat([size, body, sum]);
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(width, 0);
  head.writeUInt32BE(height, 4);
  head.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", head), chunk("IDAT", deflateSync(pixels)), chunk("IEND", Buffer.alloc(0))]);
}
/** A comic of eight pages, made up, that its own details say to read from right to left. */
export function madeUpComic(title) {
  const pages = [1, 2, 3, 4, 5, 6, 7, 8].map((n) => [`page-${n}.png`, drawn(n)]);
  return zipped([["ComicInfo.xml", `<?xml version="1.0"?><ComicInfo><Title>${title}</Title><Manga>YesAndRightToLeft</Manga></ComicInfo>`], ...pages]);
}

/**
 * What the browser's stand-in reads (`src/devMock.ts`), made from a made-up library that is only
 * read: `count` books and their covers, series checked with volumes missing and to come, a batch
 * "To organize" that says each thing the sorting can say, a book to read.
 */
export function madeUpDev(library, to, english, count = 240) {
  mkdirSync(join(to, "thumbs"), { recursive: true });
  mkdirSync(join(to, "books"), { recursive: true });
  const books = [];
  for (const author of readdirSync(library, { withFileTypes: true })) {
    if (books.length >= count) break;
    if (!author.isDirectory()) continue;
    for (const title of readdirSync(join(library, author.name))) {
      const folder = join(library, author.name, title);
      if (!existsSync(join(folder, "book.json"))) continue;
      const card = JSON.parse(readFileSync(join(folder, "book.json"), "utf8"));
      const id = books.length + 1;
      const hasCover = !!card.cover && existsSync(join(folder, card.cover));
      if (hasCover) copyFileSync(join(folder, card.cover), join(to, "thumbs", `${id}.jpg`));
      const formats = (card.files ?? []).map((f) => f.format);
      books.push({
        id,
        title: card.title,
        sort: card.sortTitle ?? card.title,
        authors: card.authors ?? [],
        authorSort: card.authorSort ?? "",
        series: card.series?.name ?? null,
        seriesIndex: card.series?.index ?? null,
        // (one series in three read by cycles)
        customSeries: card.series && card.series.name.length % 3 === 0 ? [{ label: "cycle", name: "Cycle", value: `Praunrâlais ${card.series.index > 3 ? 2 : 1}`, index: card.series.index }] : [],
        tags: card.tags ?? [],
        languages: card.languages ?? [],
        // (some with a PDF alone, one a comic, one with nothing an e-reader opens: what a sending says of them)
        formats: id % 17 === 0 ? ["PDF"] : id === 5 ? ["LIT"] : id === 2 ? ["CBZ"] : formats,
        pubdate: card.published ? `${card.published} 12:00:00+00:00` : null,
        added: (card.added ?? "2024-01-01T00:00:00Z").replace("T", " ").replace("Z", "+00:00"),
        rating: card.rating ?? (id % 6 === 0 ? 8 : null),
        hasCover,
        hasComments: !!card.description,
        path: `${author.name}/${title}`,
        uuid: card.id,
        ...(id % 9 === 0 ? { read: "read" } : id % 13 === 0 ? { read: "reading" } : {}),
        ...(id % 4 === 0 ? { organized: true } : {}),
      });
      if (books.length >= count) break;
    }
  }
  writeFileSync(join(to, "library.json"), JSON.stringify(books));

  const now = Math.floor(Date.now() / 1000);
  const series = [...new Set(books.map((b) => b.series).filter(Boolean))];
  const units = {};
  series.forEach((name, n) => {
    const owned = books.filter((b) => b.series === name);
    const next = Math.max(...owned.map((b) => b.seriesIndex ?? 1)) + 1;
    const volume = (position, more) => ({
      position,
      title: `${name} ${position}`,
      date: null,
      year: null,
      url: "https://example.org",
      status: "missing",
      ownedBookId: null,
      firstSeen: now - 86400 * 40,
      extra: false,
      publisher: null,
      isbn: null,
      authors: owned[0].authors,
      ...more,
    });
    const day = (away) => new Date(Date.now() + away * 86400_000).toISOString().slice(0, 10);
    units[`s:${name}`] = {
      key: `s:${name}`,
      series: name,
      cycle: null,
      status: n % 11 === 9 ? "notFound" : n % 11 === 10 ? "error" : "ok",
      source: n % 11 > 8 ? null : ["hardcover", "isfdb", "wikidata"][n % 3],
      sourceName: n % 11 > 8 ? null : name,
      sourceUrl: n % 11 > 8 ? null : "https://example.org",
      error: n % 11 === 10 ? "timed out" : null,
      checkedAt: now - 7200,
      firstCheckedAt: now - 86400 * 30,
      byCycle: false,
      volumes:
        n % 11 > 8
          ? []
          : [
              ...owned.map((b) => volume(b.seriesIndex ?? 1, { title: b.title, status: "owned", ownedBookId: b.id, year: 2001 })),
              volume(next, { date: day(-12), year: 2026, firstSeen: now, publisher: "Livros Bãvua" }),
              volume(next + 1, { date: day(60 + n), status: "upcoming" }),
              ...(n % 4 === 0 ? [volume(next + 1.5, { extra: true, year: 1998 })] : []),
            ],
    };
  });
  writeFileSync(
    join(to, "releases.json"),
    JSON.stringify({ units, lastRun: { startedAt: now - 7300, finishedAt: now - 7200, checked: series.length, notFound: 2, errors: 1, cancelled: false, found: 14 } }),
  );

  // a batch: every message the sorting has (`sort.msg`), spread over its books
  const example = {
    text: "Praunrâlais",
    agree: "Open Library",
    store: "GB",
    year: "1987",
    isbn: "9780552131063",
    declared: "fr",
    source: "Hardcover",
    tags: ["Fantasy", "Humour"],
    w: "600",
    h: "900",
    min: "1500",
    position: "3",
    total: "12",
    mine: "19",
    isfdb: "4",
  };
  const messages = Object.entries(english.sort.msg).map(([code, text]) => {
    const names = [...text.matchAll(/\{\{\s*(\w+)/g)].map((m) => m[1]);
    // (some are lists: `renderMessage` in src/sorting.ts)
    const lists = {
      tagsVote: { tags: [{ tag: "Fantasy", sources: ["hardcover", "openLibrary"] }] },
      languageMismatch: { declared: ["fr"], text: "en" },
      wikiDateDiffers: { source: [{ code: "isfdb" }] },
    };
    return { code, params: { ...Object.fromEntries(names.map((name) => [name, example[name] ?? (/year/i.test(name) ? "1996" : "Praunrâlais")])), ...lists[code] } };
  });
  const sorted = books.slice(0, 14).map((b, n) => {
    // (all of them on the first four books: the run opens these)
    const every = (part) => messages.filter((_, i) => i % 4 === n && i % 8 < 4 === part);
    const cover = (key, w, h, more = {}) => ({
      key,
      w,
      h,
      kind: key.split(":")[0],
      scan: false,
      mine: false,
      sameIsbn: false,
      thumb: `/dev/thumbs/${b.id}.jpg`,
      full: `/dev/thumbs/${b.id}.jpg`,
      ...more,
    });
    const values = { title: b.title, authors: b.authors, series: b.series, seriesIndex: b.seriesIndex, pubdate: "1987-11-12", cycle: null, cycleIndex: null, tags: b.tags, languages: b.languages };
    return {
      id: b.id,
      path: b.path,
      current: { ...values, title: `${b.title} [${n + 1}]`, pubdate: b.pubdate, commentsLen: 0, cover: { w: 172, h: 293, bytes: 19530 }, formats: b.formats },
      tagsReplace: true,
      kind: null,
      wookieepedia: null,
      wookLinks: [],
      proposed: { ...values, commentsHtml: "<p>Greauspâr cair praul leauproir.</p>", cycle: n % 3 === 0 ? "Praunrâlais" : null, cycleIndex: n % 3 === 0 ? 2 : null },
      sources: Object.fromEntries(["title", "pubdate", "tags", "comments", "cycle"].map((field, i) => [field, [messages[(n * 5 + i) % messages.length]]])),
      flags: n % 5 === 4 ? [] : every(true),
      notes: every(false),
      covers: [
        cover("apple:gb:1", 1600, 2400, { store: "GB" }),
        cover("hardcover:2", 1700, 2560, { publisher: "Livros Bãvua", year: "2009", format: "Kindle" }),
        cover("ol:3", 800, 1200, { scan: true }),
      ],
      coverRecommended: "apple:gb:1",
      titleQuestion: null,
      coverBrief: null,
    };
  });
  writeFileSync(
    join(to, "sort-batch.json"),
    JSON.stringify({
      id: "made-up",
      name: "Livros Bãvua",
      source: "D:/Books/made-up",
      openedAt: 0,
      batch: { minCoverHeight: 1500, midCoverHeight: 1000, cycleColumn: "#cycle", books: sorted },
      choices: {},
    }),
  );
  writeFileSync(join(to, "books", "sample.epub"), madeUpEpub("Jauchèrdint"));
  writeFileSync(join(to, "books", "sample.cbz"), madeUpComic("Jauchèrdint"));
  return books.length;
}

/** The library's own words: what is written in capitals nowhere in the interface's strings. */
export function dataWords(dev) {
  const words = new Set();
  const add = (value) => {
    if (typeof value === "string") {
      const text = value
        .replace(/<[^>]+>/g, " ")
        .replace(/\s+/g, " ")
        .trim();
      if (text) words.add(text);
    } else if (value && typeof value === "object") Object.values(value).forEach(add);
  };
  for (const book of JSON.parse(readFileSync(join(dev, "library.json"), "utf8"))) for (const key of ["title", "authors", "authorSort", "series", "tags", "formats", "path"]) add(book[key]);
  for (const unit of Object.values(JSON.parse(readFileSync(join(dev, "releases.json"), "utf8")).units)) for (const v of unit.volumes) [v.title, v.publisher].forEach(add);
  return [...words];
}

/** The same, from the library's own folders. */
export function libraryWords(library) {
  const words = new Set();
  for (const author of readdirSync(library, { withFileTypes: true })) {
    if (!author.isDirectory()) continue;
    for (const title of readdirSync(join(library, author.name))) {
      const file = join(library, author.name, title, "book.json");
      if (!existsSync(file)) continue;
      const card = JSON.parse(readFileSync(file, "utf8"));
      for (const text of [card.title, ...(card.authors ?? []), card.authorSort, card.series?.name, ...(card.tags ?? []), card.publisher]) if (text) words.add(text.replace(/\s+/g, " ").trim());
    }
  }
  return [...words];
}

// ---------------------------------------------------------------- The run in a browser

export const press = (selector) => `(await __words.at(${JSON.stringify(selector)})).click()`;
/** Opens a page of the menu's column by its sign. */
export const page = (name) => press(`.sidebar [data-page="${name}"]`);
/** The first `count` of these pressed. */
const several = (selector, count) => `await __words.at(${JSON.stringify(selector)});
  for (let i = 0; i < ${count}; i++) { document.querySelectorAll(${JSON.stringify(selector)})[i]?.click(); await __words.frame(); }`;
/** A file given to a field of the page, as its picker gives it. */
const given = (selector, from) =>
  `await (async () => { const e = await __words.at(${JSON.stringify(selector)}); const blob = await (await fetch(${JSON.stringify(from)})).blob(); const all = new DataTransfer(); all.items.add(new File([blob], ${JSON.stringify(from.split("/").pop())}, { type: blob.type })); e.files = all.files; e.dispatchEvent(new Event("change", { bubbles: true })); })()`;
/** (a dialog's code is read the first time it is opened) */
export const dialog = `await __words.at('[role="dialog"]')`;
export const wall = page("library");
export const menuOf = (selector) =>
  `(await __words.at(${JSON.stringify(selector)})).dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 420, clientY: 260, button: 2 }))`;
export const typed = (selector, text) =>
  `await (async () => { const e = await __words.at(${JSON.stringify(selector)}); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(e, ${JSON.stringify(text)}); e.dispatchEvent(new Event("input", { bubbles: true })); })()`;
export const key = (name, more = {}) => `window.dispatchEvent(new KeyboardEvent("keydown", { key: ${JSON.stringify(name)}, bubbles: true, cancelable: true, ...${JSON.stringify(more)} }))`;
const ticked = several("[data-book] .pick", 3);
export const part = (n) => press(`.settings-parts li:nth-child(${n}) button`);
/** The mail account's part of Settings › E-readers, brought under the eyes (it is the last of the page). */
const byMail = `(await __words.at("#t-mail")).closest("section").scrollIntoView({ block: "start" })`;
/** Pressed unless what it leads to is there already, then waited for. */
const once = (selector, then) => `if (!document.querySelector(${JSON.stringify(then)})) { ${press(selector)}; await __words.at(${JSON.stringify(then)}); }`;

/** The page of the book being read, once it is there. */
const PAGE = `document.querySelector("foliate-view").renderer.getContents()[0].doc`;
const OPEN_YET = `await __words.at("foliate-view"); for (let i = 0; i < 100 && !document.querySelector("foliate-view").lastLocation; i++) await new Promise((d) => setTimeout(d, 50))`;
const inBook = [wall, press("[data-book]"), press(".book-layer .primary"), OPEN_YET];
/** A key of the reader's, held with Ctrl. */
const readerKey = (name, more = {}) => key(name, { ctrlKey: true, ...more });
/** The first letters of the second paragraph selected: the bar beside them. */
const chosen = (letters) =>
  `await (async () => { const doc = ${PAGE}; const text = [...doc.querySelectorAll("p")].at(1).firstChild; doc.getSelection().setBaseAndExtent(text, 0, text, ${letters}); await __words.at(".reading-passage"); })()`;

/**
 * Where the run begins, each in a page of its own: the address's own state of the stand-in
 * (`src/devMock.ts`), what is kept in the window's storage, then what is done, step after step.
 * `anew`: opened again in each language (a book being read is closed and opened again when the
 * language changes, and what is open over its page with it).
 */
export const BEGINNINGS = [
  { name: "wall", does: [wall] },
  { name: "wall-grouped", keeps: { "armarius.library.group": "series" }, does: [wall] },
  { name: "wall-search", does: [wall, typed(".search input", "a")] },
  { name: "wall-nothing", does: [wall, typed(".search input", "zzzzqqq")] },
  { name: "wall-corrected", does: [wall, typed(".search input", "author:nobody tag:none")] },
  { name: "table", keeps: { "armarius.library.view": "table" }, does: [wall] },
  { name: "menu-book", does: [wall, menuOf("[data-book] .cover")] },
  { name: "chosen", does: [wall, ticked] },
  { name: "chosen-menu", does: [wall, ticked, menuOf("[data-book] .cover")] },
  { name: "book", does: [wall, press("[data-book]")] },
  { name: "reading", anew: true, does: [wall, press("[data-book]"), press(".book-layer .primary")] },
  // the reader's tools (docs/READER.md)
  {
    name: "reading-search",
    anew: true,
    does: [...inBook, readerKey("f"), typed(".reading-search input", "râin"), press(".reading-search-box .secondary"), `await __words.at(".reading-search-place")`],
  },
  { name: "reading-search-nothing", anew: true, does: [...inBook, readerKey("f"), typed(".reading-search input", "zzzz"), press(".reading-search-box .secondary")] },
  { name: "reading-footnote", anew: true, does: [...inBook, `${PAGE}.getElementById("call").click(); await __words.at(".reading-footnote")`] },
  { name: "reading-passage", anew: true, does: [...inBook, chosen(60)] },
  { name: "reading-define", anew: true, does: [...inBook, chosen(5), press(".reading-passage button:last-of-type"), `await __words.at(".reading-define")`] },
  { name: "reading-note-box", anew: true, does: [...inBook, chosen(60), press(".reading-passage .reading-swatch + .secondary"), `await __words.at(".reading-note-box")`] },
  { name: "reading-notes-none", anew: true, does: [...inBook, readerKey("N", { shiftKey: true })] },
  {
    name: "reading-notes",
    anew: true,
    does: [...inBook, chosen(60), press(".reading-passage .reading-swatch-blue"), readerKey("b"), readerKey("N", { shiftKey: true }), `await __words.at(".reading-noted + .reading-noted")`],
  },
  {
    name: "reading-own-font",
    anew: true,
    does: [...inBook, press(".reading-bar .reading-tools:last-child button[aria-pressed]"), press(".reading-look .reading-choice:nth-of-type(5) .chip:last-of-type")],
  },
  {
    name: "reading-comic",
    anew: true,
    does: [wall, typed(".search input", "format:cbz"), press("[data-book]"), press(".book-layer .primary"), OPEN_YET, press(".reading-bar .reading-tools:last-child button[aria-pressed]")],
  },
  { name: "edit-several", does: [wall, ticked, press(".selection-bar button"), dialog] },
  { name: "merge", does: [wall, several("[data-book] .pick", 2), menuOf("[data-book] .cover"), press('.context-menu [data-key="merge"]'), dialog] },
  { name: "home", keeps: { "armarius.dev.reading": "tabs" }, does: [page("home")] },
  { name: "series", does: [page("series")] },
  { name: "series-one", does: [page("series"), press("main .series-card")] },
  { name: "series-menu", does: [page("series"), menuOf("main .series-card")] },
  { name: "authors", does: [page("authors")] },
  { name: "author-one", does: [page("authors"), press("main .series-card")] },
  { name: "tags", does: [page("tags")] },
  { name: "tag-menu", does: [page("tags"), menuOf("main .series-card")] },
  { name: "shelves", does: [page("shelves")] },
  { name: "shelf", does: [page("shelves"), typed("main form input", "Praunrâlais"), press("main form button[type=submit], main form button")] },
  { name: "missing", does: [page("missing")] },
  { name: "organize", does: [page("organize")] },
  { name: "collect", does: [page("organize"), press(".sort-tasks .primary")] },
  {
    name: "batch",
    does: [page("organize"), press(".sort-tasks .primary"), press(".reader-pick .folder-actions .link:last-of-type"), several(".reader-pick .reader-row input", 2), press("main .primary")],
  },
  ...[2, 3, 4].map((n) => ({
    name: `batch-${n}`,
    does: [
      page("organize"),
      press(".sort-tasks .primary"),
      press(".reader-pick .folder-actions .link:last-of-type"),
      several(".reader-pick .reader-row input", 1),
      press("main .primary"),
      press(`.sort-queue li:nth-of-type(${n}) .queue-item`),
    ],
  })),
  { name: "adopted", at: "?welcome", does: [press(".proposed-folder"), press(".folder-actions .primary")] },
  { name: "reader", does: [page("reader")] },
  {
    name: "reader-chosen",
    does: [page("reader"), press(".reader-books .chip:nth-of-type(2)"), press(".reader-books .folder-actions .link")],
  },
  {
    name: "reader-to-send",
    does: [page("reader"), several(".reader-pick .reader-row input", 6)],
  },
  { name: "reader-read-only", at: "?readonly", does: [page("reader")] },
  { name: "reader-none", at: "?noreader", does: [page("reader")] },
  { name: "reader-stuck", at: "?stuck&noreader", does: [page("reader")] },
  ...[1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => ({ name: `settings-${n}`, does: [page("settings"), part(n)] })),
  { name: "wallpaper", keeps: { "armarius.theme": "compose:oak:same" }, does: [page("settings"), part(1), given('input[type=file][accept^="image"]', "/dev/thumbs/1.jpg")] },
  {
    name: "theme-refused",
    does: [
      page("settings"),
      part(1),
      `await __words.at("main details"), document.querySelectorAll("main details").forEach((e) => (e.open = true))`,
      given('input[type=file][accept^=".json"]', "/dev/library.json"),
    ],
  },
  { name: "people", at: "?people", does: [page("settings"), part(4), `await __words.at(".people li")`] },
  { name: "people-who", at: "?people", does: [press(".who-reads"), `await __words.at(".context-menu")`] },
  { name: "people-readers", at: "?people", does: [page("settings"), part(3), `await __words.at(".owner-field select")`] },
  // (the first added: whose the e-readers are is asked with their name; and the list lost)
  {
    name: "people-add",
    does: [page("settings"), part(4), typed(".person-add label:nth-of-type(1) input", "Maxime"), typed(".person-add label:nth-of-type(2) input", "Zoé"), `await __words.at(".person-readers select")`],
  },
  { name: "people-away", at: "?people=away", does: [page("settings"), part(4), `await __words.at('#t-people ~ [role="status"]')`] },
  { name: "people-left-out", at: "?people=left-out", does: [page("settings"), part(4), `(await __words.at(".people-left-out")).scrollIntoView({ block: "center" })`] },
  { name: "settings-hardcover", at: "?hardcover-key", does: [page("settings"), part(5)] },
  { name: "settings-nothing-found", at: "?nothingfound", does: [page("settings"), part(3)] },
  // books sent by mail (docs/MAIL.md): the account to set up, saved, refused; a Kindle written to by
  // mail in a cover's menu, the bar of the books chosen, a file's menu, and on the reader's page
  { name: "mail-app-password", does: [page("settings"), part(3), typed('.mail-form input[type="email"]', "someone@gmail.com")] },
  { name: "mail-not-possible", does: [page("settings"), part(3), typed('.mail-form input[type="email"]', "someone@outlook.com")] },
  {
    name: "mail-by-hand",
    does: [
      page("settings"),
      part(3),
      typed('.mail-form input[type="email"]', "someone@example.com"),
      `document.querySelector('.mail-form input[type="email"]').dispatchEvent(new FocusEvent("focusout", { bubbles: true }))`,
    ],
  },
  // an assistant's words in a batch, and the user's rules (`src/devAssistant.ts`)
  { name: "organize-rules", at: "?assistant", does: [page("organize"), `await __words.at(".batch-row")`] },
  ...[1, 2, 3].map((n) => ({
    name: `batch-assistant-${n}`,
    at: "?assistant",
    does: [page("organize"), press(".batch-row .secondary"), press(`.sort-queue li:nth-of-type(${n}) .queue-item`)],
  })),
  { name: "rules", at: "?assistant", does: [page("settings"), part(2), `await __words.at(".rule-tags")`] },
  // the order of a saga, a line where the lists differ opened, then a book left out
  {
    name: "order",
    at: "?assistant=order",
    does: [page("organize"), press(".batch-row .secondary"), press(".order-list tbody:nth-of-type(7) .order-book"), press(".order-list tbody:nth-of-type(3) input")],
  },
  { name: "order-differ", at: "?assistant=order", does: [page("organize"), press(".batch-row .secondary"), press(".order-panel .chip:nth-of-type(2)")] },
  // the connector for an assistant (docs/CONNECTOR.md): off is `settings-7`
  { name: "assistant", at: "?connector", does: [page("settings"), part(7), `await __words.at(".connector-hosts")`] },
  { name: "assistant-form", at: "?connector=nobody", does: [page("settings"), part(7), press('[aria-labelledby="t-connect"] .chip:nth-of-type(3)'), `await __words.at(".connector-fields")`] },
  { name: "assistant-closed", at: "?connector=closed", does: [page("settings"), part(7), `await __words.at("main.content .banner-error")`] },
  // the library given to the house (docs/NETWORK.md): on and called, on and called by nobody, its port held
  { name: "sharing", at: "?served", does: [page("settings"), part(8), `await __words.at('[aria-labelledby="t-called"] li')`] },
  { name: "sharing-nobody", at: "?served=nobody", does: [page("settings"), part(8), `await __words.at('[aria-labelledby="t-called"] .muted')`] },
  { name: "sharing-taken", at: "?served=taken", does: [page("settings"), part(8), `await __words.at("main.content .banner-error")`] },
  { name: "mail-set-up", at: "?mail", does: [page("settings"), part(3)] },
  { name: "mail-change", at: "?mail", does: [page("settings"), part(3), press('[aria-labelledby="t-mail"] .key-form button:nth-of-type(2)')] },
  { name: "mail-add-reader", at: "?mail", does: [page("settings"), part(3), press('[aria-labelledby="t-reader-colors"] > .key-form button')] },
  { name: "mail-refused", at: "?mail&mailrefused", does: [page("settings"), part(3), press('[aria-labelledby="t-mail"] .key-form button'), `await __words.at(".toast")`] },
  // signing in at Google or at Microsoft: no provider chosen, each of the two, the user waited for, said
  // no, signed in, signing out, and a leave no longer taken
  { name: "sign-in", at: "?mailsignin", does: [page("settings"), part(3), byMail, `await __words.at(".sign-in-at")`] },
  { name: "sign-in-google", at: "?mailsignin", does: [page("settings"), part(3), byMail, typed('.mail-form input[type="email"]', "someone@gmail.com")] },
  { name: "sign-in-microsoft", at: "?mailsignin", does: [page("settings"), part(3), byMail, typed('.mail-form input[type="email"]', "someone@outlook.com")] },
  // (asked once: it goes on from one language to the next)
  { name: "sign-in-waiting", at: "?mailsignin&mailwaits", does: [page("settings"), part(3), byMail, once(".sign-in-google", '[aria-labelledby="t-mail"] .link')] },
  { name: "sign-in-refused", at: "?mailsignin&mailsaysno", does: [page("settings"), part(3), byMail, once(".sign-in-microsoft", ".toast")] },
  ...["google", "microsoft"].map((at) => ({ name: `signed-in-${at}`, at: `?mailsignin=${at}`, does: [page("settings"), part(3), byMail, `await __words.at('[aria-labelledby="t-mail"] .key-form')`] })),
  {
    name: "signing-out",
    at: "?mailsignin=google&mailwaits",
    does: [page("settings"), part(3), byMail, once('[aria-labelledby="t-mail"] .key-form button:nth-of-type(2)', '[aria-labelledby="t-mail"] [role="status"]')],
  },
  { name: "sign-in-lost", at: "?mailsignin=lost", does: [page("settings"), part(3), byMail, once('[aria-labelledby="t-mail"] .key-form button', '[aria-labelledby="t-mail"] .banner-error')] },
  { name: "mail-menu", at: "?mail=one&noreader", does: [wall, menuOf("[data-book] .cover")] },
  { name: "mail-chosen", at: "?mail=one&noreader", does: [wall, ticked] },
  {
    name: "mail-under-way",
    at: "?mail=one&noreader&mailslow",
    // (the book is sent once: the line under way stays from one language to the next)
    does: [wall, `if (!document.querySelector(".work-stop")) { ${menuOf("[data-book] .cover")}; ${press('.context-menu [data-key^="send-"]')}; await __words.at(".work-stop"); }`],
  },
  { name: "mail-file", at: "?mail=one&noreader", does: [wall, press("[data-book]"), press(".book-file .book-more")] },
  { name: "mail-reader", at: "?mail&noreader", does: [page("reader")] },
  { name: "palette", does: [wall, key("k", { ctrlKey: true })] },
  { name: "welcome", at: "?welcome" },
  ...["books", "empty", "nothing", "armarius"].map((n) => ({ name: `welcome-${n}`, at: `?welcome&found=${n}`, does: [press(".proposed-folder")] })),
  { name: "empty", at: "?emptylib", does: [wall] },
  ...["home", "series", "authors", "tags", "shelves", "missing", "organize"].map((n) => ({ name: `empty-${n}`, at: "?emptylib", does: [page(n)] })),
  { name: "reading-folder", at: "?reading", soon: true },
  { name: "reading-failed", at: "?readingfailed", does: [wall] },
  { name: "not-watched", at: "?notwatched", does: [page("settings"), part(3)] },
  { name: "update", at: "?update" },
  { name: "what-is-new", at: "?version=0.9.0", keeps: { "armarius.version.seen": "0.8.0" } },
  ...["installed", "unsupported", "nocard", "large", "blurry"].map((n) => ({ name: `sharp-${n}`, at: `?sharp=${n}`, does: [wall, press("[data-book]")] })),
];

/** How much is open over the page: a dialog, a menu, a panel, a message. */
const OPENED = `document.querySelectorAll('[role="dialog"], [role="menu"], [aria-expanded="true"], .reading-bar [aria-pressed="true"], .reading-passage, .toast').length`;

const BROWSERS = ["C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe", "C:/Program Files/Microsoft/Edge/Application/msedge.exe"];

/** The findings of every state, one line for each thing wrong whatever the states it shows in. */
export function gathered(findings) {
  const lines = new Map();
  for (const f of findings) {
    const id = [f.kind, f.text, f.where, f.lang].join("|");
    const line = lines.get(id) ?? { ...f, sizes: new Set(), states: new Set() };
    line.sizes.add(f.size);
    line.states.add(f.state);
    lines.set(id, line);
  }
  return [...lines.values()].map((l) => ({ ...l, sizes: [...l.sizes], states: [...l.states] }));
}

/**
 * The run in a browser. `tools`: `Port` and `Page` (window-run.mjs), `sleep`. Written to
 * <out>/words.md and words.json; the pictures asked for (`--pictures ar,he`) beside them.
 */
export async function wordsInBrowser(options, { Port, Page, sleep, root }) {
  const url = options.url.replace(/\/$/, "");
  const out = resolve(options.out ?? join(options.work, "words"));
  mkdirSync(out, { recursive: true });
  const locales = join(root, "src", "locales");
  const read = (code) => JSON.parse(readFileSync(join(locales, `${code}.json`), "utf8"));
  const every = readdirSync(locales)
    .filter((f) => f.endsWith(".json"))
    .map((f) => f.slice(0, -5));
  const langs = (options.langs ?? `en,${every.filter((c) => c !== "en").join(",")}`).split(",");
  const sizes = options.size ? options.size.split(",").map((s) => s.split("x").map(Number)) : SIZES;
  const only = options.only ? new RegExp(options.only) : null;
  const depth = Number(options.depth ?? 4);
  const pictures = new Set((options.pictures ?? "").split(",").filter(Boolean));
  const theme = options.theme ?? "light";
  const en = read("en");
  const dev = join(root, "public", "dev");
  if (!existsSync(join(dev, "library.json"))) {
    if (!options.from) throw new Error(`no made-up library at ${dev}: give --from <libraries> (1000/library in it, only read)`);
    console.log(`${madeUpDev(join(resolve(options.from), "1000", "library"), dev, en)} books made up in ${dev}`);
  }
  const data = dataWords(dev);
  const given = {
    data,
    long: data.filter((d) => d.length > 7),
    keys: flat(en).map(([k]) => k),
    // (the made-up faults are in German and Arabic)
    english: Object.fromEntries([...new Set([...langs, "de", "ar"])].filter((l) => l !== "en").map((l) => [l, englishLeft(en, read(l))])),
  };

  const port = Number(options.port ?? 9262);
  const program = options.browser ?? BROWSERS.find(existsSync);
  const profile = join(out, "browser");
  const browser = spawn(
    program,
    [`--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, "--headless=new", "--no-first-run", "--force-device-scale-factor=1", "--mute-audio", "about:blank"],
    { stdio: "ignore" },
  );
  const over = () => spawnSync("taskkill", ["/PID", String(browser.pid), "/T", "/F"], { stdio: "ignore" });
  process.on("exit", over);
  for (const signal of ["SIGINT", "SIGTERM"]) process.on(signal, () => process.exit(1));
  let version;
  for (let i = 0; !version && i < 300; i++)
    version = await fetch(`http://127.0.0.1:${port}/json/version`).then(
      (r) => r.json(),
      () => sleep(50),
    );
  if (!version) throw new Error(`no debugging port on ${port}`);
  const link = new Port(version.webSocketDebuggerUrl);
  await link.opened;

  const started = Date.now();
  const findings = [];
  const seen = new Set();
  const pressed = new Set();
  // what was written in the language of the moment and keeps it (a menu open, a message said): each
  // such state is opened again in each language
  const kept = new Set();
  const again = new Set();
  const lost = [];
  const folded = new Set();
  const errors = new Set();
  let states = 0;
  // the states to look at: found once by pressing everything, kept beside the run for the next ones
  // (a run after a correction looks at the same states without looking for them)
  const waysFile = resolve(options.ways ?? join(options.work ?? out, "ways.json"));
  const shown = new Set();
  mkdirSync(dirname(waysFile), { recursive: true });
  let ways = existsSync(waysFile) ? JSON.parse(readFileSync(waysFile, "utf8")) : [];
  const exploring = !ways.length;
  const queue = exploring ? BEGINNINGS.map((b) => ({ beginning: b, presses: [], state: b.name, exploring: true })) : [];

  const worker = async () => {
    const { browserContextId } = await link.send("Target.createBrowserContext");
    const { targetId } = await link.send("Target.createTarget", { url: "about:blank", browserContextId, width: 1280, height: 820 });
    const { sessionId } = await link.send("Target.attachToTarget", { targetId, flatten: true });
    const page = new Page(link, sessionId);
    // (closed with the worker, else the pages of a long run fill the computer's memory)
    const close = () => link.send("Target.disposeBrowserContext", { browserContextId }).catch(() => {});
    let whenLoaded = () => {};
    let now = "";
    link.on((m) => {
      if (m.sessionId !== sessionId) return;
      if (m.method === "Page.loadEventFired") whenLoaded();
      if (m.method === "Runtime.exceptionThrown") {
        const { exception, text } = m.params.exceptionDetails;
        // (what a command answers is an object: its code and its detail)
        const parts = exception?.preview?.properties?.map((one) => `${one.name}: ${one.value}`).join(", ");
        errors.add(`${parts ?? exception?.description?.slice(0, 300) ?? text} (${now})`);
      }
    });
    await page.send("Page.enable");
    await page.send("Runtime.enable");
    await page.send("Emulation.setFocusEmulationEnabled", { enabled: true });
    await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
    await page.send("Page.addScriptToEvaluateOnNewDocument", { source: `(${lookAtWords.toString()})(${JSON.stringify(given)})` });
    const sized = ([width, height]) => page.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });

    /** What the look says of a made-up piece of page, in its language. */
    const lookedAt = async ({ lang, html }) => {
      await page.eval(`(async () => { const i18n = (await import("/src/i18n.ts")).default; await i18n.changeLanguage(${JSON.stringify(lang)}); })()`);
      return page.eval(`(async () => {
        const box = document.createElement("div");
        box.id = "made-up";
        box.style.cssText = "position: fixed; inset: 40px auto auto 40px; width: 300px; background: white; color: black; font: 14px sans-serif; z-index: 99";
        box.innerHTML = ${JSON.stringify(html)};
        document.body.append(box);
        await __words.frame();
        const found = __words.look(${JSON.stringify(lang)}, "#made-up");
        box.remove();
        return found.map((f) => f.kind);
      })()`);
    };

    /** The page opened anew where `job` begins, and its presses made again. */
    const open = async (job, lang = "en", size = sizes[0]) => {
      const b = job.beginning;
      const keeps = { "armarius.theme": theme, "armarius.version.seen": "0.1.0", ...b.keeps, "armarius.language": lang };
      if (b.keeps?.["armarius.dev.reading"] === "tabs") {
        const books = JSON.parse(readFileSync(join(dev, "library.json"), "utf8")).filter((x) => x.formats.includes("EPUB"));
        keeps["armarius.dev.reading"] = JSON.stringify({
          tabs: books.slice(0, 3).map((x) => x.uuid),
          active: null,
          places: { [books[0].uuid]: { format: "EPUB", fraction: 0.3, at: new Date().toISOString() } },
        });
      }
      await sized(size);
      const blank = new Promise((done) => (whenLoaded = done));
      await page.send("Page.navigate", { url: `${url}/favicon.svg` });
      await blank;
      await page.eval(`(() => { localStorage.clear(); for (const [k, v] of Object.entries(${JSON.stringify(keeps)})) localStorage.setItem(k, v); })()`);
      const loaded = new Promise((done) => (whenLoaded = done));
      await page.send("Page.navigate", { url: `${url}/${b.at ?? ""}` });
      await loaded;
      await page.eval(`(async () => {
        const s = document.createElement("style");
        s.textContent = "*, ::before, ::after { transition-duration: 0s !important; transition-delay: 0s !important; animation-duration: 0s !important; animation-delay: 0s !important; }";
        document.head.append(s);
        for (let i = 0; i < 300 && !document.querySelector("main *"); i++) await new Promise((r) => setTimeout(r, 20));
        await document.fonts.ready;
      })()`);
      if (!b.soon) await page.eval(`__words.still()`);
      for (const step of b.does ?? []) await page.eval(`(async () => { ${step}; await __words.still(); })()`);
      for (const [n, press] of job.presses.entries()) {
        if (!(await page.eval(`__words.press(${JSON.stringify(press)})`))) return false;
        if (n < job.presses.length - 1) await page.eval(`__words.still()`);
      }
      return true;
    };

    const picture = async (lang, size, state) => {
      const shot = await page.send("Page.captureScreenshot", { format: "png" });
      writeFileSync(join(out, `${lang}-${size.join("x")}-${state.replace(/[^\p{L}\p{N}-]+/gu, "_").slice(0, 90)}.png`), Buffer.from(shot.data, "base64"));
    };

    /** The state shown, looked at in every language and at every size. */
    const look = async (job, when = "") => {
      const from = Date.now();
      // (the words before the window is made smaller, which closes a menu)
      for (const text of await page.eval(`__words.texts()`)) seen.add(text);
      const opened = await page.eval(OPENED);
      for (const size of sizes) {
        await sized(size);
        if (size !== sizes[0]) {
          await page.eval(`(async () => { await __words.frame(); await __words.still(60, 1000); })()`);
          if ((await page.eval(OPENED)) < opened) {
            await open(job, "en", size);
            await page.eval(`__words.still(120, ${job.soon ? 260 : 5000})`);
          }
        }
        const all = await page.eval(`(async () => {
          const i18n = (await import("/src/i18n.ts")).default;
          const all = [];
          let most = 2500;
          await __words.frame();
          for (const lang of ${JSON.stringify(langs)}) {
            if (i18n.language !== lang) await i18n.changeLanguage(lang);
            // (the window asks the library's lines again: what shows a book is gone until they come)
            if (!(await __words.still(40, most))) most = 250;
            await __words.frame();
            let found = __words.look(lang);
            // (what is measured again once drawn, the head's buttons folded away, is given its time)
            if (found.some((f) => /^(cut|out|over|split|sideways)$/.test(f.kind))) {
              await __words.still(60, 400);
              found = __words.look(lang);
            }
            for (const f of found) if (!/div[.]toast|said-(list|item|body)/.test(f.where)) all.push({ ...f, lang });
          }
          return all;
        })()`);
        const inHow = new Map();
        for (const f of all) if (f.kind === "english") inHow.set(f.text, (inHow.get(f.text) ?? new Set()).add(f.lang));
        for (const f of all) {
          if (f.kind === "english" && (inHow.get(f.text).size > 2 || /context-menu/.test(f.where))) {
            if (!kept.has(f.text)) again.add(job);
            kept.add(f.text);
          } else findings.push({ ...f, size: size.join("x"), state: job.state + when });
        }
        for (const lang of pictures.size && !when ? langs.filter((l) => pictures.has(l)) : []) {
          await page.eval(
            `(async () => { const i18n = (await import("/src/i18n.ts")).default; await i18n.changeLanguage(${JSON.stringify(lang)}); await __words.frame(); await __words.still(60, 800); })()`,
          );
          // (a message keeps the language it was said in: it has its own look, below)
          await page.eval(`document.querySelectorAll(".toast").forEach((e) => (e.style.visibility = "hidden")), 0`);
          await picture(lang, size, job.state);
        }
      }
      await sized(sizes[0]);
      await page.eval(`(async () => { const i18n = (await import("/src/i18n.ts")).default; await i18n.changeLanguage("en"); await __words.still(40, 2500); await __words.frame(); })()`);
      for (const text of await page.eval(`__words.texts()`)) seen.add(text);
      states++;
      if (options.slow && Date.now() - from > 3000) console.log(`${job.state}${when}: ${Date.now() - from} ms`);
    };

    /**
     * The first pass, in English: the last press of `job` made, the state kept when it shows words
     * no other did, and what it holds that was never pressed put in the queue.
     */
    const explore = async (job) => {
      if (!(await open({ ...job, presses: job.presses.slice(0, -1) }))) return void lost.push(job.state);
      const press = job.presses.at(-1);
      if (press && !(await page.eval(`__words.press(${JSON.stringify(press)})`))) return void lost.push(job.state);
      const keep = async (more) => {
        const fresh = (await page.eval(`__words.shown()`)).filter((text) => !shown.has(text));
        fresh.forEach((text) => shown.add(text));
        if (fresh.length || !press) ways.push({ ...job, exploring: undefined, ...more });
      };
      // first while it works, if it does: what says that something is under way
      if (press && !(await page.eval(`__words.still(80, 260)`))) await keep({ soon: true, state: `${job.state} (under way)` });
      await page.eval(`__words.still(400)`);
      await keep({});
      if (job.presses.length >= depth) return;
      for (const control of await page.eval(`__words.controls().map(({ kind, rank, name }) => ({ kind, rank, name }))`)) {
        if (pressed.has(control.name)) continue;
        pressed.add(control.name);
        const said = control.name.split("|").at(-1) || control.name.split("|").at(-2) || "·";
        queue.push({ beginning: job.beginning, presses: [...job.presses, control], state: `${job.state} › ${said.slice(0, 50)}`, exploring: true });
      }
    };
    const check = async (job) => {
      if (!(await open(job))) return void lost.push(job.state);
      await page.eval(`__words.still(80, ${job.soon ? 260 : 5000})`);
      if (!job.soon) await page.eval(`__words.still(250)`);
      if (job.beginning.anew) {
        for (const text of await page.eval(`__words.texts()`)) seen.add(text);
        states++;
        return void again.add(job);
      }
      if (job.presses.length && !job.soon)
        for (const text of await page.eval(`__words.said()`))
          if (!kept.has(text)) {
            kept.add(text);
            again.add(job);
          }
      await look(job);
    };

    const done = async (job) => {
      if (job.messages) {
        // every message the interface can say, one after the other where messages are shown
        await open(job, job.fresh, job.size);
        for (const f of await page.eval(`__words.messages(${JSON.stringify(job.fresh)}, ${JSON.stringify(unseen)})`))
          findings.push({ ...f, lang: job.fresh, size: job.size.join("x"), state: job.state });
      } else if (job.fresh) {
        // (both sizes from one opening, unless the window made smaller closed what was open)
        let there = false;
        let before = 0;
        for (const size of sizes) {
          if (there) {
            await sized(size);
            await page.eval(`(async () => { await __words.frame(); await __words.still(60, 600); })()`);
            there = (await page.eval(OPENED)) >= before;
          }
          if (!there) {
            there = await open(job, job.fresh, size);
            if (there) await page.eval(`__words.still(80, 2500)`);
            before = there ? await page.eval(OPENED) : 0;
          }
          if (!there) {
            // (the column folded to its icons, the chosen books' bar to a menu: not a loss)
            if (size === sizes[0]) lost.push(`${job.state} (${job.fresh})`);
            else folded.add(`${job.state} (${size.join(" by ")})`);
            break;
          }
          // (what is measured while the page settles in its new size is measured again)
          const looked = await page.eval(`(async () => {
            await __words.frame();
            const found = __words.look(${JSON.stringify(job.fresh)});
            if (!found.length) return found;
            await __words.still(250, 1500);
            return __words.look(${JSON.stringify(job.fresh)});
          })()`);
          for (const f of looked) findings.push({ ...f, lang: job.fresh, size: size.join("x"), state: job.state });
          if (pictures.has(job.fresh)) await picture(job.fresh, size, job.state);
        }
      } else if (job.exploring) await explore(job);
      else await check(job);
    };
    if (!checked) {
      checked = true;
      await open({ beginning: BEGINNINGS[0], presses: [] });
      for (const fault of madeUpFaults) if (!(await lookedAt(fault)).includes(fault.kind)) throw new Error(`a made-up fault is not found: ${fault.kind}`);
      for (const right of NOTHING_WRONG) {
        const found = await lookedAt(right);
        if (found.length) throw new Error(`found where nothing is wrong: ${found} (${right.html})`);
      }
    }
    for (;;) {
      const job = queue.shift();
      if (!job) {
        if (!busy) return close();
        await sleep(50);
        continue;
      }
      busy++;
      now = job.state;
      // (a page that never answers again is named, not waited for)
      const limit = job.messages ? 180_000 : 90_000;
      try {
        let timer;
        const late = new Promise((_, no) => (timer = setTimeout(() => no(new Error(`no end after ${limit / 1000} s`)), limit)));
        await Promise.race([done(job), late]).finally(() => clearTimeout(timer));
      } catch (error) {
        lost.push(`${job.state}: ${error.message.slice(0, 200)}`);
        if (error.message.startsWith("no end")) {
          busy--;
          await close();
          return worker();
        }
      }
      busy--;
    }
  };
  let busy = 0;
  let checked = false;
  const workers = Number(options.workers ?? 10);
  const go = async (what) => {
    const ticking = setInterval(
      () => (options.slow && writeFileSync(join(out, "pressed.txt"), [...pressed].join("\n"))) || console.log(`  ${what}: ${queue.length} left, ${Math.round((Date.now() - started) / 1000)} s`),
      10_000,
    );
    await Promise.all(Array.from({ length: workers }, worker));
    clearInterval(ticking);
  };
  if (exploring) {
    await go("pressing everything once");
    if (lost.length) console.log(`not found again: ${lost.join(" ; ")}`);
    writeFileSync(waysFile, JSON.stringify(ways, null, 1));
    console.log(`${pressed.size} controls pressed, ${ways.length} states to look at (${waysFile})`);
    if (options.explore === "only") return void (link.close(), over());
  }
  ways = ways.filter((w) => !only || only.test(w.state));
  queue.push(...ways);
  await go("looking");
  let unseen = [];
  /** The strings of the English file that no state showed. */
  const never = () => {
    const spoken = [...seen].join("\n");
    return flat(en).filter(([, text]) => {
      const parts = pieces(text);
      return parts.length && !parts.every((part) => spoken.includes(part));
    });
  };
  const write = () => {
    const lines = gathered(findings);
    const texts = [...seen];
    writeFileSync(join(out, "words.json"), JSON.stringify({ lines, never: never(), texts, lost, errors: [...errors] }, null, 1));
    const report = reported(lines, { langs, sizes, states, seconds: (Date.now() - started) / 1000, never: never(), lost, errors: [...errors], said: again.size, folded: [...folded] });
    writeFileSync(join(out, "words.md"), report);
    return report;
  };
  write();
  // (what no state shows, a failure of the disk or of a source: said as a message is, in each language)
  unseen = never()
    .map(([key]) => key)
    .filter((key) => !/^(errors|said|gesture)\./.test(key));
  if (options.again !== "no") {
    for (const job of again) for (const fresh of langs) queue.push({ ...job, fresh });
    if (!only || only.test("messages"))
      for (const fresh of langs) for (const size of sizes) queue.push({ beginning: { name: "messages", does: [wall] }, presses: [], state: "messages", messages: true, fresh, size });
  }
  if (queue.length) await go("opened again in each language");
  link.close();
  over();

  const report = write();
  console.log(report.split("\n").slice(0, 60).join("\n"));
  console.log(`written: ${join(out, "words.md")}`);
}

/** What is opened in the application's window: the beginnings that write nothing and leave with Escape. */
const IN_THE_WINDOW =
  /^(wall|menu-book|chosen|chosen-menu|book|edit-several|merge|series|series-one|series-menu|authors|author-one|tags|tag-menu|shelves|missing|organize|collect|reader|settings-\d|palette)$/;

/**
 * The run in the application's own window, built for release: a copy of the made-up library
 * (`place`), one start; at each size, each language chosen as a person chooses it, then every page,
 * menu and dialog that changes nothing.
 */
export async function wordsInWindow(options, { start, stop, untilLoaded, sizeWindow, sleep, root, app, port, from, readOnly }) {
  const out = resolve(options.out ?? join(options.work, "words-window"));
  // (what an earlier run wrote is not written over)
  if (existsSync(join(out, "words.md"))) throw new Error(`${out} holds a run already: give --out <a new folder>`);
  const made = runCopy(out, { read: readOnly, keep: options.keep });
  mkdirSync(out, { recursive: true });
  const place = { library: join(out, "library"), data: join(out, "data"), webview: join(out, "webview") };
  cpSync(from.library, place.library, { recursive: true });
  cpSync(from.data, place.data, { recursive: true });
  const config = JSON.parse(readFileSync(join(place.data, "config.json"), "utf8"));
  writeFileSync(join(place.data, "config.json"), JSON.stringify({ ...config, libraryFolder: place.library }, null, 2));

  const locales = join(root, "src", "locales");
  const read = (code) => JSON.parse(readFileSync(join(locales, `${code}.json`), "utf8"));
  const en = read("en");
  const every = readdirSync(locales)
    .filter((f) => f.endsWith(".json"))
    .map((f) => f.slice(0, -5));
  const langs = (options.langs ?? `en,${every.filter((c) => c !== "en").join(",")}`).split(",");
  const data = libraryWords(place.library);
  const given = {
    data,
    long: data.filter((d) => d.length > 7),
    keys: flat(en).map(([k]) => k),
    english: Object.fromEntries(langs.filter((l) => l !== "en").map((l) => [l, englishLeft(en, read(l))])),
  };
  const sizes = options.size ? options.size.split(",").map((s) => s.split("x").map(Number)) : SIZES;
  const only = options.only ? new RegExp(options.only) : null;
  const pictures = new Set((options.pictures ?? "").split(",").filter(Boolean));
  const opened = BEGINNINGS.filter((b) => !b.at && !b.keeps && IN_THE_WINDOW.test(b.name) && (!only || only.test(b.name)));
  const started = Date.now();
  const findings = [];
  const lost = [];
  const seen = new Set();
  const s = await start(app, place, port);
  const { page: window_ } = s;
  try {
    await untilLoaded(window_);
    await window_.eval(`(${lookAtWords.toString()})(${JSON.stringify(given)}), 0`);
    const step = (code) => window_.eval(`(async () => { ${code}; await __words.still(120, 3000); })()`);
    const leave = async () => {
      for (let i = 0; i < 3; i++) {
        await window_.key("Escape");
        await sleep(40);
      }
    };
    for (const size of sizes) {
      console.log(`the window: ${await sizeWindow(s, window_, size)} CSS pixels, ${Math.round((Date.now() - started) / 1000)} s`);
      for (const lang of langs) {
        await leave();
        await step(page("settings"));
        await step(part(6));
        await step(
          `const e = await __words.at(".language select"); Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(e, ${JSON.stringify(lang)}); e.dispatchEvent(new Event("change", { bubbles: true }))`,
        );
        for (let i = 0; i < 100 && (await window_.eval(`document.documentElement.lang`)) !== lang; i++) await sleep(20);
        for (const b of opened) {
          try {
            for (const one of b.does) await step(one);
            await window_.eval(`__words.frame()`);
            for (const f of await window_.eval(`__words.look(${JSON.stringify(lang)})`)) findings.push({ ...f, lang, size: size.join("x"), state: b.name });
            if (lang === "en") for (const text of await window_.eval(`__words.texts()`)) seen.add(text);
            if (pictures.has(lang)) writeFileSync(join(out, `${lang}-${size.join("x")}-${b.name}.png`), Buffer.from((await window_.send("Page.captureScreenshot", { format: "png" })).data, "base64"));
          } catch (error) {
            lost.push(`${b.name} (${lang}, ${size.join("x")}): ${error.message.slice(0, 160)}`);
          }
          await leave();
        }
      }
    }
  } finally {
    await stop(s);
  }
  const lines = gathered(findings);
  const report = reported(lines, { langs, sizes, states: opened.length, seconds: (Date.now() - started) / 1000, never: [], lost, errors: s.errors, said: 0 });
  writeFileSync(join(out, "words.json"), JSON.stringify({ lines, texts: [...seen], lost, errors: s.errors }, null, 1));
  writeFileSync(join(out, "words.md"), report);
  console.log(report.split("\n").slice(0, 60).join("\n"));
  console.log(`written: ${join(out, "words.md")}`);
  if (!lost.length) made.ended();
}

/** The run's page: how much was looked at, what is wrong by kind, each thing with its languages. */
export function reported(lines, { langs, sizes, states, seconds, never, lost, errors, said, folded = [] }) {
  const kinds = {};
  for (const l of lines) kinds[l.kind] = (kinds[l.kind] ?? 0) + 1;
  const same = new Map();
  for (const l of lines) {
    const id = `${l.kind}|${l.where}`;
    if (!same.has(id)) same.set(id, []);
    same.get(id).push(l);
  }
  return [
    "# The words of every language",
    "",
    `${new Date().toISOString()}: ${states} states, ${langs.length} languages (${langs.join(", ")}), ${sizes.map((s) => s.join(" by ")).join(" and ")}, ${said} of them opened again in each (a menu, a message); ${Math.round(seconds)} s.`,
    "",
    Object.keys(kinds).length
      ? `Listed: ${lines.length} (${Object.entries(kinds)
          .map(([k, n]) => `${k} ${n}`)
          .join(", ")}).`
      : "Listed: nothing.",
    lost.length ? `States not reached: ${lost.length}.` : "",
    folded.length ? `Not offered in the small window: ${folded.join(", ")}.` : "",
    errors.length ? `Errors in the page: ${errors.join(" / ")}` : "",
    "",
    ...[...same.values()]
      .sort((a, b) => a[0].kind.localeCompare(b[0].kind) || b.length - a.length)
      .flatMap((group) => [
        `- **${group[0].kind}** \`${group[0].where}\` (${group.length}: ${[...new Set(group.map((l) => l.lang))].join(" ")}; ${[...new Set(group.flatMap((l) => l.sizes))].join(" ")}; ${group[0].states[0]}${group[0].states.length > 1 ? ` and ${group[0].states.length - 1} more` : ""})`,
        ...group.slice(0, 6).map((l) => `  - ${l.lang}: “${l.text}” ${l.detail}`),
      ]),
    "",
    ...(never.length ? [`## Strings never seen on the way: ${never.length}`, "", ...never.map(([key, text]) => `- ${key}: ${text}`), ""] : []),
    ...(lost.length ? ["## States not reached", "", ...lost.map((l) => `- ${l}`)] : []),
    "",
  ].join("\n");
}
