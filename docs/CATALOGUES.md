# Which catalogue for which language

A survey made on 2026-12-30, for the 17 languages of the window. The question: beyond Apple Books, Google Books and Open Library, which source knows a book in its own language (its series under the name readers there use, the volume's number, the title it was first published under), and can a program ask it?

**The rule.** Armarius uses only a door a source offers to programs, within its terms: no page made for people is read by a program, no refusal is gone around, no account made, no key asked for a user. A source that wants a key of its own is said and left.

**How it was made.** Some ten requests a source (up to sixteen for four of them), on one to five known books each: a novel, a translation, a volume of a series. `[seen]` was in an answer received; `[read]` in a document only; "—" was looked for and not found, or could not be. One to five books say what a record can hold, **not how often it does**: nothing here is a measure of coverage. The list the program holds is `src/metadata/sources.ts`.

## The table

| Language | Source | Door | Key | Terms and limits | Series, number | First title | Time | Verdict |
|---|---|---|---|---|---|---|---|---|
| French | **BnF** | SRU, https | no | open | `[seen]` both | `[seen]` | 0.5 to 49 s | **in use** |
| Italian | **OPAC SBN** (ICCU) | Z39.50, `opac.sbn.it:3950`, database `nopac`; **not encrypted** | no | its page offers it to "sistemi esterni"; no limit given; the licence of the records could not be read (iccu.sbn.it does not answer from here) | `[seen]` both | `[seen]` | 0.1 to 0.4 s, silent at times | **in use** since this survey |
| Italian | OPAC SBN, REST API | https | an account for each program | — | — | — | refused (401) | closed |
| Italian | BNCF, the new BNI | — | — | 403, a check for robots | — | — | — | closed |
| Italian | Catalogo Vegetti (NILF) | none; the page says CC BY 3.0, up to 2011 | — | to ask its owners for a file | — | — | — | closed today |
| Italian | IE, Alice | REST | a login they sell | `[read]` | `[read]` | — | — | closed |
| German | **DNB** | SRU, MARC 21, https | no | "free of charge and without registration", CC0; no limit of speed written `[read]`, yet "too many requests" now and then `[seen]` | `[seen]` both ("1. Tag": the number is read out of words) | `[seen]` | 0.2 to 3.6 s | **in use** since the same day |
| German | swisscovery (SLSP) | SRU, MARC 21, https | no | "free for general use" `[read]` | `[seen]` both, where the DNB had none | `[seen]`, in a note | 0.6 to 3.8 s | to add, second |
| German | OBV, Austria | SRU, https | no, in part | full records for partners | name only | — | 1.5 to 1.9 s | adds little |
| German | K10plus | SRU | ? | — | — | — | nine silences | not known |
| Spanish | **BNE** | SRU, MARC 21, https | no | CC0 (from a search engine's extract: its pages refuse programs) | `[seen]` both; many printed editions have none | `[seen]` | 0.2 to 2.6 s | **to add** |
| Spanish | Mexico, Argentina, Chile, Colombia, the ISBN agency | none found | — | — | — | — | — | closed |
| Portuguese | PORBASE (Portugal) | a record by ISBN, https | no | CC0 `[read]` | rarely; field 225 is a publisher's | `[seen]`, in a note | 0.2 to 8.3 s | to add, by ISBN alone |
| Portuguese | BrasilAPI (the CBL's ISBNs) | JSON by ISBN, https | no | refuses going through many books `[read]` | no | no | 0.5 to 1.4 s | closed: organizing asks about many |
| Portuguese | Fundação Biblioteca Nacional | none found | — | — | — | — | — | closed |
| Dutch | **KB** | SPARQL, https | no | CC0 `[read]` | the name, **no number** | `[seen]` | 0.15 to 1.6 s | to add |
| Polish | **Biblioteka Narodowa** | REST, MARC 21 in JSON or XML, https | no | CC0 `[read]`; 100 records a page | `[seen]` both | `[seen]` | 0.3 to 1.2 s | **to add** |
| Russian, Ukrainian | **FantLab** | JSON, https | no | documented on GitHub, "test mode"; its rules want a link | `[seen]` the name, no number | `[seen]` | 0.3 to 1.3 s | to add; science fiction and fantasy alone |
| Russian | Russian State Library | robots.txt closes the search | — | — | — | — | — | closed |
| Russian | National Library, Book Chamber, rusneb.ru | none found; 403; a bad certificate | — | — | — | — | — | closed |
| Ukrainian | Vernadsky library, Book Chamber | none found | — | — | — | — | — | closed |
| Turkish | Millî Kütüphane, TO-KAT, the ISBN agency | none found; the first did not answer | — | — | — | — | — | closed |
| Turkish | Koç University | Z39.50, not encrypted | no | settings published, no terms | the publisher's only | `[seen]` | under 1 s | one university's server: ask first |
| Hebrew | **National Library of Israel** | SRU, MARC 21, https | none asked | no page of theirs offers it (their site refused us) | `[seen]` both | `[seen]` | 0.5 to 1.2 s | ask them first |
| Hebrew | the same, its API | REST | yes | — | — | — | — | closed |
| Arabic | Sudoc (ABES) | SRU, UNIMARC, https | no | licence not found | not seen | not seen | 0.15 to 1 s | to confirm; adds a title and a date |
| Arabic | Arabic Union Catalog; Qatar; Alexandria | members only; none found | — | — | — | — | — | closed |
| Japanese | openBD | JSON by ISBN, https | no | free, to present books `[read]` | **a trap**: the publisher's imprint and its number; the volume is in the title | no | 0.8 s | to add, by ISBN |
| Japanese | Media Arts Database (manga) | files each month on GitHub, 52 MB | no | free, saying what was changed | `[seen]` both | — | a file | to add, made into a file as ISFDB is |
| Japanese | RanobeDB (light novels) | JSON, https | no | ODbL, non-commercial, 60 a minute | `[seen]` both | `[seen]` | 0.3 to 2 s | ask first |
| Japanese | NDL Search | SRU, https | no | a form for who earns money or asks all the time | — | — | 503, nine times out of nine | to try again |
| Japanese | CiNii; Rakuten Books | https | yes | CiNii: academic use | — | — | — | closed |
| Korean | **National Library of Korea** | SPARQL, https | no | no licence shown there | the number, beside the ISBN | `[seen]` | 1 to 6.5 s | to add |
| Korean | the same, its ISBN API; Aladin; Naver; Kakao | https | yes | — | `[read]` for the first | `[read]` for Aladin | — | closed |
| Chinese, simplified | Bangumi | JSON, https | no | licence of the data not said | the name, no number | `[seen]` | 0.2 to 7 s | ask first |
| Chinese, simplified | National Library of China, CALIS; Douban | none found; closed | — | — | — | — | — | closed |
| Chinese, traditional | National Central Library, Taiwan | files each month or quarter, https | no | open government data | mostly the publisher's | no | a file | to add as a file; recent books only |
| Chinese, traditional | Hong Kong | files each quarter | no | open data | the same | no | a file | minor |
| English | Library of Congress | SRU, port 210, **not encrypted** | no | 30 a minute, then shut out for 72 hours `[read]` | `[seen]` both | `[seen]` | 0.3 to 1.9 s | last: Hardcover and ISFDB are there |
| English | British Library | Z39.50 | a password, for libraries | — | — | — | — | closed |
| All | **Wikidata** | SPARQL and API, https | no | CC0 | `[seen]` both | `[seen]` | 0.3 to 4 s | in use for the missing books; not when organizing |
| All | Harvard LibraryCloud | JSON, https | no | CC0 | the publisher's only | `[seen]` | 0.5 to 2.8 s | thin on novels |
| Comics | AniList | GraphQL, https | no | non-commercial, 30 a minute | whole works, no volumes | `[seen]` | 0.5 to 1.6 s | ask first |
| Comics | MangaUpdates | JSON, https | no | two a second, with a link | whole works, no volumes | among other names | 1 to 2 s | to add, with comics |

No library's record held the address of a cover. FantLab, Bangumi, RanobeDB and AniList do.

"Non-commercial": Armarius is free, and earns a commission on some store links. Whether that is commercial is for each source to say: hence "ask first".

**Three traps seen everywhere.**
- A record names the publisher's collection and the author's series in like fields ("Fantasy ; 2", "電撃文庫 1746"). The number of a collection is never a volume's.
- An ISBN asked also finds the records that only cite it. The record's own ISBN is looked at again here.
- One edition has the series, the next has not: several are to be read, and what most say kept.

## The two to add next

1. **Spanish, the BNE.** The most readers of all. The only source for Spanish where the series, the number and the first title were all seen. Its terms are to be read on its own page first.
2. **Polish, the Biblioteka Narodowa.** Fewer readers, and the best door of the survey: documented, CC0, quick, all three facts seen.

**Both speak MARC 21**, as do the DNB (in use: `dnb.rs` reads it), swisscovery, Israel's library and the Library of Congress. What will not serve as it is: the DNB files a series under its author's name (field 800), apart from the publishers' collections (830), which is its own care; elsewhere the two may be told by weighing the editions, as for Italy. Then the KB (Dutch) and Korea, each by SPARQL; FantLab. For Portuguese, Turkish and Arabic no good source was found: **Wikidata when organizing** is what would serve them, and every other language a little.

**The work, now that the catalogue goes by the language.** A catalogue is one line in `CATALOGUES` (`src-tauri/src/sorting/catalogue.rs`), a module that asks and reads its records (`bnf.rs`, `sbn.rs`, `dnb.rs`), its pause in `collect.rs`, its line in `sources.ts`, in the README and in the website's privacy pages. No text to translate: the window names the catalogue from the table. What takes the time is the trial on some twenty real books, where the faults show.

| | Work |
|---|---|
| BNE, swisscovery, Biblioteka Narodowa, Israel | half a session each |
| KB, Korea (SPARQL), FantLab, PORBASE, openBD | half a session to one each |
| Media Arts Database, Taiwan (a file made each month, as ISFDB's) | one session each, and a file to host |

## How Armarius knows a book's language

The catalogue asked depends on it, so it was looked at; nothing was changed. `book_language` (`sorting/collect.rs`) takes the first of: the text (`text_language`), what the file declares, the card, else English.

`text_language` counts small words of seven languages in the book's text: English, French, Spanish, German, Italian, Russian, Polish. It wants 500 words, and that the best language has 12 % of them. `[measured]` on a long article of Wikipedia in each language, and on five novels of Project Gutenberg:

| Language | What the text says | Then |
|---|---|---|
| English, French, German, Spanish, Italian | known (18 to 33 %) | right |
| Polish, Russian | known, just (14.4 % and 12.1 %) | a book a little drier falls to what its file declares |
| **Dutch** | **Spanish**, for the article (12.9 %); nothing for two novels (6.5 and 8.7 %) | "de", "en", "een"… : two of Dutch's commonest words are Spanish ones |
| **Portuguese** | nothing, but close to Spanish (9.0 to 11.2 % on three novels and an article) | the file's word; a text a little richer in "de" and "que" would be Spanish |
| Ukrainian | nothing (Russian at 4.2 %) | the file's word |
| Turkish, Arabic, Hebrew, Japanese, Korean, Chinese | nothing (under 1 %) | the file's word |

So a book in the ten others is known by its file or its card alone: one that declares nothing, or "en" as many converted files do, is taken for English, asked of the English stores, and its summary looked for in English.

**What I would change**, in this order:
1. **The script first.** Hebrew letters say Hebrew; kana Japanese; hangul Korean; Han characters without kana Chinese; Arabic letters Arabic (Persian apart: پ چ ژ گ); і, ї, є Ukrainian against ы, э, ъ Russian. A few hundred letters are enough, and no list of words.
2. **Small words for Portuguese, Dutch and Turkish** ("não", "uma", "você"; "het", "een", "niet"; "bir", "ve", "için"), so that they win over Spanish. Accents alone separate nothing.
3. **A lead over the second**, not only a floor of 12 %: Dutch taken for Spanish had 12.9 % against 10.4 % for French; a true language has twice the next or nearly (Spanish: 33 against 18.5).
4. Chinese in two scripts is one language here (`zho`): Taiwan's store is asked for both.

**Where a language of the window is missing from the tables**:
- `apple_stores`: Russian, Ukrainian, Polish, Turkish, Korean, Chinese, Arabic, Hebrew have no store of their own and are asked of the American and British ones. `sources.ts` has a store for each of them, used for the links to buy.
- `two_letters` (Google Books, Hardcover): all 17 are there.
- `ol_language` (Open Library): the codes that differ from MARC's are there; the others are the same in both.

## What was not checked

- How often each fact is there: a real sample, language by language.
- The ISBNs of ebooks, which libraries file apart from the printed ones.
- Any answer that needs a key.
- The terms of OPAC SBN's records, of the BNE and of Israel's library, whose pages refused or did not answer; to be read by a person.
- "None found" means the pages and the searches of that day, not that there is none.
