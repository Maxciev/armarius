# Books sent by mail

How Armarius sends a book to an e-reader without the cable: by e-mail, from the user's own mail account, to the address the reader has (Send to Kindle, Send-to-PocketBook). What each session has to do is in the [audit](AUDIT.md), "The sessions of the mail account"; this page is what they build, and it is kept up to date as they build it.

Written on 2026-12-22, from a tester's note: a Kindle his Mac does not see by USB, filled by mail, each file fetched by hand from the library's folder.

## What it is

- Armarius keeps **one mail account**, the user's own, and sends through that account's server (SMTP). Nothing goes through a server of ours: the message leaves the user's computer for their mail provider, and from there to the reader's maker.
- **A reader has an address** (`…@kindle.com`). It is kept with what Armarius remembers of that reader, beside its owner and its colour. A reader that was never plugged in can be added by hand, with a name, a family and an address: it is then a reader like the others, sent to by mail only.
- **Sending is the gesture that exists**: "Send to…" lists the readers plugged in and, under them, the readers that have an address. One plugged in is sent to by the cable.
- One message a book, the file attached. Armarius says the message left; it cannot know that the reader received it (see "What Armarius cannot know").

It is the first thing Armarius sends by itself. The README's "Privacy" says so, and the roadmap's "nothing sent to a service the user did not set up" holds: no account, no sending.

## What is known of each family

Read on 2026-12-22. A line marked **[thought]** was not read on the maker's own page: the session that builds on it reads that page first.

**Kindle (Send to Kindle).** From Amazon's help pages ("Learn About Sending Documents to Your Kindle Library", "Learn How to Use Your Send to Kindle Email Address", "Kindle E-Readers Released in 2012 or Earlier"):

- Taken: EPUB, PDF, TXT, RTF, HTML and HTM, and pictures (JPEG, GIF, PNG, BMP). MOBI and AZW are not in the list: **by mail a Kindle gets the EPUB**, which Amazon converts; by the cable it gets the AZW3 Armarius makes. The two ways are opposite.
- 50 MB a message, 25 attachments, delivery tried for 60 days.
- The sender's address must be in the account's list of approved addresses (15 at most), whole: since April 2025 a part of an address or a domain alone is no longer taken. The list is at Amazon, "Manage Your Content and Devices › Preferences › Personal Document Settings".
- The Kindles of 2012 and before (Kindle 1 and 2, DX, Keyboard, Kindle 4 and 5, Touch, the first Paperwhite) no longer receive by mail since 2026-05-20: the cable only.
- **[thought]** Amazon sometimes asks the account's owner, by a message, to confirm a document received; the help pages do not say so.
- Amazon's cover and page numbers are its own: what `device/kindle.rs` writes beside a book sent by the cable has no use here.

**PocketBook (Send-to-PocketBook).** **[thought]**, from a user guide and forums: an address `…@pbsync.com`, made when the service is set up on the reader; a list of trusted senders, a sender unknown getting a message with a link to be added; EPUB, PDF, FB2, TXT, DJVU, RTF, HTML, DOC and DOCX taken. Vivlio: nothing read.

**Kobo, tolino, Nook, Boox.** No address of their own. Their ways without the cable are others (the roadmap, "Without the cable").

## The mail providers

**[thought]**, all of it, until read on each provider's own page by session M2:

- Gmail, iCloud, Yahoo, Fastmail: a password made for one application ("app password"), which asks for two-step sign-in on the account. Gmail lets a message be 25 MB at most, attachment encoded: a file of some 18 MB.
- Outlook.com and Hotmail: sign-in by password over SMTP ended in September 2024 (OAuth alone). **Not possible** in this first version, and said so on screen.
- Orange, Free, SFR, La Poste, GMX, web.de and the like: the account's own password.
- Proton: through its Bridge on the computer only.

## Decisions

