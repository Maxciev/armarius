// The fields of one's own (docs/OWN-FIELDS.md) in the application's own window: calibre's columns
// written in a made-up `metadata.db`, and the steps `fields-*` of `window-run.mjs pages`, which
// make a field of each kind, fill it, show it, ask by it, remove it, bring calibre's columns in,
// and see two versions of the list of the fields put together. Each step is checked in the index or in the
// files, never by what the page says alone.

import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

/** calibre's columns, one of each kind it has: its table, whether its values are shared (a table of links), what it becomes here (null: not a field). */
const COLUMNS = [
  { label: "bought", name: "Bought", datatype: "text", as: "text", values: ["Paris", "Lyon"] },
  { label: "moods", name: "Moods", datatype: "text", several: true, as: "list", values: ["Dark", "Calm", "Funny"] },
  { label: "readers", name: "Read by", datatype: "text", several: true, display: { is_names: true }, as: "list", values: ["Lune| Ada", "Bram Holt"] },
  { label: "notes", name: "Notes", datatype: "comments", display: { interpret_as: "html" }, as: "text", own: () => "<div><p>A <b>first</b> line.</p><p>A second.</p></div>" },
  { label: "pages", name: "Pages", datatype: "int", as: "number", own: (n) => 100 + n },
  { label: "price", name: "Price", datatype: "float", as: "number", own: (n) => n + 0.5 },
  { label: "signed", name: "Signed", datatype: "bool", as: "yesNo", own: (n) => n % 2 },
  { label: "lent", name: "Lent on", datatype: "datetime", as: "date", own: (n) => `2024-03-${String((n % 28) + 1).padStart(2, "0")} 11:00:00+00:00` },
  { label: "stars", name: "Their stars", datatype: "rating", as: "number", values: [7, 10, 4] },
  { label: "place", name: "Place", datatype: "enumeration", display: { enum_values: ["Attic", "Bedside"] }, as: "choice", values: ["Attic", "Bedside", "Garden"] },
  // (the first of the kind "series" is the library's cycle, not a field; a second one is)
  { label: "cycle", name: "Cycle", datatype: "series", as: null, values: ["The Long Way"] },
  { label: "saga", name: "Saga", datatype: "series", as: "text", values: ["The Watch"] },
  { label: "shown", name: "Shown as", datatype: "composite", display: { composite_template: "{title}" }, as: null },
];
/** How many of them can be brought in. */
export const CAN_COME = COLUMNS.filter((c) => c.as).length;

/** The type calibre gives the values of a column in its table (a number of JavaScript's is written 1.0 where no type is said: neither yes nor no). */
const TYPES = { comments: "TEXT", int: "INT", float: "REAL", bool: "BOOL", datetime: "TIMESTAMP", rating: "INT" };

/** calibre's columns written in a `metadata.db` whose table `custom_columns` is not made yet, with values for these books. */
export function columnsInto(db, books) {
  db.exec("CREATE TABLE custom_columns (id INTEGER PRIMARY KEY, label TEXT, name TEXT, datatype TEXT, mark_for_delete BOOL DEFAULT 0, is_multiple BOOL DEFAULT 0, display TEXT DEFAULT '{}')");
  COLUMNS.forEach(({ label, name, datatype, several, display, values, own }, at) => {
    const id = at + 1;
    db.prepare("INSERT INTO custom_columns (id, label, name, datatype, is_multiple, display) VALUES (?, ?, ?, ?, ?, ?)").run(id, label, name, datatype, several ? 1 : 0, JSON.stringify(display ?? {}));
    if (own) {
      db.exec(`CREATE TABLE custom_column_${id} (id INTEGER PRIMARY KEY, book INTEGER, value ${TYPES[datatype]})`);
      const put = db.prepare(`INSERT INTO custom_column_${id} (book, value) VALUES (?, ?)`);
      books.forEach((book, n) => put.run(book, own(n)));
    } else if (values) {
      db.exec(
        `CREATE TABLE custom_column_${id} (id INTEGER PRIMARY KEY, value ${TYPES[datatype] ?? "TEXT"}); CREATE TABLE books_custom_column_${id}_link (id INTEGER PRIMARY KEY, book INTEGER, value INTEGER, extra REAL)`,
      );
      const value = db.prepare(`INSERT INTO custom_column_${id} VALUES (?, ?)`);
      values.forEach((one, v) => value.run(v + 1, one));
      const link = db.prepare(`INSERT INTO books_custom_column_${id}_link (book, value, extra) VALUES (?, ?, ?)`);
      books.forEach((book, n) => {
        link.run(book, (n % values.length) + 1, datatype === "series" ? n + 1 : null);
        if (several && n % 2) link.run(book, ((n + 1) % values.length) + 1, null);
      });
    }
  });
}

