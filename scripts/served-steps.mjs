// The library given to the house (docs/NETWORK.md) in the application's own window: the steps
// `served-*` of `window-run.mjs pages`. The window chooses the password, turns sharing on and makes the
// run's own Kobo sync; the players of `served-run.mjs` then call the program it drives, on 127.0.0.1
// alone (`ARMARIUS_SERVE_AT`), whatever reach the window chooses.

import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { STEPS, ask, endpointOf, must, settingsOf } from "./served-run.mjs";
import { unzipped } from "./mail-stand-in.mjs";
import { readerAlone } from "./own-reader.mjs";

/** With accents, as a password can be: each program sends it its own way. */
const PASSWORD = "un été à lire";

/** What a Kobo's settings file holds, as far as it matters here. */
const SETTINGS = "[ApplicationPreferences]\nCurrentLocale=fr\n\n[OneStoreServices]\napi_endpoint=https://storeapi.kobo.com\nimage_host=//cdn.kobo.com/book-images/\n\n[Reading]\nreadingFontSize=22\n";

/** Whether anything answers there. */
const answers = (server) =>
  ask(server, "/").then(
    () => true,
    () => false,
  );

/** The steps, in the run's own hands (`kit`: its page, its step, its presses, its pictures). `book()`: the book added, a real EPUB. */
export async function servedSteps(kit) {
  try {
    await played(kit);
  } finally {
    // (whatever became of them, the password leaves the system's store, where each data folder has its own)
    const { W, page } = kit;
    await page.eval(`${W}.invoke("get_settings").then((s) => ${W}.invoke("set_served", { served: { ...s.served, on: false }, password: "" })).then(() => 0)`);
  }
}

