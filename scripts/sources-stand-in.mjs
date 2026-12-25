// The sources "To organize" asks, stood in for by the runs of the window (window-run.mjs, webkit-run.mjs).

import { createServer } from "node:http";

/**
 * A server on this computer standing for the sources "To organize" asks (session 60): Armarius,
 * started with `ARMARIUS_SOURCES_AT`, sends it every request it would send to the internet,
 * `https://openlibrary.org/search.json?…` as `/openlibrary.org/search.json?…`. Open Library
 * finds the book asked by its title and author, first published in 1901, with one subject; every
 * other source finds nothing (Apple's store and Google Books an empty list, the rest "not found").
 * So a book organized gets one change from the sources, its date, which the run looks for written
 * and then taken back. Every request is noted. `differently(title)` gives what Open Library says of
 * a book otherwise (`guide`: a year and subjects of its own).
 *
 * `saga`, given at any time (`{ name, author, works: [{ title, author?, isfdb, wikidata, year }] }`), is a
 * series that ISFDB and Wikidata list under its name, each with the numbers it gives there.
 * `knows`, given at any time (`(host, path, url) => { html } | { json } | undefined`), answers before all of this
 * (a whole set of books: `organize-set.mjs`). `takes`, given at any time
 * (`(request, response, host, path, url) => boolean`), answers a request by itself, its method and what it
 * carries being its own to read, or leaves it to the sources (`mail-providers-stand-in.mjs`). One it only
 * put off is given to `answer(request, response)` later.
 */
export async function sourcesStandIn(differently = () => ({})) {
  const asked = [];
  const stand = { saga: null, knows: null, takes: null };
  const answer = (request, response) => {
    const url = new URL(request.url, "http://stand-in");
    const [, host, ...rest] = url.pathname.split("/");
    const path = `/${rest.join("/")}`;
    asked.push(`${host}${path}`);
    if (stand.takes?.(request, response, host, path, url)) return;
    const json = (status, body) => {
      response.writeHead(status, { "Content-Type": "application/json" });
      response.end(JSON.stringify(body));
    };
    const known = stand.knows?.(host, path, url);
    if (known?.json) return json(200, known.json);
    if (known) {
      response.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
      return response.end(known.html);
    }
    const { saga } = stand;
    const of = (asked) => saga && asked?.toLowerCase() === saga.name.toLowerCase();
    if (host === "www.wikidata.org" && path === "/w/api.php" && of(url.searchParams.get("search"))) {
      json(200, { search: [{ id: "Q900", label: saga.name, description: "book series" }] });
    } else if (host === "query.wikidata.org" && saga) json(200, { results: { bindings: saga.works.map((work, at) => wikidataRow(saga, work, at)) } });
    else if (host === "www.isfdb.org" && path === "/cgi-bin/se.cgi" && of(url.searchParams.get("arg"))) {
      response.writeHead(200, { "Content-Type": "text/html" });
      response.end(isfdbPage(saga));
    } else if (host === "openlibrary.org" && path === "/search.json") {
      const title = url.searchParams.get("title") ?? "";
      const author = url.searchParams.get("author") ?? "";
      json(200, { numFound: 1, docs: [{ key: "/works/OL1W", title, author_name: [author], first_publish_year: 1901, edition_count: 1, subject: ["Fiction"], ...differently(title) }] });
    } else if (host === "openlibrary.org" && path.endsWith("/editions.json")) json(200, { entries: [] });
    else if (host === "itunes.apple.com") json(200, { resultCount: 0, results: [] });
    else if (host === "www.googleapis.com") json(200, { totalItems: 0 });
    else json(404, { error: "not found (the run's stand-in for the sources)" });
  };
  const server = createServer(answer);
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  return Object.assign(stand, { answer, url: `http://127.0.0.1:${server.address().port}`, asked, close: () => server.close() });
}

const entity = (id) => ({ value: `http://www.wikidata.org/entity/Q${id}` });

/** A work of the saga, as Wikidata's query service gives it. */
function wikidataRow({ name, author: everyone }, { title, wikidata, year, author = everyone }, at) {
  const row = { root: entity(900), book: entity(5000 + at), bookLabel: { value: title }, authors: { value: author }, direct: entity(900), directLabel: { value: name } };
  return { ...row, ordinal: { value: String(wikidata) }, published: { value: `${year}-03-01T00:00:00Z` } };
}

/** The saga's page, as ISFDB writes one. */
function isfdbPage({ name, author: everyone, works }) {
  const at = "https://www.isfdb.org/cgi-bin";
  // (the site writes in Latin-1, and any other letter by its number)
  const text = (words) => words.replace(/[&<]|[^\x20-\x7e]/gu, (letter) => `&#${letter.codePointAt(0)};`);
  const line = ({ title, isfdb, year, author = everyone }, n) =>
    `<li>${isfdb}\n <a class = "italic" href="${at}/title.cgi?${5000 + n}" dir="ltr">${text(title)}</a> (<b>${year}</b>)\n <b>by</b>\n<a href="${at}/ea.cgi?1" dir="ltr">${text(author)}</a>\n`;
  const listed = works.map(line).sort((a, b) => parseFloat(a.slice(4)) - parseFloat(b.slice(4)));
  return `<html><head><title>Series: ${text(name)}</title></head><body>
<div class="ContentBox">
<ul>
<li> <a href="${at}/pe.cgi?900" dir="ltr">${text(name)}</a>
<ul>
${listed.join("")}</ul>
</ul>
</div>
<div id="bottom">
</body></html>`;
}
