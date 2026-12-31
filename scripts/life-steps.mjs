// A reading life (docs/READING-LIFE.md) in the application's own window: the steps `life-*` of
// `window-run.mjs pages`, which mark a book read and rate it, order "To read", set a book aside,
// read a book to its end, look at "My reading" and its goals, bring in what a made-up Goodreads
// export says of four books, and ask and tell a stand-in for Hardcover (`hardcover-stand-in.mjs`). Each step is checked in the index
// or in the files, never by what the page says alone.

import { existsSync, readFileSync, renameSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

/** Seconds a book is kept open: a stretch under twenty is not kept. */
const READ_FOR = 26;

/** The steps, in the run's own hands (`kit`: its page, its step, its presses, its pictures). `book()`: the book added, which the reader opens. */
export async function lifeSteps(kit) {
  const { W, page, step, press, until, picture, undoKey, toLibrary, nav, coverMenu, words, copy, sleep, book: added, hardcover, key } = kit;
  const line = (id) => page.eval(`${W}.lines([${id}]).then((l) => l[0])`);
  const cardOf = (one) => JSON.parse(readFileSync(join(copy.library, one.path, "book.json"), "utf8"));
  const clearSaid = () => page.eval(`(document.querySelectorAll(".said-place .toast-close").forEach((b) => b.click()), 0)`);
  /** Until the index says this of a book (`l`, its line). */
  const says = async (id, what, for_ = 15_000) => {
    if (!(await until(`${W}.lines([${id}]).then(([l]) => ${what})`, for_))) throw new Error(`the book holds ${JSON.stringify(await line(id))}, not ${what}; said: ${await page.eval(`${W}.toasts()`)}`);
  };
  const set = (selector, value) =>
    page.eval(
      `(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return false; Object.getOwnPropertyDescriptor(Object.getPrototypeOf(e), "value").set.call(e, ${JSON.stringify(value)}); e.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`,
    );
  /** Today, as this computer's clock says it. */
  const today = await page.eval(`(() => { const d = new Date(); return [d.getFullYear(), String(d.getMonth() + 1).padStart(2, "0"), String(d.getDate()).padStart(2, "0")].join("-"); })()`);
  /** The books of the wall that are neither read nor begun. */
  const fresh = async (n) => {
    const all = await page.eval(`${W}.lines(${W}.wall().slice(0, 40)).then((ls) => ls.filter((l) => !l.read).map((l) => l.id))`);
    if (all.length < n) throw new Error(`only ${all.length} books of the wall are not read`);
    return all.slice(0, n);
  };
  const list = () => page.eval(`${W}.invoke("shelves").then((all) => all.find((s) => s.id === "to-read")?.books ?? null)`);
  const listed = (ids) => until(`${W}.invoke("shelves").then((all) => JSON.stringify(all.find((s) => s.id === "to-read")?.books) === ${JSON.stringify(JSON.stringify(ids))})`, 15_000);

  /** Books to bring in, none read nor begun: one that is not on "To read" yet, and others, those that are on it first. */
  const toBring = async () => {
    const there = (await list()) ?? [];
    const some = await fresh(8);
    const wanted = some.find((id) => !there.includes(id));
    if (!wanted) throw new Error(`all of ${some} are on “To read”`);
    return { wanted, others: some.filter((id) => id !== wanted).sort((a, b) => there.includes(b) - there.includes(a)) };
  };

  const settingsPart = async (name) => {
    await page.clickOn(".sidebar .settings-entry");
    if (!(await until(`document.querySelector(".settings-parts button")`))) throw new Error("the settings were not drawn");
    await press(".settings-parts button", `settings.parts.${name}`);
  };
  /** Settings › My library, and the selector of "Bring in what you read" there: calibre's columns are a list to tick too, this part is known by its title. */
  const readingsPart = async () => {
    await settingsPart("library");
    if (!(await until(`document.querySelector(".readings-where")`))) throw new Error("“My library” was not drawn");
    await page.eval(
      `([...document.querySelectorAll("section.found")].find((s) => s.querySelector("h3")?.textContent === ${JSON.stringify(words.text("readings.title"))}).dataset.run = "readings", 0)`,
    );
    return `section[data-run="readings"]`;
  };

  await step("life-rated", "a book marked read on its page: its rating and its day asked, then all taken back by Ctrl+Z and done again", async () => {
    await toLibrary();
    await clearSaid();
    const id = (await fresh(2))[1];
    const before = await line(id);
    await page.clickOn(`[data-book="${id}"] .cover`);
    if (!(await until(`${W}.find(".book-page button", ${JSON.stringify(words.like("book.markRead"))})`))) throw new Error("the book's page has no “Mark as read”");
    await press(".book-page button", "book.markRead");
    if (!(await until(`document.querySelector(".rating-card")`, 10_000))) throw new Error("no card asks the rating");
    await says(id, `l.read === "read" && !l.finished`);
    await picture("life-card");
    await page.clickOn(".rating-card .book-rating button:nth-of-type(4)");
    await press(".rating-card .chip", "readingLife.today");
    await press(".rating-card button", "book.save");
    const all = `l.read === "read" && l.rating === 8 && l.finished === ${JSON.stringify(today)}`;
    await says(id, all);
    const card = cardOf(await line(id));
    if (JSON.stringify(card.finished) !== JSON.stringify([today]) || card.rating !== 4) throw new Error(`the card: ${JSON.stringify({ finished: card.finished, rating: card.rating })}`);
    if (!(await until(`document.querySelectorAll(".book-page .finished-day").length === 1 && !document.querySelector(".rating-card")`, 10_000)))
      throw new Error("the book's page does not say its day");
    await picture("life-day");
    // (three gestures: read, the day, the stars)
    const rating = `(l.rating ?? null) === ${JSON.stringify(before.rating ?? null)}`;
    const back = [`l.read === "read" && l.finished && ${rating}`, `l.read === "read" && !l.finished && ${rating}`, `!l.read && !l.finished && ${rating}`];
    for (const what of back) {
      await undoKey();
      await says(id, what);
      await sleep(400);
    }
    for (const what of [back[1], back[0], all]) {
      await undoKey(true);
      await says(id, what);
      await sleep(400);
    }
    return `“${before.title}”: 4 stars, ${today}`;
  });

  await step("life-to-read", "three books put on “To read”, moved by the arrows, one read and gone from it, then back by Ctrl+Z", async () => {
    await toLibrary();
    await clearSaid();
    const [a, b, c] = await fresh(3);
    for (const id of [a, b, c]) {
      await coverMenu(id, "toRead");
      if (!(await until(`${W}.invoke("shelves").then((all) => all.find((s) => s.id === "to-read")?.books.includes(${id}))`, 15_000))) throw new Error("the book was not put on “To read”");
      await clearSaid();
    }
    if (!(await until(`${W}.find(".sidebar .nav-shelf", ${JSON.stringify(words.like("readingLife.toRead"))})`))) throw new Error("“To read” is not in the menu");
    await press(".sidebar .nav-shelf", "readingLife.toRead");
    if (!(await until(`document.querySelectorAll(".to-read-row .to-read-what").length === 3`, 15_000))) throw new Error("the list does not show its three books");
    const first = await list();
    await page.clickOn(`.to-read-row[data-row="${first[2]}"] button[data-by="-1"]`);
    const moved = [first[0], first[2], first[1]];
    if (!(await listed(moved))) throw new Error(`the order is ${await list()}, not ${moved}`);
    await picture("life-to-read");
    await toLibrary();
    await coverMenu(moved[1], "markRead");
    if (!(await listed([moved[0], moved[2]]))) throw new Error(`a book read is still on the list: ${await list()}`);
    if (!(await until(`${W}.find(".sidebar .nav-shelf", ${JSON.stringify(words.like("readingLife.toRead"))})?.textContent.includes("2")`, 10_000)))
      throw new Error("the menu still counts three books");
    await undoKey();
    if (!(await listed(moved))) throw new Error(`Ctrl+Z left the list ${await list()}, not ${moved}`);
    const file = JSON.parse(readFileSync(join(copy.library, ".armarius", "shelves", "to-read.json"), "utf8"));
    if (file.kind !== "toRead") throw new Error(`to-read.json: ${JSON.stringify(file).slice(0, 200)}`);
    return `${moved.length} books`;
  });

  await step("life-aside", "a book set aside from its cover's menu, asked of the filters and of the search, then taken up again", async () => {
    await toLibrary();
    await clearSaid();
    const id = (await fresh(5))[4];
    await coverMenu(id, "aside");
    await says(id, `l.read === "aside"`);
    const count = (question) =>
      page.eval(
        `${W}.invoke("library_ask", { question: ${JSON.stringify({ query: "", filters: {}, order: "added", descending: true, relevance: false, ...question })} }).then((b) => new DataView(b).getUint32(4, true))`,
      );
    if ((await count({ filters: { read: "aside" } })) !== 1 || (await count({ query: "read:aside" })) !== 1) throw new Error("the index does not find the book set aside");
    if (!cardOf(await line(id)).aside) throw new Error("the card does not say it");
    await sleep(500);
    await picture("life-aside");
    await coverMenu(id, "aside");
    await says(id, `l.read !== "aside"`);
  });

  let written = "";
  await step("life-read", "a book read in the reader to its end: the time and the pages noted, its rating asked under the page", async () => {
    await toLibrary();
    await clearSaid();
    const id = added();
    if ((await line(id)).read === "read") throw new Error("the book added is read already");
    await page.clickOn(`[data-book="${id}"] .cover`);
    if (!(await until(`document.querySelector(".book-page .book-read button")`))) throw new Error("the book's page has no “Read”");
    await press(".book-page .book-read button");
    if (!(await until(`document.querySelector(".reading-turn-right")`, 30_000))) throw new Error("the reader did not open the book");
    await sleep(2000);
    const from = Date.now();
    for (let i = 0; i < 12; i++) {
      await press(".reading-turn-right");
      await sleep(1000);
    }
    while (Date.now() - from < READ_FOR * 1000) await sleep(500);
    await page.eval(`document.querySelector("foliate-view").goToFraction(1).then(() => 0)`);
    if (!(await until(`document.querySelector(".reading-ended .rating-card")`, 20_000))) throw new Error(`no card at the book's end: ${JSON.stringify(await line(id))}`);
    await says(id, `l.read === "read" && l.finished === ${JSON.stringify(today)}`);
    await picture("life-ended");
    await page.clickOn(".rating-card .book-rating button:nth-of-type(5)");
    await press(".rating-card button", "book.save");
    await says(id, `l.rating === 10 && l.finished === ${JSON.stringify(today)}`);
    // (the page left: what was read is noted)
    await toLibrary();
    const computers = join(copy.library, ".armarius", "computers");
    const journals = () => (existsSync(computers) ? readdirSync(computers).map((one) => join(computers, one, "journal", `${today.slice(0, 4)}.jsonl`)) : []).filter((file) => existsSync(file));
    for (let i = 0; i < 40 && !journals().length; i++) await sleep(250);
    if (journals().length !== 1) throw new Error("the time read was not noted in the library");
    const lines = readFileSync(journals()[0], "utf8")
      .trim()
      .split("\n")
      .map((l) => JSON.parse(l));
    const seconds = lines.reduce((sum, l) => sum + l.seconds, 0);
    const pages = lines.reduce((sum, l) => sum + l.pages, 0);
    if (seconds < 20 || seconds > 120 || pages < 1) throw new Error(`noted: ${JSON.stringify(lines)}`);
    written = `${lines.length} stretch, ${seconds} s, ${pages} pages`;
    return written;
  });

  await step("life-year", "“My reading”: the year's figures, a goal set, kept with the library and shown on the home page", async () => {
    await clearSaid();
    await nav("readingLife.title");
    if (!(await until(`document.querySelectorAll(".year-books [data-book], .year-books .book-card").length >= 2`, 20_000))) throw new Error("the year does not show the books finished");
    const year = await page.eval(`${W}.invoke("reading_year", { year: null })`);
    const month = year.months[Number(today.slice(5, 7)) - 1];
    if (year.books.length !== 2 || month.books !== 2 || (written && month.seconds < 20)) throw new Error(`the year: ${JSON.stringify({ books: year.books, month })}`);
    await picture("life-year");
    await press(".reading-goals button", "readingLife.setGoal");
    if (!(await set(`.goal-box:nth-of-type(1) input`, "2"))) throw new Error("no box for the books a year");
    await set(`.goal-box:nth-of-type(2) input`, "60");
    await press(".reading-goals button", "book.save");
    if (!(await until(`document.querySelectorAll(".reading-goals .goal-lines li").length === 2 && document.querySelector(".reading-goals .goal-met")`, 10_000)))
      throw new Error("the goals are not shown, one of them met");
    const goals = JSON.parse(readFileSync(join(copy.library, ".armarius", "goals.json"), "utf8"));
    if (goals.goals.first.booksAYear !== 2 || goals.goals.first.minutesAWeek !== 60) throw new Error(`goals.json: ${JSON.stringify(goals)}`);
    await page.eval(`(document.querySelector(".reading-goals").scrollIntoView({ block: "center" }), 0)`);
    await picture("life-goals");
    await nav("nav.home");
    if (!(await until(`document.querySelectorAll(".goal-lines li").length === 2`, 10_000))) throw new Error("the home page does not say the goals");
    await picture("life-home");
    await toLibrary();
    return `${year.books.length} books, ${month.seconds} s, ${month.pages} pages`;
  });

  await step("life-brought", "a made-up Goodreads export chosen in Settings: read with its day, being read, to read, set aside; brought in, then taken back by Ctrl+Z", async () => {
    await toLibrary();
    await clearSaid();
    const before = await list();
    // (the one read leaves "To read" when a step before put it there; the one to read comes last)
    const { wanted, others } = await toBring();
    const [read, begun, aside] = others;
    const ids = [read, begun, wanted, aside];
    const books = await page.eval(`${W}.lines(${JSON.stringify(ids)})`);
    const cell = (text) => `"${String(text).replaceAll('"', '""')}"`;
    const row = (at, rating, day, shelf, review = "") => {
      const { title, authors } = cardOf(books[at]);
      return [at + 1, title, authors[0], "", "", '=""', '=""', rating, "3.90", "", "", "", "", "", day, "2023/01/02", shelf, "", shelf, review, "", "", shelf === "read" ? 1 : 0, 0]
        .map(cell)
        .join(",");
    };
    const header =
      "Book Id,Title,Author,Author l-f,Additional Authors,ISBN,ISBN13,My Rating,Average Rating,Publisher,Binding,Number of Pages,Year Published,Original Publication Year,Date Read,Date Added,Bookshelves,Bookshelves with positions,Exclusive Shelf,My Review,Spoiler,Private Notes,Read Count,Owned Copies";
    const file = join(copy.library, "..", "goodreads_library_export.csv");
    writeFileSync(file, [header, row(0, 4, "2024/08/02", "read", "Fine."), row(1, 0, "", "currently-reading"), row(2, 0, "", "to-read"), row(3, 0, "", "did-not-finish")].join("\n"));
    // (the system's dialog, answered in the page)
    await page.eval(`(() => {
      const fetched = window.fetch.bind(window);
      window.fetch = (url, init) =>
        String(url).includes("plugin%3Adialog%7Copen")
          ? ((window.fetch = fetched), Promise.resolve(new Response(JSON.stringify(${JSON.stringify(file)}), { headers: { "Content-Type": "application/json", "Tauri-Response": "ok" } })))
          : fetched(url, init);
    })()`);
    const part = await readingsPart();
    await press("main.content button", "readings.open");
    if (!(await until(`document.querySelectorAll('${part} .readings-list input:checked').length === 4`, 30_000)))
      throw new Error(`the four books are not proposed: ${await page.eval(`document.querySelector('${part}')?.textContent ?? ${W}.toasts()`)}`);
    await page.eval(`(document.querySelector('${part} .readings-list').scrollIntoView({ block: "center" }), 0)`);
    await picture("life-brought");
    await page.clickOn(`${part} button.primary`);
    await says(read, `l.read === "read" && l.rating === 8 && l.finished === "2024-08-02"`);
    await says(begun, `l.read === "reading"`);
    await says(aside, `l.read === "aside"`);
    const after = [...(before ?? []).filter((id) => id !== read), wanted];
    if (!(await listed(after))) throw new Error(`“To read” holds ${await list()}, not ${after} (before: ${before}; read: ${read})`);
    const card = cardOf(await line(read));
    if (JSON.stringify(card.finished) !== '["2024-08-02"]' || card.reading?.source !== "Goodreads") throw new Error(`the card: ${JSON.stringify({ finished: card.finished, reading: card.reading })}`);
    await undoKey();
    for (const id of [read, begun, aside]) await says(id, `!l.read && !l.finished`);
    if (!(await until(`${W}.invoke("shelves").then((all) => JSON.stringify(all.find((s) => s.id === "to-read")?.books ?? []) === ${JSON.stringify(JSON.stringify(before ?? []))})`, 15_000)))
      throw new Error(`Ctrl+Z left “To read” with ${await list()}, not ${before}`);
    await toLibrary();
    return `4 books; “To read”: ${before ?? "none"}, then ${after}, then as it was`;
  });

  await step("life-hardcover", "a key pasted in Settings; the shelves of a stand-in for Hardcover brought in; what is read here told there, once, then the key removed", async () => {
    await toLibrary();
    await clearSaid();
    // two books that are there, and one that is known there and on no shelf
    const { wanted, others } = await toBring();
    const [read, told] = others;
    const [readCard, wantedCard, toldLine] = [cardOf(await line(read)), cardOf(await line(wanted)), await line(told)];
    hardcover.put({ title: readCard.title, author: readCard.authors[0], status: 3, rating: 4, finished: ["2024-08-02"] });
    const there = hardcover.put({ title: wantedCard.title, author: wantedCard.authors[0], status: 1 });
    hardcover.put({ title: "A book of no library", author: "Nobody Here", status: 3 });
    const isbn = "9780552131063";
    const file = join(copy.library, toldLine.path, "book.json");
    const before = readFileSync(file, "utf8");
    const card = JSON.parse(before);
    writeFileSync(file, JSON.stringify({ ...card, identifiers: { ...card.identifiers, isbn } }, null, 2));
    hardcover.editions.set(isbn, 5001);

    await settingsPart("sources");
    if (!(await until(`document.querySelector("#hardcover-key")`))) throw new Error("no field for a personal key");
    await set("#hardcover-key", key);
    await page.eval(`(document.querySelector("#hardcover-key").form.requestSubmit(), 0)`);
    if (!(await until(`${W}.invoke("get_settings").then((s) => s.hardcoverShelves)`))) throw new Error(`the key is not kept: ${await page.eval(`${W}.toasts()`)}`);
    await picture("life-hardcover-key");

    let part = await readingsPart();
    const ticked = () => page.eval(`[...document.querySelectorAll('${part} .readings-list li')].map((li) => (li.querySelector("input").checked ? "+ " : "- ") + li.textContent)`);
    // (as long as the sending below is waited for: 30 s was passed once, on a computer that was compiling)
    const asked = Date.now();
    await press(`${part} button`, "readings.hardcoverOpen");
    if (!(await until(`document.querySelectorAll('${part} .readings-list input:checked').length === 2`, 60_000)))
      throw new Error(`the two books are not proposed: ${await page.eval(`document.querySelector('${part}')?.textContent`)}`);
    const waited = Date.now() - asked;
    await page.eval(`(document.querySelector('${part} .readings-list').scrollIntoView({ block: "center" }), 0)`);
    await picture("life-hardcover-brought");
    await page.clickOn(`${part} button.primary`);
    await says(read, `l.read === "read" && l.rating === 8 && l.finished === "2024-08-02"`);
    if (!(await until(`${W}.invoke("shelves").then((all) => all.find((s) => s.id === "to-read")?.books.includes(${wanted}))`))) throw new Error(`“To read” holds ${await list()}`);
    if (hardcover.written.length) throw new Error(`written while reading: ${hardcover.written}`);

    // read here since: one that is on the shelves there, and the one that is not
    for (const id of [wanted, told]) await page.eval(`${W}.invoke("book_set_read", { id: ${id}, read: true }).then(() => 0)`);
    await until(`document.querySelector('${part} .readings-where')`);
    part = await readingsPart();
    await press(`${part} button`, "readings.sendOpen");
    if (!(await until(`document.querySelector('${part} .readings-list input:checked')`, 60_000)))
      throw new Error(`nothing to send: ${await page.eval(`document.querySelector('${part}')?.textContent`)}`);
    const list_ = await ticked();
    for (const title of [wantedCard.title, card.title]) if (!list_.some((one) => one.startsWith("+") && one.includes(title))) throw new Error(`“${title}” is not proposed: ${JSON.stringify(list_)}`);
    if (list_.some((one) => one.includes(readCard.title))) throw new Error(`“${readCard.title}” is proposed, and is there already`);
    await page.eval(`(document.querySelector('${part} .readings-list').scrollIntoView({ block: "center" }), 0)`);
    await picture("life-hardcover-send");
    await page.clickOn(`${part} button.primary`);
    if (!(await until(`document.querySelector('${part} .readings-where')`, 120_000))) throw new Error("the sending did not end");
    const added_ = hardcover.shelves.find((one) => one.book_id === 5001);
    // (no day is known here: none is left there, and not the one the site dates by itself)
    const kept = [there, added_].map((one) => one && [one.status_id, one.user_book_reads.map((r) => r.finished_at)]);
    if (JSON.stringify(kept) !== "[[3,[null]],[3,[null]]]") throw new Error(`the shelves there: ${JSON.stringify(kept)}; said: ${await page.eval(`${W}.toasts()`)}`);
    const sent = hardcover.written.length;
    await press(`${part} button`, "readings.sendOpen");
    if (!(await until(`document.querySelector('${part} .folder-actions button.secondary') && !document.querySelector('${part} .readings-where')`, 60_000)))
      throw new Error("the second look did not end");
    const again = await ticked();
    if (again.length) throw new Error(`proposed twice: ${JSON.stringify(again)}`);
    await press(`${part} button`, "book.cancel");
    if (hardcover.written.length !== sent) throw new Error("the second look wrote");

    await settingsPart("sources");
    await page.eval(`${W}.invoke("set_hardcover_token", { token: null }).then(() => 0)`);
    await toLibrary();
    return `the shelves read in ${(waited / 1000).toFixed(1)} s; ${list_.length} books proposed to Hardcover, ${sent} writings`;
  });

  await step(
    "life-people",
    "a second person added in Settings, the e-readers staying the first's; put at the window from the foot of the menu: her marks are her own, in her file; then the first again; the list of people lost, and begun again; and she is removed",
    async () => {
      await toLibrary();
      await clearSaid();
      const [hers, his] = await fresh(2);
      await page.eval(`${W}.invoke("book_set_read", { id: ${his}, read: true }).then(() => 0)`);
      await says(his, `l.read === "read"`);
      // (the run's e-reader seen once, for the form to ask whose it is)
      await nav("nav.reader");
      await until(`${W}.invoke("readers_known").then((all) => all.length > 0)`, 15_000);
      if (await page.eval(`!!document.querySelector(".who-reads")`)) throw new Error("with one person, the menu asks who is reading");
      await settingsPart("people");
      if (!(await until(`document.querySelectorAll(".person-add input").length === 2`))) throw new Error("no form to add a person");
      await picture("life-people-alone");
      await set(".person-add label:nth-of-type(1) input", "Maxime");
      await set(".person-add label:nth-of-type(2) input", "Zoé");
      const readers = () => page.eval(`${W}.invoke("readers_known")`);
      const asked = await page.eval(`document.querySelectorAll(".person-readers select").length`);
      if (asked !== (await readers()).length) throw new Error(`${asked} e-readers asked about, of ${(await readers()).length}`);
      if (asked) await picture("life-people-readers");
      await press(".person-add button", "people.add");
      if (!(await until(`document.querySelectorAll(".people > li").length === 2 && document.querySelector(".who-reads")`, 10_000))) throw new Error(`not added: ${await page.eval(`${W}.toasts()`)}`);
      const loose = (await readers()).filter((r) => r.nobodys || r.person !== "first");
      if (loose.length) throw new Error(`not the first's: ${JSON.stringify(loose)}`);
      await clearSaid();
      await picture("life-people");
      const zoe = (await page.eval(`${W}.invoke("people")`)).find((p) => p.name === "Zoé").id;
      const sit = async (who, person) => {
        await page.clickOn(".who-reads");
        if (!(await until(`document.querySelector('.context-menu button[data-key="${who}"]')`))) throw new Error("no menu at who is reading");
        await sleep(300);
        if (who === zoe) await picture("life-people-who");
        await page.clickOn(`.context-menu button[data-key="${who}"]`);
        if (!(await until(`${W}.invoke("get_settings").then((s) => s.person === ${JSON.stringify(person)})`, 10_000))) throw new Error(`not at the window: ${await page.eval(`${W}.toasts()`)}`);
      };
      await toLibrary();
      await sit(zoe, zoe);
      await says(his, `!l.read`);
      // (the wall is drawn again for her: her covers there, without his marks)
      if (!(await until(`document.querySelector('[data-book="${hers}"] .cover') && document.querySelectorAll("main .read-mark").length === 0`, 10_000)))
        throw new Error("the wall is not drawn again, or still shows his marks");
      await coverMenu(hers, "markRead");
      await says(hers, `l.read === "read"`);
      const card = cardOf(await line(hers));
      const marks = JSON.parse(readFileSync(join(copy.library, ".armarius", "people", zoe, "marks.json"), "utf8")).marks;
      if (card.reading || marks[card.id]?.status !== "read") throw new Error(`the card says ${JSON.stringify(card.reading)}, her file ${JSON.stringify(marks[card.id])}`);
      await clearSaid();
      await sleep(500);
      await picture("life-people-hers");
      await sit("first", null);
      await says(his, `l.read === "read"`);
      await says(hers, `!l.read`);
      await settingsPart("people");
      await until(`document.querySelector(".person-remove")`);
      // the list lost, as by what syncs the folder: said, nothing taken for the first's, then begun again
      const list = join(copy.library, ".armarius", "people.json");
      renameSync(list, `${list}.aside`);
      await page.eval(`(window.dispatchEvent(new Event("focus")), 0)`);
      const again = "#t-people ~ .folder-actions .link";
      if (!(await until(`document.querySelector('${again}')`, 10_000))) throw new Error("the list lost is not said");
      await picture("life-people-away");
      await page.clickOn(again);
      if (!(await until(`document.querySelectorAll(".people > li").length === 2`, 15_000))) throw new Error(`the list is not begun again: ${await page.eval(`${W}.toasts()`)}`);
      const back = await page.eval(`${W}.invoke("people")`);
      if (back.length !== 2 || back[1].id !== zoe || JSON.parse(readFileSync(list, "utf8")).people.length !== 2) throw new Error(`begun again with ${JSON.stringify(back)}`);
      await clearSaid();
      await picture("life-people-again");
      await sit(zoe, zoe);
      await says(hers, `l.read === "read"`);
      await sit("first", null);
      await settingsPart("people");
      // (her name went with the list: given again, then she can be removed)
      const nameless = ".people > li:nth-child(2) .person-line input";
      if (!(await until(`document.querySelector('${nameless}')`))) throw new Error("she is not in the list begun again");
      if (!back[1].name) {
        if (await page.eval(`!!document.querySelector(".person-remove")`)) throw new Error("someone without a name can be removed, never to come back");
        await page.eval(`(document.querySelector('${nameless}').focus(), 0)`);
        await set(nameless, "Zoé");
        await page.key("Enter");
      }
      if (!(await until(`document.querySelector(".person-remove")`))) throw new Error("no way to remove her");
      await page.clickOn(".person-remove");
      if (!(await until(`document.querySelectorAll(".people > li").length === 0 && !document.querySelector(".who-reads")`, 15_000))) throw new Error("she was not removed");
      if (!existsSync(join(copy.library, ".armarius", "people", zoe, "marks.json"))) throw new Error("her marks went with her");
      await clearSaid();
      await toLibrary();
      return "two people, a book each";
    },
  );
  await step("life-computer", "this computer named in Settings: kept, said in the library's folder for the others; then left empty, the system's name again", async () => {
    await toLibrary();
    await clearSaid();
    await settingsPart("library");
    const field = `input[aria-describedby="computer-hint"]`;
    if (!(await until(`document.querySelector('${field}')`))) throw new Error("no field for this computer's name");
    const own = await page.eval(`${W}.invoke("computer")`);
    if (!own.name) throw new Error("the system gives this computer no name");
    const named = async (typed, name) => {
      await page.eval(`(document.querySelector('${field}').focus(), 0)`);
      await set(field, typed);
      await page.key("Enter");
      if (!(await until(`${W}.invoke("computer").then((c) => c.name === ${JSON.stringify(name)} && document.querySelector('${field}').value === c.name)`, 10_000)))
        throw new Error(`not named “${name}”: ${JSON.stringify(await page.eval(`${W}.invoke("computer")`))}`);
      const said = JSON.parse(readFileSync(join(copy.library, ".armarius", "computers", own.id, "computer.json"), "utf8"));
      if (said.name !== name) throw new Error(`the library's folder says “${said.name}”`);
    };
    await named("The attic", "The attic");
    await page.eval(`(document.querySelector('${field}').scrollIntoView({ block: "center" }), 0)`);
    await picture("life-computer");
    await named("", own.name);
    await toLibrary();
  });
}
