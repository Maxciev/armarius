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
 */
export async function sourcesStandIn(differently = () => ({})) {
  const asked = [];
  const server = createServer((request, response) => {
    const url = new URL(request.url, "http://stand-in");
    const [, host, ...rest] = url.pathname.split("/");
    const path = `/${rest.join("/")}`;
    asked.push(`${host}${path}`);
    const json = (status, body) => {
      response.writeHead(status, { "Content-Type": "application/json" });
      response.end(JSON.stringify(body));
    };
    if (host === "openlibrary.org" && path === "/search.json") {
      const title = url.searchParams.get("title") ?? "";
      const author = url.searchParams.get("author") ?? "";
      json(200, { numFound: 1, docs: [{ key: "/works/OL1W", title, author_name: [author], first_publish_year: 1901, edition_count: 1, subject: ["Fiction"], ...differently(title) }] });
    } else if (host === "openlibrary.org" && path.endsWith("/editions.json")) json(200, { entries: [] });
    else if (host === "itunes.apple.com") json(200, { resultCount: 0, results: [] });
    else if (host === "www.googleapis.com") json(200, { totalItems: 0 });
    else json(404, { error: "not found (the run's stand-in for the sources)" });
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  return { url: `http://127.0.0.1:${server.address().port}`, asked, close: () => server.close() };
}
