# What testers and the maintainer reported

One file a day of returns, `YYYY-MM-DD.md`, written by the session that receives them, then dealt with: the test that fails first, then what puts it right. **No name, address or number of a tester is ever written here**: this repository is public. The testers write to the maintainer, who hands their words to a session.

- [2026-12-31](2026-12-31.md): twelve trials "ok", a choice answered, and a real Kobo that did not sync.

## Before this folder: 22 to 31 December 2026

What [the journal](../JOURNAL.md) tells since the day 0.9.3 was published. The title of each entry is its section there. What was only asked for, and what a session found by itself, is not here. Each test named was looked for in the code on 31 December 2026, and is there.

| Day | Who | The return | The entry | Answered by | Its test |
|---|---|---|---|---|---|
| 22 | a tester | An old Kindle is not seen by USB on a Mac; each book is fetched by hand and mailed | Books sent by mail, decided and cut into sessions | #156, then #158 to #160 | `mail/tests.rs`, `a_kindle_is_sent_the_epub_with_the_cards_details_and_not_the_azw3` (the mail; nothing was done for the USB) |
| 23 | maintainer | A comic in PDF, read on the night paper, has its colours turned over | Books of pages open on a light paper | #185 | `bookReader.test.tsx`, "is a light one when the others are read at night" |
| 23 | maintainer | A comic in PDF cannot be made a CBZ: its first page "is not a picture alone" | A comic's PDF made into a CBZ, its pages drawn | #186 | `convert/pdf/cbz.rs`, `draws_a_page_that_is_not_a_picture_alone` |
| 24 | maintainer | A double click on `Armarius.mcpb` asks which program to open it with | The file is dragged, and a terminal is said | #205 | `assistant.test.tsx`, "makes one file for Claude Desktop where the user says, and shows it" |
| 24 | maintainer | Signing in with a Microsoft account works | Armarius is registered at Microsoft | #208 | **none**: a trial that passed |
| 24 | maintainer | A message sent by a Microsoft account whose address is at Gmail arrives among the junk | A Microsoft account whose address is elsewhere | #209 | `mailSignIn.test.tsx`, "at Microsoft with an address of another house" |
| 24 | maintainer | Signing in at Google stops: "client_secret is missing" | Signed in at Google for real | #210 | `mail/tests/signed_in.rs`, `an_identifier_without_its_word_offers_no_sign_in_at_google` |
| 24 | maintainer | Armarius opens with Claude Desktop, and comes back each time it is closed | The relay opens Armarius at the first call | #211 | `connector/carry.rs`, `armarius_is_opened_by_a_call_and_told_what_was_said_before_it` |
| 25 | maintainer | The trial build shows no "Sign in with Google" | Google's identifier is in the source | #213 | **none**: the tests use an identifier of their own, so none says that a build has the true one |
| 26 | maintainer | The window stands out of the screen at each start | The window opens within its screen | #227 | `window_place.rs`, `a_window_left_out_of_its_screen_is_brought_back_into_it` |
| 26 | maintainer | "Improve the cover's quality" gives back a cover lost in a white page | "Sharper cover" takes a cover out of its white page | #235 | `folder/enhance.rs`, `takes_a_cover_out_of_its_white_page` |
| 28 | maintainer | On Omarchy, beside another window, covers are too narrow and clicks fall beside their button | Armarius on Omarchy | #244 | `desktop.rs`, `a_desktop_that_lays_its_windows_out_is_known_by_its_name_or_its_sign` (which desktop it is; **the drawing has none**) |
| 28 | maintainer | On Omarchy, half a screen and its theme work, then the small tiles | Seen on Omarchy (two entries) | #245, #270 | **none**: trials that passed |
| 28 | maintainer | Sharpening a cover widens the menu's column, in Omarchy's theme | The menu's column keeps its width | #269 | `columnWidth.test.ts`, "is 248 px wide whatever it holds" |
| 28 | maintainer | "They Cry", a twelfth volume, is told missing, then no longer | The right list of a series, and the books that hold several volumes | #282 | `releases/hardcover.rs`, `the_list_is_chosen_on_its_whole_content_not_on_the_five_titles_of_the_search` |
| 28 | maintainer | Series owned as omnibus volumes are told missing | The same | #282 | `releases/mod.rs`, `an_omnibus_filed_in_another_series_owns_its_volumes` |
| 29 | maintainer | "Cover deleted" stands on "Accept this book" | A message stood on "Accept this book" | #315 | `saidAtFoot.test.tsx`, "is said above “Accept this book”, not on it" |
| 31 | maintainer | Signing in at Google goes through without "Google hasn't verified this app" | Google's review has passed, and the window says "e-mail" | #371 | **none**: a trial that passed |

**Faults put right without a test of their own**: two. That a build holds Google's identifier (#213), and the drawing of the window beside another on Omarchy (#244), which was seen by the maintainer only.

**Not here**: the two testers who answered are counted in the check-list, but of what they wrote the journal has the line on the Kindle alone. Trials ticked in the check-list by a word, with no fault and no entry in the journal, are in the check-list.