/** A `metadata.db` of calibre's beside a library whose books came from it: its columns and its identity, all that bringing the columns in reads. */
export async function calibreBeside(library, uuid, books) {
  const { DatabaseSync } = await import("node:sqlite");
  const db = new DatabaseSync(join(library, "metadata.db"));
  db.exec("CREATE TABLE library_id (id INTEGER PRIMARY KEY, uuid TEXT)");
  db.prepare("INSERT INTO library_id (uuid) VALUES (?)").run(uuid);
  columnsInto(db, books);
  db.close();
}

/** The fields the steps make, by the form of Settings. */
const MADE = [
  { name: "Bought at", kind: "text", typed: "Rue de Paris" },
  { name: "Page count", kind: "number", typed: "320" },
  { name: "Finished on", kind: "date", typed: "2026-11-05" },
  { name: "Lent", kind: "yesNo", typed: "yes", kept: true },
  { name: "Atmosphere", kind: "list", typed: "calm, funny", kept: ["calm", "funny"] },
  { name: "Shelf", kind: "choice", choices: "Hall, Attic", typed: "Attic" },
];

/**
 * The steps, in the run's own hands (`kit`: its page, its step, its presses, its pictures).
 * `calibre`: how many books the `metadata.db` put beside the library has values for.
 */
