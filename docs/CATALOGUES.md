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
| Spanish | **BNE** | SRU, MARC 21, https | no | CC0 (from a search engine's extract: its pages refuse programs) | `[seen]` both; many printed editions have none | `[seen]` | 0.2 to 3.7 s; its `robots.txt` asks ten seconds between two questions | **in use** since the same day |
| Spanish | Mexico, Argentina, Chile, Colombia, the ISBN agency | none found | — | — | — | — | — | closed |
| Portuguese | PORBASE (Portugal) | a record by ISBN, https | no | CC0 `[read]` | rarely; field 225 is a publisher's | `[seen]`, in a note | 0.2 to 8.3 s | to add, by ISBN alone |
| Portuguese | BrasilAPI (the CBL's ISBNs) | JSON by ISBN, https | no | refuses going through many books `[read]` | no | no | 0.5 to 1.4 s | closed: organizing asks about many |
| Portuguese | Fundação Biblioteca Nacional | none found | — | — | — | — | — | closed |
| Dutch | **KB** | SPARQL, https | no | CC0 `[read]` | the name, **no number** | `[seen]` | 0.15 to 1.6 s | to add |
| Polish | **Biblioteka Narodowa** | REST, MARC 21 in JSON or XML, https | no | CC0 `[read]` (data.bn.org.pl/docs/bibs), no limit of speed written; 100 records a page | `[seen]` both, the name in Polish | `[seen]`, without its article | 0.2 to 3.1 s | **in use** since the same day |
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

## The next ones to add

The three the survey named, the DNB, the BNE and the Biblioteka Narodowa, are in use since the same day.

**They speak MARC 21**, as do swisscovery, Israel's library and the Library of Congress: `marc21.rs` reads the records. What will not serve as it is: how a series is told from a publisher's collection. The DNB files a series under its author's name (field 800), apart from the publishers' collections (830); the BNE writes both on one line (490), believed when a second place or a second publisher says the same; the Biblioteka Narodowa writes the author's name after the series' (490), and has the original name of a translated one in 800: that is each library's own care. Next, the KB (Dutch) and Korea, each by SPARQL; FantLab. For Portuguese, Turkish and Arabic no good source was found: **Wikidata when organizing** is what would serve them, and every other language a little. Tried on 2026-12-31, by author and title, on 164 books in German, Polish, Spanish and French: a right series for 13 that had none, 5 wrong ones (publishers' collections), and no first title of a translation the other sources lack; not tried in those three languages (the journal, "Wikidata and Wikipedia as a file on armarius.app"; K14 of the check-list).

**The work, now that the catalogue goes by the language.** A catalogue is one line in `CATALOGUES` (`src-tauri/src/sorting/catalogue.rs`), a module that asks and reads its records (`bnf.rs`, `sbn.rs`, `dnb.rs`, `bne.rs`, `bn_pl.rs`), its pause in `collect.rs`, its line in `sources.ts`, in the README and in the website's privacy pages. No text to translate: the window names the catalogue from the table. What takes the time is the trial on some twenty real books, where the faults show.

| | Work |
|---|---|
| swisscovery, Israel | half a session each |
| KB, Korea (SPARQL), FantLab, PORBASE, openBD | half a session to one each |
| Media Arts Database, Taiwan (a file made each month, as ISFDB's) | one session each, and a file to host |

## How Armarius knows a book's language

The catalogue asked depends on it. `book_language` (`sorting/collect.rs`) takes the first of: the text (`text_language`), what the file declares, the card, else English. Many converted files declare "en" whatever they hold, so the text comes first. Since 2026-12-30 it is told for the 17 languages of the window; before, for seven.

**How it is told**, from the heart of the text (past its first tenth, 200,000 characters at most):

1. **The script**, when more than half of the letters are of one, and there are 300 of them: Hebrew letters say Hebrew, unless Yiddish's small words are there; Arabic ones Arabic, unless Persian's, Urdu's or Kurdish's own letters are there (پ چ ژ گ…: 0.5 %; a story in Persian has 3 %); hangul Korean, kana Japanese (10 % of either is enough), Han characters without them Chinese; і ї є ґ Ukrainian (3 %), and ы without letters foreign to Russian, Russian.
2. **Small words**, for the nine languages in Latin letters. The language that has the most must have 8 % of the 500 words at least, **1.3 times what the second has**, and, for Spanish, Portuguese, Dutch, Polish and Turkish, 1 % of words a neighbour does not have ("con", "su" and "más" are not Catalan; "não" and "uma" not Galician; "een" and "niet" not Afrikaans).
3. Else **nothing**, and the file's word is taken: a language not known here, a text half in one language and half in another, a file of pictures.

**Measured** `[measured]` on 213 public-domain texts in the 17 languages (Project Gutenberg, Wikisource), and on 82 in others: Afrikaans, Belarusian, Bulgarian, Catalan, Czech, Danish, Esperanto, Finnish, Galician, Hungarian, Latin, Norwegian, Occitan, Persian, Romanian, Serbian, Swedish. "Pieces" are the same texts cut every 20,000 characters, as short books would be. The program of `main` and this one (`examples/text_language_check.rs`):

| Language | Texts | Right before | Right now | Pieces | Right before | Right now |
|---|--:|--:|--:|--:|--:|--:|
| English | 14 | 14 | 14 | 222 | 222 | 222 |
| French | 14 | 14 | 14 | 323 | 323 | 323 |
| German | 14 | 14 | 14 | 232 | 231 | 231 |
| Spanish | 14 | 14 | 14 | 239 | 239 | 239 |
| Italian | 14 | 14 | 14 | 233 | 226 | 224 |
| Polish | 25 | 23 | 24 | 123 | 121 | 122 |
| Russian | 5 | 2 | 5 | 16 | 8 | 16 |
| Portuguese | 27 | 0 | 26 | 221 | 0 | 220 |
| Dutch | 14 | 0 | 14 | 273 | 0 | 273 |
| Turkish | 8 | 0 | 8 | 10 | 0 | 10 |
| Ukrainian | 6 | 0 | 6 | 4 | 0 | 4 |
| Arabic | 1 | 0 | 1 | 1 | 0 | 1 |
| Hebrew | 6 | 0 | 6 | 49 | 0 | 49 |
| Japanese | 14 | 0 | 14 | 72 | 0 | 72 |
| Korean | 8 | 0 | 8 | 27 | 0 | 27 |
| Chinese | 29 | 0 | 29 | 89 | 0 | 89 |
| Others (right: told as nothing) | 82 | 59 | 81 | 816 | 618 | 741 |

- **Told wrong before, not now**: three books in Portuguese and 40 pieces of 221, taken for Spanish; every book in Catalan (12), two in Galician and three in Esperanto, taken for Spanish; five of six in Bulgarian, taken for Russian.
- **Still told wrong**: one text of the others, a Latin reader with its notes in English; 75 pieces, of which 72 are of it and of a Horace annotated in English, two are Galician and one Afrikaans that quotes Dutch.
- **Not told**: a Polish text of 391 words; a Portuguese poem of the seventeenth century, spelled "nam" and "naõ". In pieces, Italian loses two of 233, both of Jacopone da Todi, who wrote in Umbrian in the thirteenth century.
- **The lead** `[measured]`: 1.35 at the least on a whole text (the same Jacopone), 1.58 on the others. On 63 texts made half of one language, half of another, 22 are still told (as one of the two); 58 had the 12 % that was asked before.
- **Prose of today** `[measured]`, three long articles of Wikipedia (Paris, the Second World War, the dog) in each: 47 in the languages of the window, 19 told right before, all 47 now, whole and in pieces; 37 in sixteen others (Persian, Urdu, Yiddish, Kurdish, Kazakh, Macedonian, Azerbaijani…), 7 told wrong before, none now.
- Chinese in two scripts is one language here (`zho`).

**Where a language of the window goes, once known**: Google Books, Hardcover (`two_letters`) and Open Library (`ol_language`) have all 17.

**Apple's stores** `[measured]` on 2026-12-30: five well-known books or series a language (three classics more for Chinese), the title and the author as a reader of that language writes them, asked of the country's store that `sources.ts` names and of the American one. In how many the book was found, in its language:

| | Its own store | The American one |
|---|--:|--:|
| Polish (`pl`) | 3 of 5 | 3 of 5 |
| Russian (`ru`) | 0 | 4 |
| Ukrainian (`ua`) | 0 | 4 |
| Turkish (`tr`) | 0 | 1 |
| Korean (`kr`) | 0 | 1 |
| Chinese (`tw`) | 3 of 8, the classics | 7 of 8 |
| Arabic (`ae`) | 0 | 3 |
| Hebrew (`il`) | 0 | 0 |

Every store answers. A common word asked of the Korean, Arabic and Israeli ones finds free classics, nearly all in English. Asked in place of the American one, they would lose the books it has; asked beside it, they would cost a request a book, of the twenty a minute Apple allows, for nothing seen. So `apple_stores` gives Poland's store for Polish, and still the American and British ones for the seven others.

**To buy a missing book**, both are asked, whatever the language: the store `sources.ts` names, then the American one, and each that has the book is offered with its price. There a request more costs little: it is one book, when its panel is opened.

## What was not checked

- How often each fact is there: a real sample, language by language.
- The ISBNs of ebooks, which libraries file apart from the printed ones.
- Any answer that needs a key.
- The terms of OPAC SBN's records, of the BNE and of Israel's library, whose pages refused or did not answer; to be read by a person.
- "None found" means the pages and the searches of that day, not that there is none.