async function played(kit) {
  const { W, page, step, press, until, picture, toLibrary, fill, words, copy, server, reader, book } = kit;
  const now = () => page.eval(`${W}.invoke("served_state")`);
  const settings = () => page.eval(`${W}.invoke("get_settings").then((s) => ({ ...s.served, password: s.hasServedPassword }))`);
  const said = () => page.eval(`${W}.toasts()`);
  const clearSaid = () => page.eval(`(document.querySelectorAll(".said-place .toast-close").forEach((b) => b.click()), 0)`);
  const show = (selector, block = "center") => page.eval(`(document.querySelector(${JSON.stringify(selector)})?.scrollIntoView({ block: "${block}" }), 0)`);
  const toSettings = async (part, heading) => {
    await toLibrary();
    await clearSaid();
    await page.clickOn(".sidebar .settings-entry");
    must(await until(`document.querySelector(".settings-parts button")`), "the settings were not drawn");
    await press(".settings-parts button", `settings.parts.${part}`);
    must(await until(`document.querySelector(${JSON.stringify(heading)})`), `Settings has no part “${part}”`);
  };

  /** The library's books, from their folders: a card's id, and where it is. */
  const folders = new Map();
  for (const author of readdirSync(copy.library, { withFileTypes: true })) {
    if (!author.isDirectory() || author.name.startsWith(".")) continue;
    for (const title of readdirSync(join(copy.library, author.name))) {
      const card = join(copy.library, author.name, title, "book.json");
      if (existsSync(card)) folders.set(JSON.parse(readFileSync(card, "utf8")).id, dirname(card));
    }
  }
  const cardOf = (id) => JSON.parse(readFileSync(join(folders.get(id), "book.json"), "utf8"));
  /** The card of a line of the window's. */
  const cardAt = (line) => [...folders].find(([, folder]) => folder === join(copy.library, line.path))?.[0];

  // (once a library had several people, `life-people`, a name nobody there has writes on no card:
  // the KOReaders are then the first person's, by their name)
  const people = join(copy.library, ".armarius", "people.json");
  const first = existsSync(people) ? JSON.parse(readFileSync(people, "utf8")).people.find((person) => person.id === "first")?.name : null;

  const world = {
    server,
    ...(first ? { user: first } : {}),
    password: PASSWORD,
    fileOf: (address) => {
      const [, , id, format] = address.split("/");
      return readFileSync(join(folders.get(id), cardOf(id).files.find((file) => file.format.toLowerCase() === format.toLowerCase().replace(/-\d+$/, "")).name));
    },
    readingOf: (id) => cardOf(id).reading,
  };

  await step("served-on", "sharing turned on in Settings: nothing answers before, a password too short refused, then the address to type", async () => {
    await toSettings("sharing", "#t-sharing");
    must(!(await answers(server)) && !(await now()).listening, "something answers before sharing is turned on");
    must(await page.eval(`document.querySelector(".connector-switch input").disabled`), "it can be turned on without a password");
    await picture("served-off");
    await fill('.key-form input[type="password"]', "1234567");
    await press(".key-form button", "settings.save");
    must(await until(`${W}.toasts().some((said) => said.includes("8"))`), "a password of seven characters was not refused", await said());
    must(!(await settings()).password, "a password too short was kept");
    await clearSaid();
    await fill('.key-form input[type="password"]', PASSWORD);
    await press(".key-form button", "settings.save");
    must(await until(`${W}.invoke("get_settings").then((s) => s.hasServedPassword)`), "the password was not kept", await said());
    must(!(await answers(server)), "something answers once the password is chosen, and sharing is off");
    await press(".connector-areas label", "served.reaches.network");
    await page.clickOn(".connector-switch input");
    must(await until(`${W}.invoke("served_state").then((s) => s.listening)`), "nothing listens once it is turned on", await now());
    const { addresses } = await now();
    must(addresses.join() === server, "it listens elsewhere than this computer", addresses);
    must(await until(`document.querySelector('section[aria-labelledby="t-addresses"]')?.innerText.includes(${JSON.stringify(`${server}/opds`)})`), "the address to type is not shown");
    const kept = readFileSync(join(copy.data, "settings.json"), "utf8");
    must(!kept.includes(PASSWORD), "the password is in the settings file");
    await clearSaid();
    await picture("served-on");
    // (the players' reading is seen on a card that says none)
    await page.eval(`${W}.invoke("book_set_read", { id: ${book().id}, read: false, on: null })`);
    return addresses[0];
  });

  for (const { name, what, needs, run } of STEPS) if (!needs) await step(`served-${name}`, what, () => run(world));

  await step("served-kobo", "the run's own Kobo told to sync with a shelf, in Settings: its settings file, its sync, then all put back", async () => {
    // (the step `mail-reader-page` unplugged it: plugged in again)
    if (!existsSync(reader) && existsSync(`${reader}-unplugged`)) {
      renameSync(`${reader}-unplugged`, reader);
      must(await until(`${W}.invoke("devices").then((all) => all.length > 0)`), "the run's own folder is not found once plugged in again");
    }
    const devices = await page.eval(`${W}.invoke("devices")`);
    readerAlone({ devices, others: await page.eval(`${W}.invoke("devices_other")`), shown: devices[0]?.root }, reader);
    const known = await page.eval(`${W}.invoke("readers_known")`);
    const kobos = known.filter((one) => one.sync);
    if (!kobos.length) return "the library knows no Kobo (the step `send` was not played): nothing done";
    must(kobos.length === 1 && kobos[0].key === devices[0].key, "another Kobo is known: nothing was written", kobos);
    const file = settingsOf(reader);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, SETTINGS);
    const mine = cardAt((await page.eval(`${W}.lines([${book().id}])`))[0]);
    must(mine, "the book added is not in the library's folders");
    await toLibrary();
    const others = (await page.eval(`${W}.lines(${W}.wall().slice(0, 40))`)).filter((line) => line.id !== book().id && line.formats?.includes("EPUB")).slice(0, 2);
    must(others.length === 2, "no other book has an EPUB");
    await page.eval(`${W}.invoke("shelf_create", { name: "For the Kobo", search: null, books: ${JSON.stringify([book().id, ...others.map((line) => line.id)])} })`);

    await toSettings("readers", ".kobo-sync");
    await press(".kobo-sync button", "koboSync.setUp");
    must(await until(`[...document.querySelectorAll(".kobo-sync option")].some((o) => o.textContent === "For the Kobo")`), "the shelf is not offered");
    await page.eval(
      `(() => { const s = document.querySelector(".kobo-sync select"); Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(s, [...s.options].find((o) => o.textContent === "For the Kobo").value); s.dispatchEvent(new Event("change", { bubbles: true })); })(), 0`,
    );
    must(
      await until(`[...document.querySelectorAll(".kobo-sync button")].some((b) => !b.disabled && new RegExp(${JSON.stringify(words.like("koboSync.turnOn"))}).test(b.textContent))`, 5000),
      "it cannot be turned on",
    );
    await show(".kobo-sync");
    await picture("served-kobo-before");
    must(readFileSync(file, "utf8") === SETTINGS, "the settings file changed before it was turned on");
    await press(".kobo-sync button", "koboSync.turnOn");
    must(await until(`${W}.invoke("readers_known").then((all) => all.some((r) => r.sync?.on))`), "it was not turned on", await said());
    must(readFileSync(file, "utf8") === SETTINGS.replace("https://storeapi.kobo.com", endpointOf(reader)), "more than one line of the settings file changed");

    const player = STEPS.find((one) => one.name === "kobo");
    const shelf = [mine, ...others.map(cardAt)];
    const looksAt = ({ bytes }) =>
      must(
        [...unzipped(bytes)].some(([name, page]) => /\.x?html?$/i.test(name) && page.toString("utf8").includes("koboSpan")),
        "the file is not a KEPUB",
      );
    const did = await player.run({ ...world, reader, shelf, read: mine, looksAt });
    must(
      await until(`!new RegExp(${JSON.stringify(words.like("koboSync.never").slice(1))}).test(document.querySelector(".kobo-sync")?.innerText ?? "")`),
      "Settings still says that it has not synced",
    );
    await show(".kobo-sync");
    await clearSaid();
    await picture("served-kobo-on");
    const calls = endpointOf(reader);
    await press(".kobo-sync button", "koboSync.turnOff");
    must(await until(`${W}.invoke("readers_known").then((all) => all.every((r) => !r.sync?.on))`), "it was not turned off", await said());
    must(readFileSync(file, "utf8") === SETTINGS, "the settings file is not as it was", readFileSync(file, "utf8"));
    const { status } = await ask(server, `${new URL(calls).pathname}/v1/library/sync`);
    must(status === 401, "its address still opens the library once turned off", status);
    return did;
  });

  await step("served-today", "who called, in Settings; then sharing turned off: nothing answers", async () => {
    await toSettings("sharing", "#t-sharing");
    must(await until(`document.querySelectorAll('section[aria-labelledby="t-called"] li').length > 1`), "Settings shows nobody");
    const lines = await page.eval(`[...document.querySelectorAll('section[aria-labelledby="t-called"] li')].map((li) => li.innerText.replace(/\\s+/g, " ").trim())`);
    for (const thing of ["catalogue", "pages", "koreader"])
      must(
        lines.some((line) => line.includes(words.text(`served.things.${thing}`))),
        `“${words.text(`served.things.${thing}`)}” called and is not shown`,
        lines,
      );
    await show("#t-called", "start");
    await picture("served-today");
    await page.eval(`(document.querySelector("main.content").scrollTop = 0, 0)`);
    await page.clickOn(".connector-switch input");
    must(await until(`${W}.invoke("served_state").then((s) => !s.listening)`), "it still listens once turned off");
    must(!(await answers(server)), "something answers once it is turned off");
    return lines.join("; ");
  });
}