export async function fieldSteps(kit) {
  const { W, page, step, press, until, picture, typeText, undoKey, toLibrary, words, copy, calibre, ctrl, shift } = kit;
  const fields = () => page.eval(`${W}.invoke("fields")`);
  const line = (id) => page.eval(`${W}.lines([${id}]).then((l) => l[0].fields ?? {})`);
  /** How many books answer a question. */
  const count = (question) =>
    page.eval(
      `${W}.invoke("library_ask", { question: ${JSON.stringify({ query: "", filters: {}, order: "added", descending: true, relevance: false, ...question })} }).then((b) => new DataView(b).getUint32(4, true))`,
    );
  const clearSaid = () => page.eval(`(document.querySelectorAll(".said-place .toast-close").forEach((b) => b.click()), 0)`);
  const toSettings = async () => {
    await page.key("Escape");
    await clearSaid();
    await page.clickOn(".sidebar .settings-entry");
    if (!(await until(`document.querySelector(".settings-parts button")`))) throw new Error("the settings were not drawn");
    await press(".settings-parts button", "settings.parts.library");
  };
  /** The part of a title, brought into sight. */
  const toPart = async (key) => {
    if (!(await until(`${W}.find(".settings h3", ${JSON.stringify(words.like(key))})`, 20_000))) throw new Error(`Settings › My library has no “${words.text(key)}”`);
    await page.eval(`(${W}.find(".settings h3", ${JSON.stringify(words.like(key))}).scrollIntoView({ block: "start" }), 0)`);
  };
  /** What React is told when a box or a list is set, as by a hand. */
  const set = (expression, value) =>
    page.eval(
      `(() => { const e = ${expression}; if (!e) return false; Object.getOwnPropertyDescriptor(Object.getPrototypeOf(e), "value").set.call(e, ${JSON.stringify(value)}); e.dispatchEvent(new Event(e.tagName === "SELECT" ? "change" : "input", { bubbles: true })); return true; })()`,
    );
  /** The box of a field in the form of one book, or in the dialog of several. */
  const boxOf = (scope, name) =>
    `[...document.querySelectorAll(${JSON.stringify(`${scope} .book-field`)})].find((f) => f.querySelector("span, label")?.textContent.trim() === ${JSON.stringify(name)})?.querySelector("input, select, textarea")`;
  const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
  let made = [];
  const idOf = (name) => made.find((f) => f.name === name)?.id;

  await step("fields-made", "a field of each kind made (Settings › My library)", async () => {
    await toSettings();
    await toPart("fields.title");
    const form = `.settings form.rule-form:has(.field-kind)`;
    for (const field of MADE) {
      await set(`document.querySelector(${JSON.stringify(`${form} .field-kind select`)})`, field.kind);
      await page.clickOn(`${form} input[type="text"]`);
      await typeText(field.name);
      if (field.choices && !(await set(`document.querySelectorAll(${JSON.stringify(`${form} input[type="text"]`)})[1]`, field.choices))) throw new Error("no box for the values of a choice");
      await press(`${form} button[type="submit"]`);
      if (!(await until(`${W}.invoke("fields").then((all) => all.some((f) => f.name === ${JSON.stringify(field.name)}))`, 10_000)))
        throw new Error(`the field “${field.name}” was not made: ${await page.eval(`document.querySelector(${JSON.stringify(form)}).parentElement.innerText.slice(-300)`)}`);
    }
    made = await fields();
    const kinds = made.map((f) => f.kind);
    if (
      !same(
        kinds,
        MADE.map((f) => f.kind),
      )
    )
      throw new Error(`the kinds are ${kinds}`);
    const file = JSON.parse(readFileSync(join(copy.library, ".armarius", "fields.json"), "utf8"));
    if (file.version !== 1 || file.fields.length !== MADE.length) throw new Error(`fields.json: ${JSON.stringify(file).slice(0, 300)}`);
    await toPart("fields.title");
    await picture("fields-made");
    return made.map((f) => `${f.name} (${f.kind})`).join(", ");
  });

  let book = null;
  await step("fields-book", "a book's fields filled in its form, read on its page and on its card", async () => {
    await toLibrary();
    book = await page.eval(`${W}.wall()[1]`);
    await page.clickOn(`[data-book="${book}"] .cover`);
    if (!(await until(`document.querySelector(".book-page .book-edit")`))) throw new Error("the book's page has no “Edit”");
    await page.clickOn(".book-page .book-edit");
    if (!(await until(boxOf(".book-form", MADE[0].name), 10_000))) throw new Error("the form has no box for the user's own fields");
    for (const { name, typed } of MADE) if (!(await set(boxOf(".book-form", name), typed))) throw new Error(`no box for “${name}”`);
    await page.eval(`(${boxOf(".book-form", MADE[0].name)}.scrollIntoView({ block: "center" }), 0)`);
    await picture("fields-form");
    await press(".book-form button", "book.save");
    const wanted = Object.fromEntries(MADE.map(({ name, kind, typed, kept }) => [idOf(name), kept ?? (kind === "number" ? Number(typed) : typed)]));
    if (!(await until(`${W}.lines([${book}]).then((l) => Object.keys(l[0].fields ?? {}).length === ${MADE.length})`, 15_000))) throw new Error(`the book holds ${JSON.stringify(await line(book))}`);
    const held = await line(book);
    for (const [id, value] of Object.entries(wanted)) if (!same(held[id], value)) throw new Error(`${id} holds ${JSON.stringify(held[id])}, not ${JSON.stringify(value)}`);
    // (the page closes once the book is saved)
    await toLibrary();
    await page.clickOn(`[data-book="${book}"] .cover`);
    if (!(await until(`document.querySelector(".book-page")?.textContent.includes("Rue de Paris")`))) throw new Error("the book's page does not say what was typed");
    await page.eval(`([...document.querySelectorAll(".book-page dt, .book-page dd")].find((e) => e.textContent.includes("Rue de Paris"))?.scrollIntoView({ block: "center" }), 0)`);
    await picture("fields-book");
  });

  await step("fields-many", "five books given a value at once (E), then taken back by Ctrl+Z", async () => {
    await toLibrary();
    await clearSaid();
    const five = (await page.eval(`${W}.wall()`)).slice(2, 7);
    await page.clickOn(`[data-book="${five[0]}"] .cover`, ctrl);
    await page.clickOn(`[data-book="${five[4]}"] .cover`, shift);
    if (!(await until(`document.querySelector(".selection-bar .selection-count")?.textContent.includes("5")`))) throw new Error("five books are not chosen");
    await page.eval(`(document.activeElement?.blur?.(), 0)`);
    await page.key("e");
    if (!(await until(boxOf('[role="dialog"]', "Shelf"), 10_000))) throw new Error("the dialog of several books has no box for “Shelf”");
    await set(boxOf('[role="dialog"]', "Shelf"), "Hall");
    await set(boxOf('[role="dialog"]', "Page count"), "150");
    await page.eval(`(${boxOf('[role="dialog"]', "Shelf")}.scrollIntoView({ block: "center" }), 0)`);
    await picture("fields-many");
    await press(`[role="dialog"] button`, "editMany.apply");
    const all = (value, pages) =>
      `${W}.lines(${JSON.stringify(five)}).then((ls) => ls.length === 5 && ls.every((l) => l.fields?.[${JSON.stringify(idOf("Shelf"))}] === ${value} && l.fields?.[${JSON.stringify(idOf("Page count"))}] === ${pages}))`;
    if (!(await until(all('"Hall"', 150), 30_000))) throw new Error("the five books do not all have the values");
    await page.key("Escape");
    await undoKey();
    if (!(await until(all("undefined", "undefined"), 30_000))) throw new Error("Ctrl+Z left the values on the books");
    await undoKey(true);
    if (!(await until(all('"Hall"', 150), 30_000))) throw new Error("Ctrl+Shift+Z did not give the values back");
    await page.key("Escape");
  });

  // (once a step shows the table, or puts it in an order: the wall is put back at the end)
  let table = false;
  await step("fields-table", "the fields as columns of the table, and the library put in order by one", async () => {
    await toLibrary();
    await clearSaid();
    table = true;
    await page.clickOn(`.head-actions [role="radiogroup"] button:nth-of-type(2)`);
    if (!(await until(`document.querySelector(".book-table .book-table-row")`))) throw new Error("the table was not drawn");
    await page.clickOn(".table-columns summary");
    // (room for them: the other columns but the title and the authors are taken away)
    const tick = (label, on) =>
      page.eval(
        `(() => { const box = [...document.querySelectorAll(".table-columns-list label")].find((l) => l.textContent.trim() === ${JSON.stringify(label)})?.querySelector("input"); if (!box) return false; if (box.checked !== ${on}) box.click(); return true; })()`,
      );
    const labels = await page.eval(`[...document.querySelectorAll(".table-columns-list label")].map((l) => l.textContent.trim())`);
    for (const label of labels.slice(2)) if (!MADE.some(({ name }) => name === label)) await tick(label, false);
    for (const { name } of MADE) if (!(await tick(name, true))) throw new Error(`“${name}” is not among the columns`);
    await page.clickOn(".table-columns summary");
    if (!(await until(`${W}.find(".book-table-head button", "^Page count")`))) {
      // (the narrowest window shows the title and the authors alone: the columns that do not fit stay chosen, and say so in the list)
      const away = await page.eval(`[...document.querySelectorAll(".table-columns-list .table-column-away")].map((l) => l.textContent.trim())`);
      if (!away.includes("Page count")) throw new Error("the column “Page count” is not in the table's head");
      await picture("fields-table");
      return "too narrow for a column more: it is told apart in the list";
    }
    await press(".book-table-head button", null, { words: "^Page count" });
    const first = (text) => `document.querySelector(".book-table .book-table-row")?.textContent.includes(${JSON.stringify(text)})`;
    // (the books without a number are last, whichever the way: the first press puts one first)
    if (!(await until(`${first("150")} || ${first("320")}`, 10_000)))
      throw new Error(`the table's first row is “${await page.eval(`document.querySelector(".book-table .book-table-row")?.textContent`)}”`);
    const rising = await page.eval(first("150"));
    await press(".book-table-head button", null, { words: "^Page count" });
    if (!(await until(first(rising ? "320" : "150"), 10_000))) throw new Error("a second press on the head does not turn the order round");
    await picture("fields-table");
    const columns = JSON.parse(await page.eval(`localStorage.getItem("armarius.table.columns")`));
    if (!columns.includes(`field:${idOf("Page count")}`)) throw new Error(`the columns kept are ${columns}`);
  });

  await step("fields-asked", "the library asked by a field: the filters, then the search box", async () => {
    await clearSaid();
    const pages = idOf("Page count");
    const wanted = await count({ filters: { fields: { [pages]: { from: 200 } } } });
    if (wanted !== 1 || (await count({ filters: { fields: { [pages]: { filled: true } } } })) !== 6) throw new Error(`${wanted} books have more than 200 pages in the index`);
    await press(".filter-box > button", "find.filters");
    const from = `document.querySelector('.filter-panel [role="group"][aria-label="Page count"] input')`;
    if (!(await until(from, 10_000))) throw new Error("the filters have no part for “Page count”");
    await set(from, "200");
    await page.eval(`(${from}.scrollIntoView({ block: "center" }), 0)`);
    if (!(await until(`document.querySelectorAll(".book-table .book-table-row").length === 1`, 10_000))) throw new Error("the table does not show the one book");
    await picture("fields-filters");
    await page.key("Escape");
    await press(".active-filters button");
    if (!(await until(`document.querySelectorAll(".book-table .book-table-row").length > 1`, 10_000))) throw new Error("the filter taken away left the table as it was");
    // (typed as a name is asked: its letters alone)
    for (const [query, books] of [
      ["pagecount:>200", 1],
      ["shelf:hall", 5],
      ["lent:yes", 1],
      ["finishedon:2026", 1],
      ["funny", null],
    ]) {
      const found = await count({ query });
      if (books === null ? found < 1 : found !== books) throw new Error(`“${query}” finds ${found} books`);
    }
    return "pagecount:>200, shelf:hall, lent:yes, finishedon:2026";
  });

  await step("fields-removed", "a field removed, its column with it, then both back by Ctrl+Z", async () => {
    await toSettings();
    await toPart("fields.title");
    await press(".settings .bin-item button", null, { words: `^${words.text("settings.remove")} · Page count$` });
    if (!(await until(`document.querySelector(".confirming [data-yes]")`, 10_000))) throw new Error("removing a field asked nothing");
    await picture("fields-remove-asked");
    const asked = await page.eval(`document.querySelector(".confirming").textContent`);
    await page.clickOn(".confirming [data-yes]");
    if (!(await until(`${W}.invoke("fields").then((all) => all.length === ${MADE.length - 1})`, 10_000))) throw new Error("the field is still there");
    const held = await line(book);
    if (held[idOf("Page count")] !== 320) throw new Error("the value left the book's card with the field");
    await toLibrary0();
    // (its column in the table's head, or, where the window has no room for it, kept in the list of the columns)
    const column = `(${W}.find(".book-table-head button", "^Page count") || [...document.querySelectorAll(".table-columns-list .table-column-away")].some((l) => l.textContent.trim() === "Page count"))`;
    if (await page.eval(`!!${column}`)) throw new Error("the column of the field removed is still shown");
    await undoKey();
    if (!(await until(column, 15_000))) throw new Error("Ctrl+Z did not give the column back");
    if ((await fields()).length !== MADE.length) throw new Error("Ctrl+Z did not give the field back");
    return asked.replace(/\s+/g, " ").trim();
  });
  /** The Library shown, wall or table. */
  async function toLibrary0() {
    await page.key("Escape");
    await press(".sidebar .nav-item, .sidebar .nav button", "nav.library");
    if (!(await until(`document.querySelector(".book-table .book-table-row")`))) throw new Error("the table was not drawn");
  }

  await step("fields-calibre", "calibre's columns brought in, one of each kind, then all taken back by Ctrl+Z", async () => {
    await toSettings();
    await toPart("fields.calibreTitle");
    const offered = await page.eval(`${W}.invoke("calibre_columns")`);
    if (offered.filter((c) => c.as).length !== CAN_COME) throw new Error(`calibre's columns: ${JSON.stringify(offered)}`);
    await picture("fields-calibre-offered");
    await press(".settings button", "fields.bring");
    if (!(await until(`${W}.invoke("calibre_columns").then((all) => all.filter((c) => c.as).every((c) => c.field))`, 60_000))) throw new Error("calibre's columns did not all come in");
    await until(`${W}.toasts().length > 0`, 30_000);
    const now = await fields();
    const brought = now.filter((f) => f.calibre);
    for (const { label, as } of COLUMNS.filter((c) => c.as)) if (brought.find((f) => f.calibre === `#${label}`)?.kind !== as) throw new Error(`#${label} did not become a ${as}`);
    const held = await Promise.all(brought.map((f) => page.eval(`${W}.invoke("field_books", { id: ${JSON.stringify(f.id)} })`)));
    if (held.some((n) => n !== calibre)) throw new Error(`books with a value, by column: ${held} (${calibre} expected)`);
    const said = await page.eval(`${W}.toasts()`);
    await toPart("fields.title");
    await picture("fields-calibre-brought");
    await undoKey();
    if (!(await until(`${W}.invoke("fields").then((all) => all.length === ${now.length - brought.length})`, 60_000)))
      throw new Error(`Ctrl+Z left ${JSON.stringify((await fields()).map((f) => f.name))}`);
    if (!(await until(`${W}.find(".settings h3", ${JSON.stringify(words.like("fields.calibreTitle"))})`, 15_000))) throw new Error("calibre's columns are not offered again");
    return `${brought.length} columns, ${calibre} books each: ${said.join(" / ")}`;
  });

  await step("fields-conflict", "two versions of the list of the fields left by a sync tool: put together without a question, no field lost", async () => {
    const own = join(copy.library, ".armarius");
    const before = await fields();
    const theirs = JSON.parse(readFileSync(join(own, "fields.json"), "utf8"));
    const other = join(own, "fields.sync-conflict-20261228-100000-ABCDEFG.json");
    const when = "2026-12-28T10:00:00Z";
    theirs.fields.push({ id: "f-0c0c0c0c", name: "From the other computer", kind: "text", stars: false, calibre: null, made: when, changed: when, gone: false });
    const text = JSON.stringify(theirs, null, 2);
    await toSettings();
    writeFileSync(other, text);
    // (the watching of the folder may have done it by itself before the folder is read again)
    await press(".settings button", "foot.rescan");
    if (!(await until(`${W}.invoke("fields").then((all) => all.some((f) => f.id === "f-0c0c0c0c"))`, 120_000))) throw new Error("the field only the other version had did not come");
    // (the copy goes to the recycle bin just after)
    for (let i = 0; i < 40 && existsSync(other); i++) await new Promise((after) => setTimeout(after, 250));
    if (existsSync(other)) throw new Error("the copy is still beside the file");
    const now = await fields();
    const lost = before.filter((f) => !now.some((one) => one.id === f.id));
    if (lost.length || now.length !== before.length + 1) throw new Error(`the fields after: ${JSON.stringify(now.map((f) => f.name))}, before: ${JSON.stringify(before.map((f) => f.name))}`);
    if (!JSON.parse(readFileSync(join(own, "fields.json"), "utf8")).fields.some((f) => f.id === "f-0c0c0c0c")) throw new Error("fields.json does not hold the field that came");
    const history = join(own, "history");
    if (!existsSync(history) || !readdirSync(history).some((name) => readFileSync(join(history, name), "utf8") === text)) throw new Error("the other version is not kept in .armarius/history");
    await toPart("fields.title");
    if (!(await until(`[...document.querySelectorAll(".settings .bin-item bdi")].some((b) => b.textContent === "From the other computer")`, 10_000)))
      throw new Error("Settings does not show the field that came with the other version");
    const asked = words.text("found.fields");
    if (await page.eval(`[...document.querySelectorAll(".found-item h5")].some((h) => h.textContent === ${JSON.stringify(asked)})`)) throw new Error(`the page of the folder still asks: “${asked}”`);
    await picture("fields-conflict");
    return `${now.length} fields`;
  });

  // The wall and its order as the steps after these expect them (the last book added first),
  // whichever of the steps above were asked for or skipped.
  if (table)
    await step(
      "fields-wall",
      "the wall again, the last book added first, for the steps that follow",
      async () => {
        await toLibrary0();
        await page.clickOn(`.head-actions [role="radiogroup"] button:nth-of-type(1)`);
        await press(".head-actions .head-menu-box button[aria-haspopup]");
        await press('[role="menuitemradio"]', "library.sort.added");
        if (!(await until(`document.querySelector(".cover-grid .book-card")`))) throw new Error("the wall was not drawn");
      },
      { always: true },
    );
}

