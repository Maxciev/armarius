// A member's shelves at Hardcover, stood in for by the run of the window (`life-hardcover`, in
// life-steps.mjs): no session reads or writes a real account (docs/READING-LIFE.md, decision 12).
//
// It answers what `releases/hardcover_shelf.rs` asks, as the published schema says Hardcover does,
// and as the Rust's own tests have it (`outside_tests/hardcover.rs`): a status that changes ends the
// reading under way, or makes one, dated by the site.

/** The day the stand-in writes by itself. */
export const DATED = "2001-01-01";

/** Shelves that open to this key alone; `takes` is given to the stand-in for the sources. */
export function hardcoverStandIn(key) {
  const stand = {
    /** The member's books: `{ id, book_id, status_id, rating, user_book_reads, edition, book, has_review }`. */
    shelves: [],
    /** ISBN → the number of its book. */
    editions: new Map(),
    /** The names of the writings asked for, in order. */
    written: [],
    /** Puts a book on the shelves, as the member would on the site. */
    put({ title, author, isbn = null, status, rating = null, finished = [] }) {
      const id = number();
      const reads = finished.map((day) => ({ id: number(), started_at: null, finished_at: day, finished_at_precision: 1 }));
      const book = { title, contributions: [{ contribution: null, author: { name: author } }] };
      const one = { id, book_id: number(), status_id: status, rating, has_review: false, user_book_reads: reads, edition: isbn ? { title, isbn_13: isbn, isbn_10: null } : null, book };
      stand.shelves.push(one);
      return one;
    },
    takes(request, response, host, path) {
      if (host !== "api.hardcover.app" || path !== "/v1/graphql") return false;
      const parts = [];
      request.on("data", (part) => parts.push(part));
      request.on("end", () => {
        const known = request.headers.authorization === `Bearer ${key}`;
        const { query, variables } = JSON.parse(Buffer.concat(parts).toString("utf8"));
        response.writeHead(known ? 200 : 401, { "Content-Type": "application/json" });
        response.end(JSON.stringify(known ? { data: answer(query, variables ?? {}) } : { error: "Unable to verify token" }));
      });
      return true;
    },
  };
  let last = 100;
  const number = () => ++last;
  const reading = (id) => {
    for (const one of stand.shelves) for (const read of one.user_book_reads) if (read.id === id) return [one, read];
    throw new Error(`no reading ${id}`);
  };
  const turned = (one, status) => {
    one.status_id = status;
    const open = one.user_book_reads.find((read) => !read.finished_at);
    if (status === 2 && !open) one.user_book_reads.push({ id: number(), started_at: DATED, finished_at: null, finished_at_precision: null });
    if (status === 3 && open) open.finished_at = DATED;
    if (status === 3 && !open) one.user_book_reads.push({ id: number(), started_at: null, finished_at: DATED, finished_at_precision: 1 });
  };
  const answer = (query, v) => {
    if (query.includes("me {")) return { me: [{ id: 7, username: "window-run" }] };
    if (query.includes("user_books_aggregate")) return { user_books_aggregate: { aggregate: { count: stand.shelves.length } } };
    if (query.includes("user_books(")) return { user_books: stand.shelves.slice(v.offset, v.offset + v.limit) };
    if (query.includes("editions(")) return { editions: v.isbns.filter((isbn) => stand.editions.has(isbn)).map((isbn) => ({ isbn_13: isbn, book_id: stand.editions.get(isbn) })) };
    const name = /(\w+)\((?:object|id|user_book_id): \$/.exec(query)?.[1];
    const done = (id, more = {}) => ({ [name]: { id, error: null, ...more } });
    if (["insert_user_book", "update_user_book", "insert_user_book_read", "update_user_book_read", "delete_user_book_read"].includes(name)) stand.written.push(name);
    if (name === "insert_user_book") {
      const { book_id, status_id, rating = null } = v.object;
      const one = { id: number(), book_id, status_id, rating, has_review: false, user_book_reads: [], edition: null, book: { title: `Book ${book_id}`, contributions: [] } };
      stand.shelves.push(one);
      turned(one, status_id);
      return done(one.id, { user_book: one });
    }
    if (name === "update_user_book") {
      const one = stand.shelves.find((book) => book.id === v.id);
      if (v.object.rating) one.rating = v.object.rating;
      if (v.object.status_id) turned(one, v.object.status_id);
      return done(one.id, { user_book: one });
    }
    if (name === "insert_user_book_read") {
      const read = { id: number(), started_at: null, ...v.read };
      stand.shelves.find((book) => book.id === v.id).user_book_reads.push(read);
      return done(read.id);
    }
    if (name === "update_user_book_read") {
      Object.assign(reading(v.id)[1], v.read);
      return done(v.id);
    }
    if (name === "delete_user_book_read") {
      const [one, read] = reading(v.id);
      one.user_book_reads = one.user_book_reads.filter((other) => other !== read);
      return done(v.id);
    }
    throw new Error(`not stood in for: ${query}`);
  };
  return stand;
}
