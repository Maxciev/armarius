// "You might like" (docs/CONNECTOR.md): books the library does not have, proposed by the assistant
// the user connected and checked by Armarius against its sources. Armarius calls no assistant: the
// box under "Missing books" (`components/Discover.tsx`) gives a request to copy into it.

/** The language the assistant is asked to write in, by its English name ("fr" → "French"). */
function languageName(code: string): string {
  return new Intl.DisplayNames(["en"], { type: "language" }).of(code) ?? code;
}

/** What a person pastes into their assistant to have books proposed; `language` is the window's own. */
export function discoverPrompt(language: string): string {
  return `Propose books I might like and do not have, with the tools of Armarius, my library of e-books on this computer.

1. Read my library: library_overview first, then books_find for the authors, the series and the tags I have most of. Look at what I read, not only at the first page.
2. Call discover_get: it says what is shown to me already, and what I said was not for me. Propose none of these again.
3. Call discover_propose with ten to twenty books that exist, by their real titles and authors. No book I have, under any title or in any language. For each:
   - reason: one or two sentences to me, in ${languageName(language)}, 300 characters at most, on why this book and not another;
   - because: the ids of one to five books of my library it comes from.
   Give no address, no price and no shop: Armarius makes the shops' links itself.
4. Armarius then checks each book with its sources, one after the other: this can take minutes, up to one for a single book. Meanwhile propose nothing again: call discover_get again, as often as it takes, until "checking" is 0. If books were refused, read why, and propose others in their place, once.

Then tell me in a few words what you proposed: I look at the books in Armarius, under "Missing books".`;
}