Taken by the main session on 2026-12-22; the maintainer chose the mail account inside Armarius (and not the user's mail program opened with the file) the day before.

1. **One account, on this computer.** Its address, server, port, kind of connection and user name are in `settings.json`; its password is in the system's secure store like the other keys (in the file where the system has none, which the screen already says), and never goes back to the window.
2. **Password over TLS, nothing else.** Port 465 (TLS from the first byte) or 587 (STARTTLS); the certificate is checked; a server that offers no TLS is refused. No OAuth in this version.
3. **The address belongs to the reader**, in `<library>/.armarius/readers/<key>.json`, so it follows the library like the owner and the colour. A reader added by hand has a key that starts with `mail:`.
4. **The file is chosen by Armarius, as by the cable**: the best format that family takes by mail, among the book's files; when the book has none, the same question as by the cable, and the same converter (to EPUB). An EPUB leaves with the card's details written in, as by the cable. **One file chosen by hand** goes from its line on the book's page ("Send by mail to…"), the one place where a book's files are picked.
5. **One message a book.** The attachment bears the name the file would have on the reader; the subject is the book's title; the text is one line.
6. **Too large is said before it is sent**, where it can be known: the family's limit (50 MB for a Kindle) and the limit the mail server announces.
7. **What was sent is remembered** on the reader like a book sent by the cable, so the book shows that reader's dot.
8. **No real message in a trial.** With `ARMARIUS_MAIL_AT` set to an address of this computer (`127.0.0.1:<port>`), every message goes there, in clear and without sign-in, in place of the account's server: tests and runs use a server of their own. Any other address is not taken.

Left out of this version: OAuth (Outlook.com, a Google account without an app password); several accounts; several books in one message; anything read back from the mailbox.

## What Armarius cannot know

Whether the book arrived. A sender not approved, a file Amazon cannot convert, a reader too old: the refusal comes to the user's mailbox, or not at all. So the message after a sending says "sent", never "on the reader", and says once where the approved addresses are set.

## The contract between the Rust and the window

Sessions M1 (the Rust) and M2 (the window) are written at the same time, against this. M1 is right where the two differ: what it had to change is written here by M1, under "Changed while built", and M3 brings the window to it.

Everything crosses in camelCase, as the other commands do. An error is an `AppError`: `{ code, detail }`, said by the window as `errors.<code>`.

**The account**

```
MailAccount { address, host, port, security: "tls" | "starttls", username }
PublicSettings gains  mail: MailAccount | null,  hasMailPassword: boolean
```

- `set_mail_account(account: MailAccount | null, password: string | null) -> PublicSettings`. `account: null` removes the account and its password. `password: null` keeps the one saved.
- `check_mail_account() -> ()`: sends a short message from the account to its own address.

**The readers**

```
KnownReader gains  address: string | null,  mailFormats: string[]
```

`mailFormats`: what that reader takes by mail, best first; empty while it has no address.

- `reader_set_address(key, address: string | null)`, answering as `reader_set_owner` does.
- `reader_add(name, profile, address) -> KnownReader`: a reader never plugged in.

**The sending**

- `mail_plans(reader: key, books: number[], format: string | null)`, answering as `convert_plans` does.
- `mail_send(reader: key, books: number[], convert: boolean | null, convertPages: boolean | null, format: string | null) -> SendReport`, the report `device_send` gives. `format` names the one file chosen by hand, for one book.
- Events while it runs: `mail-send` `[done, total, title]` and `mail-convert` `[title, to, percent]`.
- `cancel_mail_send()`: stops before the next book.

**The errors**

| Code | When |
|---|---|
| `mailNoAccount`, `mailNoPassword` | nothing to send with |
| `mailNoAddress` | the reader has no address |
| `mailUnreachable` | the server is not found, or does not answer the call |
| `mailNotSecure` | no TLS offered, or a certificate refused |
| `mailRefused` | the sign-in is refused |
| `mailSenderRefused`, `mailRecipientRefused` | the server refuses the address the message leaves from, or the reader's |
| `mailTooLarge` | over the family's limit or the server's; `detail` is the limit in bytes when it is known |
| `mailSilent` | the server stopped answering |
| `mailFailed` | anything else; `detail` is the server's own line |
| `alreadyRunning` | a sending by mail is under way |

In a `SendReport`, a book not sent is in `failed` with its code, or in `noFormat`.

### Changed while built

Nothing yet.

## Tried, and not tried

Nothing is built yet. No session has a mail account: what is tried goes to a server on the computer. A real account, a real Kindle and Amazon's answer are the maintainer's and the testers' to try, and this page says so until they have.
