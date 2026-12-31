# Books sent by mail

How Armarius sends a book to an e-reader without the cable: by e-mail, from the user's own mail account, to the address the reader has (Send to Kindle, Send-to-PocketBook). What each session has to do is in the [audit](AUDIT.md), "The sessions of the mail account"; this page is what they build, and it is kept up to date as they build it. A second way to set the account up, signing in at Google or at Microsoft without a password, is built and waits for Armarius to be registered there: "Signing in without a password", further down, with its own sessions (M4 to M6).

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

**Read on 2026-12-22** by session M2, each on the provider's own help page, signed in nowhere. The window's list is [`src/mailProviders.ts`](../src/mailProviders.ts); a provider that is not in it is "Another provider", its server typed by hand.

| Provider | Server, port | Signs in with | Largest message | Page read |
|---|---|---|---|---|
| Gmail | `smtp.gmail.com`, 465 TLS (or 587) | whole address, app password (needs two-step sign-in) | 25 MB | [app passwords](https://support.google.com/accounts/answer/185833), [server](https://developers.google.com/workspace/gmail/imap/imap-smtp), [size](https://support.google.com/mail/answer/6584) |
| iCloud Mail | `smtp.mail.me.com`, 587 | whole address, app-specific password (needs two-factor) | 20 MB | [server](https://support.apple.com/en-us/102525), [password](https://support.apple.com/en-us/102654), [size](https://support.apple.com/en-us/102198) |
| Yahoo Mail | `smtp.mail.yahoo.com`, 465 or 587 | whole address, app password ("aren't available for all accounts") | 25 MB | [server](https://help.yahoo.com/kb/SLN4075.html), [password](https://help.yahoo.com/kb/SLN15241.html), [size](https://help.yahoo.com/kb/SLN5673.html) |
| AOL | `smtp.aol.com`, 465 | app password (not for every account) | not looked for | [password](https://help.aol.com/articles/create-and-manage-app-password) |
| Fastmail | `smtp.fastmail.com`, 465 (or 587) | the sign-up address, app password only; the Basic plan has no SMTP | 70 MB | [server](https://www.fastmail.com/help/articles/1500000278342/server-names-and-ports/) |
| Orange | `smtp.orange.fr`, 465 | whole address, a password made for mail programs ("recommandé") | 25 MB | [settings and password](https://assistance.orange.fr/) |
| Free | `smtp.free.fr`, 587 or 465 | whole address, the mailbox's password | not said | [settings](https://assistance.free.fr/articles/609) |
| La Poste | `smtp.laposte.net`, 587 | the part before the @, the mailbox's password (said by its older page only) | 10 MB | [settings](https://aide.laposte.net/contents/comment-parametrer-un-logiciel-de-messagerie-pour-envoyer-et-recevoir-mes-courriers-electroniques) |
| GMX | `mail.gmx.net` (gmx.net, gmx.de) or `mail.gmx.com` (gmx.com, gmx.fr), 587 or 465 | the address, the account's password; an app password once two-factor is on | 20 MB free (net), 50 MB (com) | [net](https://hilfe.gmx.net/pop-imap/imap/imap-serverdaten.html), [com](https://support.gmx.com/pop-imap/imap/server.html) |
| WEB.DE | `smtp.web.de`, 587 or 465 | as GMX | 20 MB free | [settings](https://hilfe.web.de/pop-imap/imap/imap-serverdaten.html) |
| T-Online | `securesmtp.t-online.de`, 465 or 587 | a password set apart for mail programs | not looked for | [password](https://www.telekom.de/hilfe/apps-dienste/e-mail/programm-passwort-verwalten) |
| Libero | `smtp.libero.it`, 465 | whole address, the account's password | not looked for | [settings](https://aiuto.libero.it/articolo/mail/configurare-libero-mail-con-client-di-posta-imap-e-smtp/) |
| Outlook.com, Hotmail, Live, MSN | `smtp-mail.outlook.com`, 587 | OAuth alone since 2024-09-16: **not possible** in this version, and said so on screen | not read | [settings](https://support.microsoft.com/en-us/outlook/pop-imap-and-smtp-settings-for-outlook-com) |

What the pages change to what was thought:

- **GMX and WEB.DE take no mail from a program until "POP3/IMAP" is turned on** in the mailbox's own settings, sending included, and it turns itself off again after long disuse. A right password is refused before that. The window says it under the password, for these two alone, since 2026-12-28, with the page that says how: [gmx.net](https://hilfe.gmx.net/pop-imap/einschalten.html), [gmx.com](https://support.gmx.com/pop-imap/toggle.html), [WEB.DE](https://hilfe.web.de/pop-imap/einschalten.html).
- **An attachment grows by a third** in a message: 25 MB is a file of some 18 MB, La Poste's 10 MB one of some 7.
- **Microsoft's pages disagree**: sign-in by password "no longer available" on one, app passwords "for smart devices" still on another. Not tried.
- **Proton** is not in the list. Its Bridge is a server on the computer (`127.0.0.1`, port 1025) with **a certificate of its own**, which decision 2 refuses unless the system trusts it, and it is for paid plans: see "Left for the maintainer". An address on one's own domain can have an SMTP token (`smtp.protonmail.ch`, 587), typed by hand.
- **SFR and Posteo were not read** (their sites take no automated reading), so they are not in the list.
- **[thought]** AOL's and T-Online's user name is the whole address: found in search results, not on the page itself.

At Amazon the approved addresses are under "Manage Your Content and Devices", "Preferences", "Personal Document Settings"; up to 15 of them. No link leads straight there: the window opens the one Amazon's help page on that list gives (`/mn/dcw/myx.html#/home/settings/payment`), at the shop of the language shown. **[thought]** Where it lands once signed in, and that each country's shop has it. **[thought]** Where a Kindle shows its own address ("Send to Kindle" in its settings): only Amazon's older guides say it; that page of Amazon's lists it too.

## Decisions

Taken by the main session on 2026-12-22; the maintainer chose the mail account inside Armarius (and not the user's mail program opened with the file) the day before.

1. **One account, on this computer.** Its address, server, port, kind of connection and user name are in `settings.json`; its password is in the system's secure store like the other keys (in the file where the system has none, which the screen already says), and never goes back to the window.
2. **Password over TLS, nothing else.** Port 465 (TLS from the first byte) or 587 (STARTTLS); the certificate is checked; a server that offers no TLS is refused. No OAuth in this version.
3. **The address belongs to the reader**, in `<library>/.armarius/readers/<key>.json`, so it follows the library like the owner and the colour. A reader added by hand has a key that starts with `mail:`.
4. **The file is chosen by Armarius, as by the cable**: the best format that family takes by mail, among the book's files; when the book has none, the same question as by the cable, and the same converter (to EPUB). An EPUB leaves with the card's details written in, as by the cable. **One file chosen by hand** goes from its line on the book's page ("Send by mail to…"), the one place where a book's files are picked.
5. **One message a book.** The attachment bears the name the file would have on the reader; the subject is the book's title; the text is one line.
6. **Too large is said before it is sent**, where it can be known: the family's limit (50 MB for a Kindle) and the limit the mail server announces.
7. **What was sent is remembered** on the reader like a book sent by the cable, so the book shows that reader's dot.
8. **No real message in a trial.** With `ARMARIUS_MAIL_AT` set to an address of this computer (`127.0.0.1:<port>`), every message goes there, in clear and without sign-in, in place of the account's server: tests and runs use a server of their own. Any other address is not taken. `scripts/mail-stand-in.mjs` is such a server, for the runs and by hand (`node scripts/mail-stand-in.mjs --keep <folder>`).

Left out of this version: OAuth (Outlook.com, a Google account without an app password), since planned under "Signing in without a password"; several accounts; several books in one message; anything read back from the mailbox.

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
| `mailSilent` | the server stopped answering before it had the whole message |
| `mailUnsure` | the server had the whole message and said neither yes nor no: it may have left (added by M3) |
| `mailFailed` | anything else; `detail` is the server's own line |
| `alreadyRunning` | a sending by mail is under way |

In a `SendReport`, a book not sent is in `failed` with its code, or in `noFormat`.

### Changed while built

By M1, on 2026-12-22. The commands, the events and the shapes are as written above; what follows is what the window has to know besides.

- **One code more, `mailBadAddress`**: `set_mail_account`, `reader_set_address` and `reader_add` refuse what is not one address alone ("Ada <ada@example.org>", two addresses, letters outside ASCII), `detail` being what was typed. `set_mail_account` gives it too for a server without a name or a port of 0, `detail` being `host:port`. Nothing is saved then. `reader_set_address` with an empty text removes the address, as `null` does.
- **An empty `username` becomes the address**, and comes back so in `PublicSettings`.
- **A reader added by hand** has an empty `seenAt`: it was never plugged in. Without a name it takes its family's, or its address in a family that has none; a family Armarius does not know becomes "generic".
- **`books` of a `KnownReader` holds the books sent by mail too.** They are kept apart in the reader's file (`mailed`): a reader plugged in and read again says nothing of them, and would otherwise make the library forget them. The date it was last seen does not move with a sending by mail.
- **`mailTooLarge`**: `detail` is a number of bytes to compare with **the file**: the family's limit, or the largest file that fits in the message the server takes (about 73 % of the limit it announces). When the server refuses without having announced one, `detail` is its line, which is not a number.
- **A fault of the server or of the account stops the sending**: after `mailUnreachable`, `mailNotSecure`, `mailRefused`, `mailSilent`, `mailSenderRefused` or `mailRecipientRefused`, the books left are not tried and are each in `failed` with the same code and detail. `mailTooLarge` and `mailFailed` go on with the next book.
- **What stops `mail_send` whole** (an error, no report): `mailNoAccount`, `mailNoPassword`, `mailNoAddress`, `alreadyRunning`. `check_mail_account` gives any code of the sending but `mailNoAddress`.
- **`format` given**: that file goes as it is, never converted. One the book lacks, or the reader does not take by mail, is in `mail_plans` as impossible (`noSource`, `noTarget`) and in the report's `noFormat`.
- **`detail` of a refusal is the server's line**, its code first (`535 5.7.8 …`), for every code and not for `mailFailed` alone.
- **A sending by the cable and one by mail may run together**; `alreadyRunning` is for two by mail.
- **`ARMARIUS_MAIL_AT` set to anything but an address of this computer and a port sends nothing at all** (`mailUnreachable`, `detail` says why): falling back on the account's server would send a real message from a trial written wrong. An account and a password (made up) are still asked for.
- **The text of the message is in English** in every language: one line, the title, the first author, "Sent by Armarius."; the check's message as well.

By M3, the same day, once the two were joined:

- **One code more, `mailUnsure`**, and the slow server settled. The 45 seconds of silence hold for every answer but one: once the whole message is given, the server has the **ten minutes** the standard allows it (RFC 5321, 4.5.3.2.6), for a server that looks at a large file before it says yes was told as silent, and the book sent again came twice. When those ten minutes pass, or the call is cut after the message was given, nobody can say whether it left: the book is in `failed` with `mailUnsure`, the window does not count it among those not sent, and says it apart ("may have been sent by mail… look on the e-reader before sending the book again"). It stops the sending, as the server's other faults do, but the books left, which were not tried, come back with `mailSilent`.
- **Stop, while the server takes the message**: the wait ends within a second, once the first 45 seconds are over; the book is `mailUnsure`. Before that the Stop waits for the answer, as it does everywhere else.
- **The check of the account** never waits those ten minutes: a server that takes the short message and says nothing is `mailSilent` after 45 seconds.

## Left for the maintainer

Both were answered on 2026-12-28.

- **GMX and WEB.DE refuse a right password** until "POP3/IMAP" is turned on in the mailbox's own settings (and it turns itself off after long disuse). The window then says that the address or the password was refused. **Answered: a line under the password for these two, in the 17 languages, with the link to the page that says how** (`switchedOn` in `mailProviders.ts`). Done the same day. The words of the error itself are unchanged.
- **Proton's Bridge has a certificate of its own**, which decision 2 refuses (`mailNotSecure`) unless the user has the system trust it. **Answered: looked at after 1.0.** Until then it stays refused, and the guide's page says so; what could be taken later is a certificate nobody vouches for, from this computer's own address (`127.0.0.1`) alone.

## Signing in without a password

Written on 2026-12-23, on the maintainer's word of that day: Gmail is among the mailboxes most used, a password made for one application is the hard step of setting the account up, and Outlook.com and Hotmail cannot be set up at all. It is built: the Rust (M4), the window (M5), and the two joined and tried against stand-ins of both providers (M6). Nothing shows until a build has an identifier. **Signed in for real at Google by the maintainer on 2026-12-24** (a client in "Testing", the identifier by its variable): the account signed in, and "Try" sent a message that arrived. Nobody has at Microsoft, and no book has gone to a real reader that way yet. The sessions are in the [audit](AUDIT.md), "The sessions of the mail sign-in" (M4 to M6).

### What it is

- **A second way to set up the one mail account**: "Sign in with Google" or "Sign in with Microsoft", in place of a password. The browser opens on the provider's own page, the user chooses their account and says yes there, and comes back to Armarius. Armarius never sees the password and keeps none.
- **What Armarius is given is a leave to send, and nothing else.** At Google, the scope `gmail.send`: Armarius cannot read, list nor delete a message. At Microsoft, `SMTP.Send`. The leave is kept in the system's secure store, where the password would be. "Sign out" takes it back, and so can the user on the provider's own page.
- **The password stays.** Every provider keeps the way that exists, and Gmail has both.
- **Still no server of ours.** What is new: Armarius has a name at Google and at Microsoft (an identifier built into the application, public as Hardcover's is), so each of them knows that a sending comes from Armarius. The README's "Privacy" says so; the website's privacy page, which Google asks for, has to ("For the website", below).
- **Not shown in a build that has no identifier.** Until the maintainer has registered Armarius at a provider, nothing of this shows for that provider: Gmail is set up with a password as today, Outlook.com is said not possible as today. So the sessions can be merged before any registration exists, and a release changes only when an identifier is put in.

### What was read

Read on 2026-12-23 on Google's and Microsoft's own pages, signed in nowhere. A line marked **[thought]** was not read there: the session that builds on it reads the page first, as above.

**Google.**

- An application installed on a computer cannot keep a secret. It opens the system's browser (a window of its own is refused), listens on `http://127.0.0.1:<port>` for the user coming back, and uses PKCE. Its kind of client is "Desktop app". The "client secret" Google gives with it is "optional" in the exchange and in the renewal, and a refresh token is always given to such an application. ([OAuth 2.0 for Desktop Apps](https://developers.google.com/identity/protocols/oauth2/native-app))
- **Not over SMTP.** Signing in to Gmail's SMTP with a token asks for the scope `https://mail.google.com/`, the whole mailbox, which is "restricted"; Google writes that asking for it only to send breaks its rule of the smallest scope, and names `gmail.send` in its place. ([OAuth for IMAP, POP and SMTP](https://developers.google.com/workspace/gmail/imap/xoauth2-protocol), [Requesting minimum scopes](https://support.google.com/cloud/answer/13807380))
- `gmail.send` is "sensitive", not "restricted": Google reviews the application, without the security assessment the restricted scopes ask for. It is what `users.messages.send` takes; the message goes whole, as `message/rfc822`, to that method's upload address, in one request or in one that can be taken up again. ([scopes](https://developers.google.com/workspace/gmail/api/auth/scopes), [send](https://developers.google.com/workspace/gmail/api/reference/rest/v1/users.messages/send), [uploads](https://developers.google.com/workspace/gmail/api/guides/uploads))
- **The review** ([sensitive scope verification](https://developers.google.com/identity/protocols/oauth2/production-readiness/sensitive-scope-verification)): the application's name, logo, home page and privacy page, both pages on a domain shown to be one's own in Search Console; the home page says what the application does and links to the privacy page, which says how what comes from Google is used; a reason written for each scope; a video (on YouTube, unlisted) that shows the sign-in and the scope in use. "Up to 10 days."
- **Before the review has passed** ([unverified apps](https://support.google.com/cloud/answer/7454865), [app audience](https://support.google.com/cloud/answer/15549945)): in "Testing", only the accounts listed by hand sign in (100 at most, over the project's whole life) and their leave ends after 7 days; in production, a screen that warns "Google hasn't verified this app", and 100 new users at most.
- A leave ends when the user takes it back, after six months unused, and **when the user changes their password** (said of Gmail's scopes). ([Using OAuth 2.0](https://developers.google.com/identity/protocols/oauth2))
- **Read by M4, the same day:**
  - The largest message by the API is 35 MB, 36,700,160 bytes ([Google's own description of the interface](https://gmail.googleapis.com/$discovery/rest?version=v1), `maxSize`), and Gmail's help speaks of 25 MB of **attachments** ([size](https://support.google.com/mail/answer/6584)): a file of some 25 MB, not 18. What Google does with a file between the two is for hands to try.
  - The address signed in is the `email` of the `id_token`, given with the scope `email`; `prompt=select_account` has the user choose the account. ([OpenID Connect](https://developers.google.com/identity/openid-connect/openid-connect))
  - The user may untick the leave to send (in truth they have to tick it: the box comes unticked, as the maintainer saw on 2026-12-24): the scopes granted are in the answer, to be looked at. ([granular permissions](https://developers.google.com/identity/protocols/oauth2/resources/granular-permissions))
  - **Google names itself in its answer** (`iss`): it announces `authorization_response_iss_parameter_supported`. An answer without the name is not taken for its own. ([its configuration](https://accounts.google.com/.well-known/openid-configuration))
  - **Taken back, a leave ends for the whole project**, so on the user's other computers too. ([Using OAuth 2.0](https://developers.google.com/identity/protocols/oauth2))
  - What each status of a refusal means, and that a 200 is no promise that the message was delivered. ([errors](https://developers.google.com/workspace/gmail/api/guides/handle-errors))
- **Tried by the maintainer on 2026-12-24**, with a "Desktop app" client of their own project, in "Testing": the browser opens on Google's page, the account is chosen, the screen that warns of an application in test is passed, and **the exchange is refused: "client_secret is missing."** So Google's address does ask a "Desktop app" for its "client secret", whatever its page on such applications says ("optional"). Armarius says it since, at the exchange and at each renewal ("Changed while built", below). **Tried again the same day, with it: signed in**, the address shown with "Signed in with Google", and the message of "Try" received in the mailbox, among the ordinary messages. **On Google's page the box that gives the leave to send is not ticked**: the user has to tick it, or comes back with `mailSignInRefused`. The window says so under Google's button, before they go, and in that refusal (`mail.signInTick`, in the 17 languages).
- **[thought]** The words Gmail refuses the reader's or the sender's address with are on no page read: Armarius looks for "To header", "recipient" and "From header" in them, and any other refusal is `mailFailed` with Google's words.

**Microsoft.**

- **Over SMTP, as today.** Outlook.com takes a token there: the server MAIL.md already has (`smtp-mail.outlook.com`, 587, STARTTLS), the sign-in `XOAUTH2`, the scope `https://outlook.office.com/SMTP.Send`, with `offline_access` to renew it. Said "for both Microsoft 365 … and Outlook.com users". ([Authenticate an IMAP, POP or SMTP connection using OAuth](https://learn.microsoft.com/en-us/exchange/client-developer/legacy-protocols/how-to-authenticate-an-imap-pop-smtp-application-by-using-oauth))
- The same kind of sign-in as Google's: the system's browser, PKCE, no secret ("public clients … must not use secrets"). The address the user comes back to is `http://localhost` for an application that uses the system's browser, and its port is not compared. `127.0.0.1` would have to be typed in the registration's manifest, the portal's field refusing it; `[::1]` is not taken. **Armarius asks for `http://localhost`** (M4). ([authorization code flow](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-auth-code-flow), [redirect URIs](https://learn.microsoft.com/en-us/entra/identity-platform/reply-url))
- A registration is made in a Microsoft Entra tenant, which an Azure account has ("Create an account for free"). It says who may sign in: "Personal accounts only" is Outlook.com, Hotmail and Live. ([Register an application](https://learn.microsoft.com/en-us/entra/identity-platform/quickstart-register-app))
- **No review.** "Publisher verification" is for an organisation in Microsoft's partner programme. Without it, the users of **a work or school account** may be kept from saying yes to an application registered after November 2020. ([publisher verification](https://learn.microsoft.com/en-us/entra/identity-platform/publisher-verification-overview))
- A leave lasts 90 days for an application on a computer, and a password changed takes it back. ([refresh tokens](https://learn.microsoft.com/en-us/entra/identity-platform/refresh-tokens))
- **Read by M4, the same day:**
  - A new refresh token comes with each renewal, and the earlier one is not taken back. (the same page)
  - Its configuration for personal accounts ([consumers](https://login.microsoftonline.com/consumers/v2.0/.well-known/openid-configuration)) announces neither a name in the answer (`iss`) nor an address to take a leave back at: only the user can, on their account's page. A name given is checked all the same.
  - The `email` of the `id_token` "isn't guaranteed to be correct": Armarius takes it, else `preferred_username`. ([claims](https://learn.microsoft.com/en-us/entra/identity-platform/id-token-claims-reference))
  - Outlook.com's files attached: 25 MB. ([limits](https://support.microsoft.com/en-us/office/sending-limits-in-outlook-com-279ee200-594c-40f0-9ec8-bb6af7735c2e)) Its server announces its own limit, which is what Armarius goes by.
- **[thought]** That the 90 days hold for a personal account. What a personal account is shown for an application whose publisher is not verified. A free Azure account asks for a bank card.

**The buttons, as their owners ask.** Read on 2026-12-23 by session M5. They are drawn by [`SignInButton.tsx`](../src/components/SignInButton.tsx), the same in every theme but for light and dark.

- **Google** ([Sign in with Google branding guidelines](https://developers.google.com/identity/branding-guidelines)): following them is part of the review. The words are "Sign in with Google", "Sign up with…" or "Continue with…", and may be put in the window's language; "Google" alone may not stand for them. Light: ground `#FFFFFF`, edge `#747775`, words `#1F1F1F`; dark: `#131314`, `#8E918F`, `#E3E3E3`; the edge 1 px, inside. 40 px high, corners of 4, 12 px at each end and 10 between the "G" and the words, the "G" 20 px in its own colours, never in one colour nor stretched. The button is at least as prominent as another provider's beside it. Leave is asked for when the user comes to what needs it, which the button does.
- **Google's typeface** is Google Sans Medium, 14/20. Armarius does not carry it: the button takes it where the computer has it, then Roboto, then Arial, as the code Google's own page writes does.
- **Two drawings of the "G" on that one page.** The text asks for "the standard color gradient super G logo" and says an outdated one may not be used; the button that the same page generates ("featuring the current button design") has the "G" in four flat colours. The window has the generated one, as it is. The gradient one is in the archive the page offers (`signin-assets.zip`), which was not downloaded.
- **Read again on 2026-12-24.** The text is as it was: the "G" "must be the standard color version (the standard color gradient super G logo)", and an outdated one is not to be used. But the buttons the page shows as its own "pre-approved" ones, which it says the archive holds (`branding_guideline_sample_…_sl.svg`, in light, dark and neutral), bear the "G" in four flat colours (`#4285F4`, `#34A853`, `#FBBC04`, `#E94235`), with no gradient in them. So every drawing Google hands out on that page is flat: the generated button and the pre-approved ones. The archive itself was still not downloaded.
- **Microsoft** ([Sign in with Microsoft, branding guidelines](https://learn.microsoft.com/en-us/entra/identity-platform/howto-add-branding-in-apps), dated 2023-12-15): the logo, not altered, and "Sign in with Microsoft" ("Sign in" where there is no room), in the words Microsoft's own products use in each language. Light: ground `#FFFFFF`, edge `#8C8C8C`, words `#5E5E5E`; dark: `#2F2F2F` and `#FFFFFF`. 41 px high, 12 px at each end and between, Segoe UI 15 px at 600. The user can sign out and take another account; "Azure" is not named to them.
- **[thought]** The words "Sign in with Microsoft" in the 17 languages are Armarius's own: Microsoft's search of its products' words was not looked through.

**In Armarius**, read in the code on 2026-12-23 (`main` at `c6c09c6`).

- **Such a sign-in is written already, for Hardcover** ([`hardcover_auth.rs`](../src-tauri/src/hardcover_auth.rs)): the browser opened, a listener on `127.0.0.1` at a port the system chooses, PKCE, the exchange, the renewal, the taking back, the session kept with the keys (`hardcover-session`), an identifier in the source that a variable replaces for a trial (`ARMARIUS_HARDCOVER_CLIENT_ID`), and tests that stand in for Hardcover (`Endpoints`). It refuses an answer that does not name who issued it (`iss`, RFC 9207): so does Google's now, not Microsoft's, which does not say that it sends one. (Since M4 all this is in [`oauth.rs`](../src-tauri/src/oauth.rs), for the three.)
- The crate that speaks SMTP has the sign-in by token (`lettre` 0.11.26, `Mechanism::Xoauth2`); the carrier signs in with `PLAIN` and `LOGIN` alone (`mail.rs`, `WAYS`).
- The message is made whole before it leaves (`compose`, in `mail.rs`): the same bytes can go to Gmail's upload address.
- What is asked of a service goes through `net.rs`, which `ARMARIUS_SOURCES_AT` turns to a stand-in on the computer.
- Nothing is given to the program when it is built (no `option_env!`): Hardcover's identifier is a constant in the source.

### Decisions on the sign-in

Taken by the main session on 2026-12-23. Those that are the maintainer's are under "To be said by the maintainer", each with what is done until they have answered.

1. **One account still.** Signing in is a way to set it up, not a second account: `MailAccount` says how it signs in. Signing in takes the place of the account there was, and its password is removed; a password typed later removes the leave.
2. **Google: Gmail's own API, with `gmail.send`**, and `openid email` to know the address. Never SMTP with `https://mail.google.com/`: Armarius asks for no leave to read a mailbox.
3. **Microsoft: the carrier that exists, signed in with `XOAUTH2`**, for personal accounts alone (`consumers`: Outlook.com, Hotmail, Live, MSN). A work or school account is "Another provider" as today, with a password where its organisation allows one.
4. **The sign-in written for Hardcover serves the three.** It is lifted into a module of its own; Hardcover's sign-in behaves as before and its tests pass as they are. The issuer's name is checked for a provider that sends one.
5. **The identifiers are constants in the source, empty until the maintainer has registered Armarius**, as Hardcover's was. A variable gives one for a trial (`ARMARIUS_GOOGLE_CLIENT_ID`, `ARMARIUS_MICROSOFT_CLIENT_ID`). Without an identifier the sign-in is not offered at that provider. No secret is written in the source. Google's "client secret", which its exchange asks for (tried on 2026-12-24), is none: it is a constant beside the identifier, on the maintainer's word of that day ("To be said by the maintainer", 3), and `ARMARIUS_GOOGLE_CLIENT_SECRET` gives another for a trial.
6. **The address is the one the provider says.** The user types none. Another address of the same mailbox (an alias) is not offered.
7. **The leave is kept as Hardcover's session is** (the secure store, a new name; the file where the system has no store), renewed before a sending when it has little time left, and saved again each time it is renewed. When the provider no longer takes it, nothing is sent: one code says so, and the window leads back to the sign-in.
8. **The sending does not change**: the same commands, the same events, the same report. What Gmail's API answers is told with the codes that exist (too large, the reader's address refused, not known whether it left).
9. **No real sign-in in a trial.** No session has an account at Google or at Microsoft, and none makes one. Both are stood in for on the computer, and no browser is opened by a test or a run.
10. **Each button is drawn as its provider asks** (Google's rules for its mark are part of its review): read by M5 before it draws.

### What the sign-in adds to the contract

M4 (the Rust) and M5 (the window) are written at the same time against this, as M1 and M2 were. M4 is right where the two differ, and writes the change under "Changed while built".

```
MailAccount gains     signIn: "google" | "microsoft" | null     (null: a password, as today)
PublicSettings gains  hasMailSession: boolean,  mailSignIns: ("google" | "microsoft")[]
```

`mailSignIns`: the providers this build can sign in at, those it has an identifier for. Empty, the window shows nothing new.

- `mail_sign_in(provider, done, failed) -> PublicSettings | null`, as `hardcover_sign_in` does: opens the browser, waits ten minutes at most for the user to come back, then saves the account (the address the provider says, that provider's server, `signIn`) and the leave. `null` when it was stopped. `done` and `failed` are the sentences the browser's tab shows, in the user's language.
- The event `mail-sign-in`, with the address opened: the window shows it, for a browser that did not open.
- `cancel_mail_sign_in()`.
- `set_mail_account(null, null)` signs out as well: the leave is removed, and taken back at the provider where that can be done.
- `check_mail_account`, `mail_plans`, `mail_send` and `cancel_mail_send` are as they are.

| Code | When |
|---|---|
| `mailSignInUnavailable` | this build has no identifier for that provider |
| `mailSignInRefused` | the user said no on the provider's page, or left out the leave to send |
| `mailSignInTimeout` | nobody came back within the ten minutes |
| `mailSignInLost` | the provider no longer takes the leave (taken back, too old, the password changed). It stops `mail_send` whole, as `mailNoPassword` does |
| `mailSignInFailed` | anything else at the sign-in; `detail` is the provider's own words |

**What the contract leaves unsaid, and what the window does** (M5; all of it settled since, "Joined", below):

- **`hasMailSession` once the leave is lost.** Nothing says that the Rust turns it to false after `mailSignInLost`. The window does so by itself, and shows the sign-in again; but the next settings the Rust gives, for whatever setting, are taken as they come. The Rust should say false from then on, and at the next opening.
- **An account signed in, in a build with no identifier for it**: `check_mail_account` and `mail_send` are taken to answer `mailSignInUnavailable`, said as a fault of the account.
- **The detail of `mailSignInFailed`** is shown between brackets, so it should not be empty, a network that fails included.
- **A second `mail_sign_in` while one waits**: the window never asks. Hardcover's gives way to the later one.
- **`null`, or an error, leaves the account there was**, its password included: the window shows it as it was.
- **The address typed in the form is not given to the sign-in** (it has no place in the command): the user who typed one and has several accounts chooses again on the provider's page.
- **Signing out with no network**: the window expects the account to be removed all the same, and says nothing of the provider not told.

**In a trial.** With `ARMARIUS_SOURCES_AT` set, what is asked of Google and of Microsoft (the sign-in's page, the exchange, Gmail's upload) goes to the stand-in as every other service does, and **no browser is opened**: the address is given by the event alone, for the test or the run to follow by itself. Microsoft's sending is tried in the Rust's tests, on their own server offering `XOAUTH2`: `ARMARIUS_MAIL_AT` has no sign-in.

### Changed while built (the sign-in)

By M4, on 2026-12-23. The commands, the event and the codes are as written above; what follows is what the window (M5) and the joining (M6) have to know besides.

- **`hasMailSession` is false once the provider no longer takes the leave** (on every path since M6: "Joined"), the account staying with its `signIn`: `signIn` set and `hasMailSession` false is "sign in again". `signIn` is `null`, not missing, for an account with a password.
- **`signIn` given to `set_mail_account` is not looked at**: an account saved that way is one with a password, and the leave there was is removed and taken back.
- **`mailSignInLost` stops `mail_send` whole as long as no book has left.** Once one has, the report comes, with the code in `failed` for that book and for each one left. It is also what an account signed in to whose leave is missing says, in place of `mailNoPassword`.
- **The provider out of reach**: `mailSignInFailed` at the sign-in; at a renewal before a sending, `mailUnreachable` (the leave is kept, and the token used while it lasts).
- **`mailTooLarge` through Gmail** is said before anything is sent, for a message over 35 MB; `detail` is the largest file, some 25 MB, as for a server that announces its limit.
- **Stop, once Gmail has the whole message**, is heard within a second, and the book is `mailUnsure`; the 45 seconds an SMTP server is first given do not apply.
- **`mailFailed` at Microsoft** also says a server that offers no `XOAUTH2`.
- **Signing in again** at the same address does not take the earlier leave back: Google would end the new one with it. At another address, or at another provider, the earlier one is taken back.
- **Signing out on one computer signs out of Google on the user's others** (what Google takes back is the whole project's): they are told `mailSignInLost`.
- **The leave may be long**: Windows' store takes 1,280 letters a key. A longer one is kept there in several keys (`mail-session`, `mail-session-1`…), never in the settings file.
- **Google's "client secret"** (2026-12-24, after the maintainer's first trial: "client_secret is missing."). It is said with the identifier whenever Google is asked for a token, at the exchange and at each renewal; taking a leave back needs none. It is a constant in the source (`GOOGLE_CLIENT_SECRET`, in `mail/sign_in.rs`), that of the client the maintainer made on 2026-12-24, and `ARMARIUS_GOOGLE_CLIENT_SECRET` gives another, with another identifier, for a trial. **An identifier without it is no registration**: Google is then not among `mailSignIns`, a sign-in there is `mailSignInUnavailable`, and so is the renewal of a leave already held, which is kept and not ended. Microsoft and Hardcover are asked as before, without such a word.

What the window found unsaid ("What the contract leaves unsaid", above), as the Rust has it:

- **A leave lost**: `hasMailSession` is false from then on, in every settings given and at the next opening: it is written down as ended.
- **No identifier for the account's provider**: `mailSignInUnavailable`, but only once the leave has to be renewed. Until then, an hour at most, the token kept still sends.
- **The detail of `mailSignInFailed`** is never empty, with a network that fails either.
- **A second `mail_sign_in`** takes the place of the first, which gives `null`, as Hardcover's.
- **`null`, or an error of the sign-in**, leaves the account there was, its password with it.
- **The address typed** is not given to the provider: its page asks which account, each time.
- **Signing out with no network** removes the account and the leave first, and says nothing of a provider not told. The command only answers once the provider has, or could not be reached: **30 seconds at worst**, which the window may have to show.

For a stand-in (the runs' is `scripts/mail-providers-stand-in.mjs`), under `ARMARIUS_SOURCES_AT=http://127.0.0.1:<port>`:

- the event gives the stand-in's own address, `http://127.0.0.1:<port>/accounts.google.com/o/oauth2/v2/auth?…` (or `/login.microsoftonline.com/consumers/oauth2/v2.0/authorize?…`), to be followed to the `redirect_uri` with `code`, `state` and, for Google, `iss=https://accounts.google.com`;
- the exchange (`/oauth2.googleapis.com/token`, `/login.microsoftonline.com/consumers/oauth2/v2.0/token`) answers `access_token`, `refresh_token`, `expires_in`, an `id_token` with `email`, and `scope`, which must hold the leave to send when it is there; Google's taking back is `/oauth2.googleapis.com/revoke`;
- **Gmail's upload is in two requests**: a POST without a body to `/gmail.googleapis.com/upload/gmail/v1/users/me/messages/send?uploadType=resumable`, answered with a `Location` of `https://gmail.googleapis.com/…` (the real address, which is turned to the stand-in), then a PUT of the message there;
- an identifier is needed for the button: `ARMARIUS_GOOGLE_CLIENT_ID` with any word;
- with `ARMARIUS_MAIL_AT` as well, Gmail's messages still go to the upload; with it alone, to that mail server. Microsoft's go to `ARMARIUS_MAIL_AT`, without the token; under `ARMARIUS_SOURCES_AT` alone nothing is sent (`mailUnreachable`).

The tests' own stand-in, of both providers, is in `src-tauri/src/mail/tests/signed_in.rs`.

### Joined

By M6, on 2026-12-23. The window's types were put beside the Rust's, field by field: `MailAccount`, `PublicSettings`, the three commands, the event and the five codes are the same on both sides. Of the seven points M5 found unsaid, these did not fit:

- **A leave lost was not always written down as lost.** The Rust did so when a renewal was refused, and not when a token just renewed was refused in its turn (by Gmail, or by Microsoft's mail server): the window was told `mailSignInLost`, showed the sign-in, and the next setting changed brought "signed in" back. Every `mailSignInLost` now ends the leave for good (`Leave::refused`), and a test on each side holds it.
- **Signing out may take 30 seconds** where the provider cannot be reached, and the window showed nothing. It says "Signing out…" for as long as it lasts, Settings left and opened again included, and it is asked once.
- **An account whose leave is over, in a build that cannot sign in there any more**, showed the form for a password under a sentence that said a permission was kept. The sentence is the password's.
- **The stand-ins** of the window's tests and of `pnpm dev` kept an account signed in after its leave was lost, and kept a `signIn` given with a password. They answer as the Rust does.

The four other points (no identifier, the detail never empty, a second sign-in, `null` or an error changing nothing) and the address typed fitted as they were: the window says each as the Rust gives it.

### A Microsoft account whose address is elsewhere

Found on 2026-12-24, by the maintainer's first real sign-in. A Microsoft account can have any address as its name, one of Gmail's for instance. Signed in to, it is an account like another for Armarius: the `id_token` names that address, and Microsoft's mail server takes the leave and the message.

- **What was seen.** "Try" said the message had left. It arrived in the account's own mailbox, at Gmail, **among the junk**, shown as from the address "via outlook.com": the sender written on it is the account's address, not one Microsoft made, and it left from servers that address's house did not allow to send for it.
- **What it means for a reader.** The address to approve at Amazon is the account's own, as for any account. Whether Amazon takes such a message, holds it back or asks the sender to confirm was not tried.
- **What Armarius does.** It does not refuse the account: an address on one's own domain may be Microsoft's to send for, and Armarius cannot know. Under an account signed in to at Microsoft whose address is not one of Microsoft's (`outlook.*`, `hotmail.*`, `live.*`, `msn.com`: the list of `src/mailProviders.ts`), the window says that messages may arrive among the junk or not at all, and that an account with an address at Outlook.com, or this address set up at its own provider, does not have the problem. "Try" no longer says "It works" there: it says the message left through Microsoft's servers, and to look among the junk.
- **Where.** In the window alone (`sentThroughMicrosoft`): the Rust and the contract are as they were. Nothing is said at Google, whose accounts on one's own domain are its own to send for.
- **In the preview**: `?mailsignin=elsewhere` in the address of `pnpm dev`.

Not tried: a book sent from such an account to a real Kindle; the two sentences by a speaker of each of the 17 languages; an account on one's own domain.

### The registrations, which only the maintainer can make

No session makes an account, nor agrees to a provider's terms. These steps wait for no session and no session waits for them: they can be started the day this is read.

**At Microsoft** (no review, so the first that can work):

1. An Azure account. In it, "App registrations › New registration": the name Armarius, "Personal accounts only".
2. "Authentication": the platform "Mobile and desktop applications", and `http://localhost` as the address the user comes back to (typed in the portal's own field; the port is not compared).
3. The "Application (client) ID" it gives: tried with `ARMARIUS_MICROSOFT_CLIENT_ID`, then put in the source by a pull request of one line.

**Done on 2026-12-24.** The maintainer registered Armarius and tried the identifier with the variable, on Windows, in a build of `main` (`d394c11`): the button was there, the browser opened on Microsoft's page, a personal account was chosen, Microsoft wrote to that account that Armarius was connected to it, Settings said "Signed in with Microsoft", and "Try" said the message had left. The identifier is in `MICROSOFT_CLIENT_ID` since: a build of `main` offers "Sign in with Microsoft" without a variable. It is the first time Microsoft's own mail server was given the leave, and it took it.

The account tried has its address at another provider, and the message arrived among the junk: "A Microsoft account whose address is elsewhere", above, says why and what Armarius says of it. An account whose address is at Outlook.com, a book sent, and a real Kindle are still to be tried ("What only hands can do", 6).

**At Google**:

1. On the website first: the home page says what Armarius does and links to a privacy page on `armarius.app`, which says what is done with what comes from Google (the address, shown and written on the message; the leave to send, kept on the user's computer; nothing sent to us). Those lines are drafted below ("For the website"); the page is in `armarius-site`.
2. A Google Cloud project, the Gmail API turned on in it.
3. "Branding": the name, the logo, an address for support, the home page and the privacy page; `armarius.app` shown to be the maintainer's in Search Console. **Done on 2026-12-27**, told by the maintainer: Google refused a first asking of the review for want of it ("The website of your homepage URL 'https://armarius.app' is not registered to you"), and took the next one.
4. "Data access": `gmail.send`, `openid`, `email`. "Clients": one "Desktop app" (it asks for no address to come back to). Google shows its "client secret" once, when the client is made: the file it offers then (JSON) is to be kept. **Done on 2026-12-24**: the client is made, and its "client secret" is in the source.
5. "Audience": external, in "Testing", with the maintainer's and the testers' addresses listed. Tried with `ARMARIUS_GOOGLE_CLIENT_ID`; a leave ends after 7 days there.
   The "G" the button bears is chosen: the flat one ("To be said by the maintainer", 6).
6. Once the trial is good: production, and the review asked, with the reason for `gmail.send` and the video ("For Google's review", below). **Asked on 2026-12-27**: the console answers "Your app's data access is under review." This is told by the maintainer; no session has seen Google's console. **Passed on 2026-12-31** ("Google's review has passed", below).
7. The identifier put in the source. **Done on 2026-12-25**, before the review has passed, on the maintainer's word ("To be said by the maintainer", 2): every build made from `main` since offers the sign-in at Google.

### To be said by the maintainer

1. **Whose accounts hold the two registrations**, and the name shown to the user (Armarius). Until then nothing is registered; all of it is built, and nothing shows.
2. **Google, before its review has passed**: in the release with the warning screen and 100 users at most, or only once reviewed. **Said on 2026-12-25: the identifier is in the source now**, so that the button shows as Microsoft's does, in the builds the maintainer tries. While the project is in "Testing", only the addresses listed there can sign in, and a leave ends after 7 days: anyone else who presses the button is refused on Google's page. **Not said yet: whether a published version goes out so.** A release made before the review has passed would show that button to everyone: it is to be decided before 1.0 (the review passed, or the project in production with the warning screen, or the identifier taken out of the release). Since the review was asked on 2026-12-27, what "Audience" says now ("Testing" or "In production") was not read by a session: it is to be read in the console before a release. **Settled on 2026-12-31**: the review has passed and "Audience" says "In production"; a release can offer the sign-in to everyone.
3. **Google's "client secret": where a release has it from.** Google's address asks for one (tried on 2026-12-24: "client_secret is missing."). Google does not hold it for a secret in an application installed, but it reads as one to whoever opens the source and to the tools that look for secrets there. A release that signs in at Google has to carry it: written in the source beside the identifier, or given when the release is built, which nothing is today. **Said on 2026-12-24: in the source**, there being no other way in the end. Google's own page has it embedded there ("In this context, the client secret is obviously not treated as a secret", [Using OAuth 2.0](https://developers.google.com/identity/protocols/oauth2)). A tool that looks for secrets, GitHub's own first, may stop the push that brings it or report it: it is to be answered that this one is public by its nature. Should it ever have to be changed, Google's page of the client makes another, and the releases that carry the old one sign in no more once it is removed there.
4. **Work and school accounts at Microsoft**: left out (decision 3).
5. **Version 1.0**: as for the mail account, whether it holds this is the maintainer's. Since 2026-12-25 both identifiers are in the source: a release made from `main` offers both sign-ins (for Google's before its review, see 2).
6. **Which "G" Google's button bears.** Google's page contradicts itself: its text asks for the "G" in a gradient and refuses an outdated one, and the button it generates on the same page has the flat one. M5 took the flat one, and M6 changed nothing. **Said on 2026-12-24, the maintainer leaving the choice to the session: the flat one stays**, as Google's own generated button has it. The page was read again that day: the buttons it shows as "pre-approved" are flat too, so nothing Google hands out there has the gradient, and a "G" drawn here after a picture would be one's own icon, which the same page refuses. Should the review ask for the gradient, it is to be taken from Google's archive as it is, and `SignInButton.tsx` is the one place to change.
7. **Whether Google's review is worth asking.** Its list of the uses allowed for Gmail's scopes (read by M6, "For Google's review") names mail programs and applications that make mailing handier, not one that sends a file to an e-reader. It may be refused. Microsoft asks for no review, and Gmail keeps its password. Until said: the maintainer asks once the trial is good, and nothing is lost by a refusal. **Asked on 2026-12-27**; Google's answer is awaited, by mail. What came on 2026-12-28 is its checklist, to be answered before the review goes on ("Google's checklist", below). **It passed on 2026-12-31.**

### For the website

Drafted by M6, to be put in `armarius-site` **before** the review is asked. Read on 2026-12-23: Google wants the [home page](https://support.google.com/cloud/answer/13807376) to describe the application, to say why it asks for the user's data, and to link to a [privacy page](https://support.google.com/cloud/answer/13806988) that is not the home page, on the same domain, saying what is accessed, how it is used, with whom it is shared, how it is protected, how long it is kept and how it is deleted.

**What does not hold today.** The site has a legal notice, whose words on the application ("needs no account and passes nothing about you or your books to its publisher") stay true; its link "How the application uses the network" leads to the README, which is on another domain. So a page of its own is needed, `/privacy/` and `/fr/confidentialite/`, linked from the foot of every page. The home page's "No account" stays true of Armarius, and the line on sending should say whose account is used.

**The privacy page**, in English (the French says the same). It is only true in a version that has the identifiers: it goes on the site with the review, not before.

**Written on 2026-12-24**, at the maintainer's word, ahead of the registrations: `privacy/en.json` and `privacy/fr.json` in `armarius-site`, built into `/privacy/` and `/fr/confidentialite/`, linked from the foot of every page in place of the link to the README. They are the lines below, with four changes. A first part says what Armarius sends at all and links to the README's list. Microsoft's leave is named (`SMTP.Send`), and it is said that a sign-out cannot tell Microsoft, as the README has it. A part on the website itself points to the legal notice. And a note says that version 0.9.3 has neither the sending by mail nor the sign-ins, so that the page is true before the version that brings them: **to be taken away when that version is out**. **Reworded on 2026-12-29**, after Google's checklist: the page no longer speaks of "a coming version", and the note says that this is part of Armarius 1.0 ("Google's checklist", below). The home page's line was written the same day, as something to come ("The home page", below). Not written yet: the guide's, which speaks of a version nobody has.

> **Armarius and your Google or Microsoft account**
>
> Armarius is an application for your computer. It has no server: what it knows stays on your computer, and its publisher receives none of it.
>
> You can let Armarius send books to your e-reader from your own mail account. If you choose "Sign in with Google" or "Sign in with Microsoft" for this:
>
> **What Armarius accesses.** Your e-mail address, and the permission to send messages from it. With Google, that is `gmail.send`, `openid` and `email`: Armarius cannot read, list, change or delete your messages, nor see your contacts. Your password is typed on Google's or Microsoft's own page; Armarius never sees it.
>
> **How it is used.** Only to send a book you chose to the address you gave your e-reader, when you ask for it, and a short message to yourself when you press "Try it". Your address is shown in Armarius's settings and written on those messages as their sender. It is used for nothing else: no advertising, no profile, no training of any artificial intelligence.
>
> **Who it is shared with.** Nobody. The messages go from your computer to Google or Microsoft, which carry them to the address you gave (Amazon, for a Kindle). Neither your address, nor the permission, nor the messages pass through us, and no person here can read them.
>
> **How it is kept and protected.** On your computer alone. The permission is kept in your system's secure store (Windows Credential Manager, macOS Keychain, the keyring on Linux), which encrypts it; on a system that has none, it is kept in Armarius's settings file, which is not encrypted, and Armarius says so on screen. Everything is sent over encrypted connections.
>
> **How long, and how to delete it.** Until you press "Sign out" in Settings › E-readers: your address and the permission are then removed from your computer, and Google is told that the permission has ended. You can also end it at any time [among your linked apps at Google](https://myaccount.google.com/linkedapps), or on your Microsoft account's page. There is nothing to delete on our side, since we hold nothing.
>
> The use of information received from Google Workspace scopes will adhere to the [Google User Data Policy](https://developers.google.com/terms/api-services-user-data-policy), including the Limited Use requirements.
>
> If this changes, this page will say so, with the date, and Armarius will ask you again.
>
> Questions: contact@armarius.app.

(The sentence on Limited Use is the one [Google's policy](https://developers.google.com/workspace/workspace-api-user-data-developer-policy) gives as its example: it is to be left as it is.)

**The home page** has to say what it says of the library, and besides the line below. **Written ahead on 2026-12-24** in `armarius-site` (`f5Text`, the card "Your e-reader in step", in English and in French), shorter and as something to come, so that it is true before the version that sends by mail: "**Coming next:** books sent by mail to a Kindle or a PocketBook from your own Gmail or Outlook.com account, with permission to send only, never to read your messages. Privacy", the last word leading to the privacy page. The review can then be asked before that version is out. **When it is out**: "Coming next:" taken away and the line said as done, as below, with the note of the privacy page. The site changes for its readers only when it is next sent to its host. **Read on the site on 2026-12-27**, before the review was asked: the English home page says "Send a book to your Kindle or your PocketBook from Armarius, with no cable, from your own Gmail or Outlook."; neither "Coming next:" nor the words on the permission to send are on it; its foot links to the privacy page, which is online with its part on Google and Microsoft.

> **Send a book to your e-reader, with or without its cable.** Armarius can send books by mail to a Kindle or a PocketBook, from your own mail account. Sign in with Google or Microsoft, or use a password: Armarius asks only for the permission to send, never to read your messages. ([Privacy](https://armarius.app/privacy/))

**The guide** needs a line on how a user ends the leave and removes their address: Google's policy asks for help that says so. It is the third paragraph from the end, above. It should also say to tick the box on Google's page, which comes unticked.

### For Google's review

Read by M6 on 2026-12-23: [what is to be sent](https://developers.google.com/identity/protocols/oauth2/production-readiness/sensitive-scope-verification), [the video](https://support.google.com/cloud/answer/13804565), [the policy on Gmail's scopes](https://developers.google.com/workspace/workspace-api-user-data-developer-policy). Google wants a reason for each sensitive scope, with why a narrower one is not enough, and a video on YouTube, "Unlisted".

**The risk.** The policy lists the uses allowed for Gmail's scopes: mail programs; backing mail up; what "enhances the email experience for productivity purposes", delayed sending or mail merge for instance; reports drawn from messages. Armarius is none of them to the letter; it is nearest to the third, and the reason below says so. The uses refused (exporting mail, storing other things in Gmail, sending in bulk what nobody asked for) are not Armarius's.

**The reason for `gmail.send`**, to be given as it is:

> Armarius is a free, open-source library for e-books that runs on the user's own computer. Many e-readers, Amazon's Kindle first, receive books by e-mail: the user sends the file from their own address to the address of their reader. Armarius does this for them. The user picks a book, chooses "Send by mail to my Kindle", and Armarius sends one message from their Gmail address, with that book attached, to the address they typed for their reader.
>
> Armarius uses https://www.googleapis.com/auth/gmail.send only for this: to send a message the user has just asked for, to a reader of their own, and one short message to themselves when they press "Try it". It sends nothing by itself and nothing in bulk.
>
> No narrower scope allows a message with an attachment to be sent. We do not use https://mail.google.com/, which SMTP would need, because it would let Armarius read the mailbox, and Armarius does not need to. The scopes openid and email give the address the messages leave from, which is shown to the user in the settings.
>
> Armarius has no server. The token stays on the user's computer, in the system's secure store, and the messages go directly from that computer to Gmail. Its source code is public: https://github.com/Maxciev/armarius.

**The video, step by step.** The application and Google's page in English; what each step shows written on the picture, or said. No real customer's address: an account made for this by the maintainer, and their own Kindle.

**Before recording** (made ready on 2026-12-24; recorded on 2026-12-27, "The video as recorded" below):

- **An Armarius that has the button, on a library that has a book**: built from `main`, started with `ARMARIUS_GOOGLE_CLIENT_ID` (the identifier of the client sent for review, since it is the one the address bar has to show), and without `ARMARIUS_DATA_DIR`, so that it opens the usual library. Its language set to English (Settings › Language and opening).
- **The account**: one listed among the testers in "Audience", signed out of Armarius before the recording starts, so that the sign-in is seen whole. Google's pages in English: the account's own language, or the choice at the foot of the consent page.
- **The Kindle**: its address typed in Settings › E-readers, and the account's address approved at Amazon ("Personal Document Settings"), tried once before, so that the book does arrive while it is recorded.
- **The website sent to its host** with the home page's line and the privacy page: step 1 shows them.
- **Nothing else on the screen**: no other tab, no bookmark bar, no notification; the browser's window wide enough for the address bar to be read.
- One recording of the whole screen, the browser and Armarius side by side or one after the other; some three minutes. The Kindle itself is a photograph or a few seconds filmed, put at the end of step 8.

1. The website's home page, then its privacy page: the name Armarius and the same logo as on Google's page.
2. Armarius opened on its library: "This is Armarius, an e-book library for the computer."
3. Settings › E-readers. The Kindle's address, already typed. Under "By mail", the button "Sign in with Google" and the sentence under it, which says that Armarius is given permission to send and not to read: stay on it long enough to be read.
4. The button pressed. The browser opens: **its address bar whole, so that `client_id=…` can be read**. (It is long: widen the window, or put the pointer in the bar and move along it.)
5. The account chosen, then the consent page, **its language set to English at the foot of the page**, showing the name Armarius and the permission "Send email on your behalf". Stay on it. **Tick its box**, which comes unticked, so that it is seen ticked. Then say yes.
6. The tab that says one can go back to Armarius; Armarius, with the address signed in and "Signed in with Google".
7. "Try it", then Gmail in the browser with the short message received.
8. The library: a book, the menu of its cover, "Send by mail to Kindle"; what Armarius says once it has left. Then Gmail's "Sent" with the message and its attachment, and the book on the Kindle.
9. Settings › E-readers, "Sign out": the address gone. Then Google's page of linked apps, where Armarius no longer is.

**The words for each step**, to write on the picture or to say, in English:

1. "Armarius is a free, open-source e-book library for the computer. This is its website, armarius.app, and its privacy policy."
2. "This is Armarius, opened on a library of e-books."
3. "Armarius can send a book to a Kindle by e-mail, from the user's own Gmail account. It asks for permission to send, and not to read."
4. "The user presses 'Sign in with Google'. The system's browser opens on Google's own page. The client ID is in the address."
5. "The consent page. Armarius asks for one Gmail permission: 'Send email on your behalf' (gmail.send). The user ticks it and continues."
6. "Back in Armarius: the account is signed in. Armarius never saw the password."
7. "'Try it' sends one short message from the user's address to itself. Here it is in Gmail."
8. "The user sends a book to their Kindle. Armarius sends one message, with the book attached, to the Kindle's address. Here it is in 'Sent', and here is the book on the Kindle."
9. "'Sign out' removes the address and the permission from the computer and tells Google. Armarius is no longer among the linked apps."

**The video as recorded (2026-12-27).** The maintainer played the nine steps by hand, once, on the build of `main` at `c5e540d` opened on their own library, Armarius in English, the browser a guest window of Chrome. A session recorded the whole screen meanwhile (ffmpeg), then cut it: 2 minutes 23, 2,560 by 1,440, a title first, the words of each step written under the picture. No session can sign in at Google: its page refuses the browser of the Claude application, and a session may look at Chrome but not click in it.

What differs from the steps above:

- **The account and the Kindle**: the account is the maintainer's own, listed among the testers; the Kindle is not the maintainer's own but another person's, who had received a book from Armarius the same day; its address shows in step 3.
- **Google's sign-in is cut** (the address, the password, the second step on a telephone; the page came in French). The words of step 5 say so: "After the user has signed in to Google (cut here), the consent page. Armarius asks for one Gmail permission: 'Send email on your behalf' (gmail.send). The user ticks it and continues." The two pages Google shows before the consent page, "Google hasn't verified this app" and "Sign in to Armarius", are left in.
- **Step 7**: Gmail's list of messages is cut; the message is shown open.
- **Step 8**: "Sent" is a still picture, taken by the maintainer after the recording, with the message and its attachment; the Kindle itself is not shown, Google asking for no picture of it. Its words: "The user sends a book to a Kindle. Armarius sends one message, with the book attached, to the Kindle's address. Here it is in 'Sent' in Gmail."
- **Step 9**: the list of the account's linked apps is cut; what is shown is the search for "armarius" among them, and "No results found".

The take, the video and the script that cuts it (`montage.ps1`: the cuts, the frame, the words) are in `D:\Armarius\work\google-video\` on the maintainer's computer, in no repository. The video's address on YouTube is in Google's form and is not written here: the video shows two mail addresses.

**Checked**: the video looked at picture by picture at each cut; `client_id=…` read in the address bar at the size of the video; the consent page in English, its box seen unticked then ticked. **Not seen by a session**: the page on YouTube, Google's form, the book on the Kindle.

**On YouTube**: visibility "Unlisted" (not "Private": Google could not open it). Title: "Armarius: Sign in with Google and the gmail.send scope (OAuth verification)". Description: "How Armarius (https://armarius.app), a free and open-source e-book library for the computer, uses the scope https://www.googleapis.com/auth/gmail.send: to send a book the user chose to their own e-reader, by e-mail, from their own Gmail account. Source code: https://github.com/Maxciev/armarius".

**In Google's form** ("Data access", then the "Verification Center"): the reason for `gmail.send` above, as it is, and the video's address. **Seen by the maintainer on 2026-12-27**: the form takes 1,000 characters at most, the video's address among them. The reason above is longer; the one written for the form that day has 949 characters with the address:

> Armarius is a free, open-source e-book library that runs on the user's own computer. Many e-readers, Amazon's Kindle first, receive books by e-mail. The user picks a book and chooses "Send by mail to Kindle": Armarius sends one message from their Gmail address, with that book attached, to the address they typed for their reader.
>
> gmail.send is used only for this: a message the user has just asked for, and one short message to themselves when they press "Try it". Nothing is sent by itself or in bulk.
>
> No narrower scope can send a message with an attachment. We do not use https://mail.google.com/ (needed for SMTP): it would let Armarius read the mailbox. openid and email give the sending address, shown in the settings.
>
> Armarius has no server: the token stays in the system's secure store on the user's computer, and messages go directly from it to Gmail. Source: https://github.com/Maxciev/armarius
>
> Demo video: (the video's address)

What Google refuses a video for: a link that does not open, another application than the one sent for review, no consent page, the use of the scope not shown.

**To look at before asking**: the policy also wants the privacy page easy to find in the application itself. Settings links to it since 2026-12-24 (`src/components/Privacy.tsx`): in About, under the guide, with its address written, and at the end of the sentence under the sign-in's buttons. A French window opens the French page, any other the English one, as for the guide.

### Google's checklist (2026-12-28)

On 2026-12-28 at 21:58 Google wrote to the maintainer, with `contact@armarius.app` in copy: "[Action Needed] Your Google APIs Verification Request", signed "The Third Party Data Safety Team". It is not a refusal and it names no fault of Armarius. It is the list a machine sends after a request ("This is an automated compliance notification"), in ten parts, and it says that the review goes on only once the mail is answered ("You must reply to this email"). It gives no day by which to answer.

Read on 2026-12-29 against the site, the source and three pictures of the console the maintainer gave that day:

| Part of the mail                     | Where Armarius stands                                                                                                                                                                                                                                                                                                     |
| ------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1. Name, home page, domain           | `[seen]` `https://armarius.app/` answers over HTTPS without a redirect, is titled "Armarius: …" and links to `/privacy/`; the domain has a `google-site-verification` record. In the console: home page `https://armarius.app`, privacy page `https://armarius.app/privacy/`, authorised domain `armarius.app`, "Your branding has been verified and is being shown to users." |
| 2. The privacy page                  | `[seen]` It has the five things asked: what is accessed, how it is used, who it is shared with, how it is protected, how long it is kept and how to delete it. One thing did not hold: below.                                                                                                                             |
| 3. Scopes                            | `[seen]` The console has `openid` and `…/auth/userinfo.email` (not sensitive), `…/auth/gmail.send` (sensitive), no restricted scope, and the reason of 949 characters. The source asks for `openid email https://www.googleapis.com/auth/gmail.send`; `email` is the short name of `userinfo.email`.                        |
| 4. Uses allowed                      | The risk written above stays: sending a file to an e-reader is not, to the letter, among the uses Google lists for Gmail's scopes.                                                                                                                                                                                         |
| 5. The video                         | `[seen]` Its address is in the form.                                                                                                                                                                                                                                                                                       |
| 6. A way in for whoever tests        | Armarius has no account of its own, so there is nothing to hand over. But the version one can download (0.9.3) has no sign-in: the answer says so, and offers a build.                                                                                                                                                     |
| 7 and 9. Limited use, Google's terms | Nothing to change: no server, nothing passed on.                                                                                                                                                                                                                                                                           |
| 8. Artificial intelligence           | `[seen]` No tool of the connector (`src-tauri/src/connector`) reads the mail account, the leave or a message. The sentence on Limited Use is on the privacy page.                                                                                                                                                         |
| 10. CASA                             | Not asked: it is for restricted scopes, and `gmail.send` is a sensitive one.                                                                                                                                                                                                                                               |

**What did not hold.** The mail wants a scope to serve a feature that is ready ("production-ready"), and refuses what is on a roadmap. The privacy page said "A coming version will be able to send books by e-mail", "are being prepared" and "Today, in version 0.9.3, Armarius has no sign-in with Google or Microsoft", while the home page speaks of it in the present. **Changed on 2026-12-29** in `armarius-site` (pull request 15, merged), in the four languages: Armarius can send books by mail "from version 1.0"; the note says that this is part of Armarius 1.0, that this version waits for Google to verify the sign-in before it is published, and that 0.9.3, "the one to download today", does not have it. That note goes when 1.0 is out, as the one before it had to. The site was built in its own checkout and **is not sent to its host by a session**: the answer below says the page was reworded, so the site goes online first. **Sent by the maintainer on 2026-12-29**: `[seen]` that day the four pages online have the new note and the date of 29 December.

**The answer**, written on 2026-12-29, for the maintainer to send by "Reply" in the same thread, in English, once the site is online. **Sent on 2026-12-29**, once the site was online: told by the maintainer, no session saw it leave. What comes next is Google's answer, by mail.

> Hello,
>
> I have completed the self-audit for project librarian-515416 (864541121990).
>
> Changes made: the privacy policy (https://armarius.app/privacy/) was reworded on (the day) to state that sending by e-mail and Sign in with Google are part of Armarius 1.0. No change was needed in the Cloud Console.
>
> 1. Branding: app name "Armarius"; homepage https://armarius.app; privacy policy https://armarius.app/privacy/, linked from the foot of every page; armarius.app is verified as a Domain property (DNS TXT) by the project owner. The only OAuth client is a "Desktop app" client. Publishing status: In production.
>
> 2. Privacy policy: the section "Your Google or Microsoft account" states what is accessed, how it is used, that it is shared with nobody, how it is protected, how long it is kept and how to delete it.
>
> 3. Scopes: openid, email and gmail.send, the same in the code and in the Console. gmail.send sends one message, with the book attached, that the user has just asked for, to the address of their own e-reader, and one short test message to themselves. Nothing is sent automatically or in bulk. No narrower scope can send a message with an attachment.
>
> 5. Demo video: (the video's address), unlisted.
>
> 6. App access: Armarius is a free, open-source desktop application (https://github.com/Maxciev/armarius). It has no account of its own, no paywall and no server, so there are no test credentials: any Google account can be used. To reach the OAuth flow: open Armarius > Settings > E-readers > "By mail" > "Sign in with Google". The system browser opens Google's consent page. Then, on a book's menu: "Send by mail to Kindle". "Sign out" in the same settings revokes the token.
>    The feature is complete and is the one shown in the video. The public release that carries it (1.0) is held until verification is complete, so that users do not meet the unverified-app screen. I can send you a build for Windows, macOS or Linux on request.
>
> 7. Limited Use: Google user data (the e-mail address and the token) stays on the user's computer, in the system's secure store. It is never transferred to us or to any third party, and no person can read it. No advertising, no profiling.
>
> 8. AI/ML: Armarius uses no AI/ML model on Google user data and sends none of it to any AI provider. Its optional local connector for AI assistants reads the book library only and has no access to the Google account, the token or any message. The Limited Use statement is hosted at https://armarius.app/privacy/.
>
> 10. CASA: not applicable, no restricted scope is requested.

**Not seen by a session**: what "Audience" says ("In production", which the answer states) and the domain in Search Console, both said in order by the maintainer on 2026-12-29; the video on YouTube; Google's own answer, which comes by mail.

**If Google asks for a build.** None that has the button can be downloaded: 0.9.3 has no sign-in, and 1.0 waits for this review. A build put where Google can fetch it is a publication, so the maintainer's. The mail itself says not to give a scope that is not verified to everyone ("do not deploy unverified scopes to your production traffic"), which is what holding 1.0 does.

### Google's review has passed (2026-12-31)

On 2026-12-31 at 11:19 Google wrote: "We've approved your OAuth App Verification request", for the project `librarian-515416` and the scope `gmail.send`. Nothing is to be answered, whatever the subject says ("[Action Needed]").

`[seen]` on the maintainer's pictures of the same day: "Audience" says "In production" and "External"; the sign-in goes from the account to the consent page and back to Armarius ("Vous êtes connecté"), without the screen "Google hasn't verified this app". The page still counts "2 users / 100 user cap", and says that the cap does not apply to an application that asks for approved scopes only.

**What would ask for a new review**, by Google's mail: a new scope, or any change to the consent screen's configuration (the name, the logo, the home page, the privacy page, the domain). So `https://armarius.app` and `https://armarius.app/privacy/` stay where they are, and `GOOGLE_SCOPE` (`src-tauri/src/mail/sign_in.rs`) does not grow without one. The project's owner keeps an address that is read: Google writes there.

The window's English says "e-mail" since that day ("Send by e-mail to…"), where the reason and the video sent to Google say "Send by mail to…". The passages above that quote them stay as they were sent.

## Tried, and not tried

No session has a mail account: what is tried goes to a server on the computer. A real account, a real Kindle and Amazon's answer are the maintainer's and the testers' to try, and this page says so until they have.

**The Rust (M1, 2026-12-22)**, in its tests, on a mail server they start on 127.0.0.1 (`src-tauri/src/mail/tests.rs`): TLS from the first byte and STARTTLS, with a certificate made for the test; the file whole, its name in Chinese and with accents; every code of the table; a server silent, or hanging up, at each step; a certificate nobody vouches for, or made for another server; no password sent before TLS; a limit announced; two books in one call; a call the server ended between two; a Kindle's EPUB, and an AZW3 converted first.

Not tried, for the Rust:

- **Any real provider**, so whether each says its refusals with the codes expected; a sign-in other than PLAIN and LOGIN (none is written).
- **How Amazon reads a name in Chinese**: it leaves in the standard's form (RFC 2231), which some old servers do not read.
- **The computer's own name for itself**: the server is told `[127.0.0.1]`, so as not to send the computer's name; a provider that refuses it was not met.
- **The 45 seconds and the ten minutes, counted whole**: the tests use half a second, and a server that answers after a second and a half. After the greeting and after STARTTLS the crate may wait twice, 90 seconds at worst.

**The window (session M2, 2026-12-22)**, against stand-ins of the commands (`src/testing/backend.ts`, `src/devMock.ts`), never the Rust side: tried by tests (`mailAccount.test.tsx`, `mailSending.test.tsx`, `mailProviders.test.ts`) and looked at in a browser, in light, dark and light oak, at 1,280 by 820 and 900 by 600, in English and German; the bar of the books chosen measured at 1,280 in the 17 languages with a reader written to by mail (one line in each). `?mail` in the address of `pnpm dev` shows it with an account and two Kindles, `?mail=one` with one, `?mailrefused` a sign-in refused.

**Joined (session M3, 2026-12-22)**: the application built for release, on Windows, on a copy of a made-up library of 1,000 books, with a mail server of the run's (`scripts/mail-stand-in.mjs`, through `ARMARIUS_MAIL_AT`): `node scripts/window-run.mjs pages`, its steps `mail-…`, in the dark theme at 1,280 by 820 and in the light one at 900 by 600, in French, each picture looked at. The account typed, saved and tried, its password in the system's store and nowhere else; a Kindle added by hand; an EPUB sent from its cover's menu and received whole; a book that has only an FB2 converted first, once asked; a PDF sent from its own menu, the same byte for byte, though the book has an EPUB; two books sent and stopped after the first; a message taken whole and never confirmed; the Kindle on the E-reader page; the account removed, its password with it. The words M2 drew were looked at in the 17 languages, at both sizes, and nothing is left listed; the bar of the books chosen is one line at 900 wide in each.

**Not tried in the window**: a sign-in and TLS (`ARMARIUS_MAIL_AT` has neither: they are tried in the Rust's tests alone); a Mac and Linux; the links to the providers' pages and to Amazon's, once signed in; the words by a speaker of each language.

**Signing in without a password, the Rust (M4, 2026-12-23)**, in its tests, both providers stood in for by a server they start on 127.0.0.1 (`src-tauri/src/mail/tests/signed_in.rs`), with an identifier of the tests': the sign-in from the address opened to the account saved, at each; the user saying no, or leaving out the leave to send; nobody coming back; a sign-in stopped; no identifier; a leave renewed and kept again, one taken back, one ended before its time; a message through Gmail's two requests, whole; each refusal; no answer, a call cut, Stop; `XOAUTH2` over STARTTLS, taken and refused; signing out, and the password and the leave each taking the other's place. A key of 10,000 letters was once put in Windows' own store, read and removed.

Not tried:

- **Google and Microsoft themselves**: at Google the maintainer signed in on 2026-12-24 and "Try" arrived (a first time the exchange was refused for want of the "client secret", which is said since); nobody has signed in at Microsoft. What Microsoft's page looks like, the words Gmail refuses an address with, a file between 25 MB and what 35 MB of message holds.
- **The commands in the application**: called since (M6, below); the browser itself was opened by no run.
- **A Mac's and a Linux's store with a long leave**: they set no limit, so it is kept there in one key.

**Signing in without a password, the window (session M5, 2026-12-23)**, against stand-ins of the commands and of the event, never the Rust side: tried by tests (`mailSignIn.test.tsx`) and looked at in a browser, on a made-up library, in light, dark and light oak, at 1,280 by 820 and 900 by 600, in English and German: no provider chosen, Gmail, Outlook.com, the wait, an account signed in, a leave lost. The buttons and the account's line measured at 900 in the 17 languages: nothing runs out of its panel. `?mailsignin` in the address of `pnpm dev` is a build that can sign in (`=google`, `=microsoft`: signed in; `=lost`: the leave lost once tried; with `&mailwaits`, nobody comes back; with `&mailsaysno`, the user refuses).

Not tried: a real sign-in, at either provider; the application's own window and what the browser's tab says at the end (both tried since, by M6, below); the ten minutes; a Mac and Linux, where Segoe UI is not and the buttons take another typeface; the new words by a speaker of each language; what Google's review says of the button.

**Signing in without a password, joined (session M6, 2026-12-23)**: the application built for release, on Windows, on a copy of a made-up library of 1,000 books, with a Google and a Microsoft of the run's (`scripts/mail-providers-stand-in.mjs`, through `ARMARIUS_SOURCES_AT`) and two made-up identifiers: `node scripts/window-run.mjs pages`, its steps `mail-google…` and `mail-microsoft`, in the dark theme at 1,280 by 820 and in the light one at 900 by 600, in French, each picture looked at. No browser is opened: the run follows the provider's page itself, and reads what Armarius's own page says at the end. At Google: a sign-in stopped, then one gone through; the account tried; a book sent from its cover's menu through Gmail and received whole; the leave taken back, the book refused and said, the way back to the sign-in, the book sent again; signed out, and Google told. At Microsoft: signed in, tried, signed out. Each time the leave was looked for in what the window is given and in the files: it was in neither. The words M5 drew, and "Signing out…", were looked at in the 17 languages, at both sizes: nothing is listed.

Not tried: Google and Microsoft themselves; the browser opened by the application; Microsoft's mail server taking the token (the run's server has no sign-in: it is in the Rust's tests); a sign-out with no answer, in the window (it is in its tests, on a stand-in); a Mac and Linux; the new words by a speaker of each language.

### What only hands can do

With a real account and a real reader, which no session has. For each, what to look at:

1. **A real account with an app password** (Gmail or iCloud, say): set up in Settings › E-readers, "Try" says it works, and the message arrives in one's own mailbox.
2. **A real Kindle, the account's address approved at Amazon**: an EPUB sent, how long it takes, its title, its author and its cover on the Kindle; one with an accent or a Chinese title in its name. Then the address not approved: what Amazon writes, and to whom.
3. **A provider that refuses**: a wrong password, the account's own password where an app password is wanted, GMX or WEB.DE with "POP3/IMAP" off. The words shown should fit what happened.
4. **A book over 18 MB through Gmail, set up with a password** (25 MB once in a message): Armarius should say it is too large, and send nothing.
5. **A PocketBook**, by its Send-to-PocketBook address: whether the book arrives, and what is asked of a sender it does not know.
6. **Signed in at Google, then at Microsoft**, once each has its identifier (the variables): the page shown, the account chosen, the way back to Armarius; "Try", then a book, **received on a real Kindle**. At Google, done on 2026-12-24 as far as "Try", on Windows: a book, and a real Kindle, are still to be tried.
7. **Signed in at Google, a book of some 24 MB, then one over 26 MB**: the first arrives; the second is said to be too large, by Armarius or by Google.
8. **The leave taken back on the provider's own page**, then, another time, **the account's password changed** (Google ends a leave on Gmail with it): the next sending says to sign in again, and sends nothing; signed in again, the book leaves.
9. **Google's warning screen**, for as long as the review is not passed: what it says, how many presses lead past it, and whether somebody who was not told would go on. That is question 2 above.
10. **Signed out with no network**: "Signing out…" for half a minute at most, then the form; at Google, Armarius is still among the linked apps, to be removed there.
11. **On a Mac and on Linux**: the sign-in, the browser opened by Armarius, the tab that comes back to it, the leave in the Keychain and in the keyring (found again after Armarius is closed), the two buttons in that system's typeface.