/** An assistant told of the fields (`connector/layout.rs`): their names apart, among the words of others; a column of one tried, seen, then dropped; the books asked by one. */
export async function fieldsToAssistant({ W, page, tick, until, picture, assistant }) {
  await tick("layout");
  if (!(await until(`${W}.invoke("get_settings").then((s) => s.connector.areas.layout)`))) throw new Error("the switch of the layout was not kept");
  const own = await page.eval(`${W}.invoke("fields")`);
  const laid = await assistant.call("layout_get");
  const named = laid.fields?.map((f) => `${f.column} ${f.name} ${f.kind}`);
  if (JSON.stringify(named) !== JSON.stringify(own.map((f) => `field:${f.id} ${f.name} ${f.kind}`))) throw new Error(`the fields said to the assistant: ${JSON.stringify(laid.fields)}`);
  if (laid.writtenByOthers?.fields.join() !== "fields.name") throw new Error(`said to be written by others: ${JSON.stringify(laid.writtenByOthers)}`);
  const inSchema = JSON.stringify(laid.schema);
  for (const { name } of own) if (inSchema.includes(name)) throw new Error(`“${name}” is among Armarius's own words`);
  const pages = laid.fields.find((f) => f.name === "Page count").column;
  const tried = await assistant.call("layout_try", { values: { view: "table", columns: ["title", "authors", pages], order: pages } });
  if (!tried.ok || !tried.changed.includes("columns")) throw new Error(`a column of the user's own tried: ${JSON.stringify({ ...tried, picture: undefined })}`);
  if (!(await until(`${W}.find(".specimen .book-table-head", "Page count")`, 10_000))) throw new Error("the page of the trial does not show the column");
  await picture("fields-assistant");
  const refused = await assistant.call("layout_try", { values: { columns: ["title", "field:f-99999999"] } });
  if (refused.ok || refused.problems[0].key !== "columns") throw new Error("a field the library does not have was taken");
  await assistant.call("layout_drop");
  const { total } = await assistant.call("books_find", { text: "pagecount:>200" });
  if (total !== 1) throw new Error(`the assistant finds ${total} books of more than 200 pages`);
  await tick("layout");
  return `${named.length} fields by name; books_find “pagecount:>200”: ${total}`;
}
