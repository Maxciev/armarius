# Working in this repository

For a session of Claude Code (or any assistant) that works on Armarius. The rules below were written, one by one, in [the audit](docs/AUDIT.md) and in the briefs of the sessions; they are gathered here so that a session has them without being told. Where this page and the section of the audit that describes a session differ, that section is right for that session.

## The four documents

- [README.md](README.md): what works today, and how a release is made.
- [docs/ROADMAP.md](docs/ROADMAP.md): what comes next, in order, one line a thing.
- [docs/AUDIT.md](docs/AUDIT.md): what is solid and what is not, and what each session has to do, with its "Done when".
- [docs/JOURNAL.md](docs/JOURNAL.md): what was done, tried, measured and decided, by date.

The audit and the journal are long (3,500 and 4,100 lines). **Read the sections that name your work, not the whole page**: the latest review, the rules of the group of sessions yours belongs to, and your session's own section.

## Before the first change

- `git fetch origin`, then `git merge origin/main`. Never a rebase, never a forced push. A worktree is often cut from a `main` that is days old.
- A new worktree has no `node_modules` and nothing built: `pnpm install --frozen-lockfile`. The first Rust build takes some ten minutes: six for the tests, four for the examples.

## The state of the work, kept while it is done

A session can stop at any moment: the next one must go on, not guess.

- A session of more than one step keeps `WORKSTATE.md` at the root of its branch, thirty lines at most: the goal and its "Done when", the step it is at, what is checked and how, what remains, the decisions taken, what each failed attempt ruled out, the next action. Facts, never "almost finished". The repository is public and keeps its history: no name of a tester, no key, nothing of a real library.
- It is written again and committed at the end of each step, and before anything long or risky, not only at the end.
- A session that takes up a branch reads it first, then checks that the files and `git log` still say the same.
- It is removed from the branch before the automatic merge is asked for: what is worth keeping goes to the journal. On a pull request left red, it stays.

## One branch, one pull request, merged by the session

- `main` is protected: no push to it, the maintainer's included. The jobs `checks` and `budgets` must be green.
- The work is committed and the pull request opened; `gh pr merge --auto --merge --match-head-commit <sha>` asks GitHub to merge it once both jobs are green. **The session then waits** (`gh pr checks <number> --watch`) and ends only when the pull request is merged. A check that fails is put right in the same session, pushed, and waited for again.
- **Three attempts at most on one fault.** When the same check still fails for the same cause after the third fix pushed, the session stops trying: it turns the automatic merge off (`gh pr merge --disable-auto <number>`), makes the pull request a draft (`gh pr ready --undo <number>`), and writes at the top of its text what fails, what was tried each time and what it thinks now. That is the only way a session ends on a red pull request. A check that fails for want of a runner, or of GitHub itself, is run again and is not an attempt; a test that fails now and then is a fault to find, not one to run again until it passes.
- **Each attempt starts from what the last one showed.** Before a new fix, write what the failure says and what it rules out. The same fix, or the same command with nothing changed, is not run again in the hope of another result (a runner or GitHub failing is the exception above).
- Pull requests open at once meet in the documents and in the 17 languages: the second one merged takes `main` in and keeps both sides.
- **Publishing is the maintainer's**: the tag, the signed builds, `release.mjs publish`, the website sent. A session never creates a tag, and never starts the release workflow by hand on `main` (its signing jobs wait for an approval): it runs it on its own branch, where nothing is signed.
- So is anything that writes to someone else: a message to a tester, a post, a mail.
- **An action outside whose answer did not come is looked for before it is done again.** After a time-out or a cut, a pull request, a release, an upload or a message may have gone through: its result is "unknown", not "failed". Look at the service first; if it cannot be looked at, say so and leave it to the maintainer.

## Read by someone else

Whoever wrote a change is a poor judge of it. Where a fault would cost a user their books, the change is read before the merge by an agent that did not write it.

- Once the work is committed, and before asking for the automatic merge: `node scripts/risk.mjs`. It names what the branch touches among what writes the user's books, what writes on an e-reader and what is published. When it names nothing, there is nothing more to do: about four changes in five.
- When it names something, start the agent `risk-reviewer` (`.claude/agents/risk-reviewer.md`). Give it the base commit and what the change is meant to do, in two sentences; **not** why it should be right, nor where you have doubts.
- Its findings are advice to check, not orders. One that is right is put right, with its test. One that is wrong is answered with what shows it. After a `STOP`, the change put right is read once more; after a second `STOP`, the session does as after a third attempt (above).
- The pull request's text has a part "Read by someone else": `PASS` or `STOP`, and for each finding what was done with it. Without that part, a change `risk.mjs` names is not merged.

## What is checked, and how to run it here

The workflow (`.github/workflows/ci.yml`) runs, in this order: `pnpm format:check`, `cargo fmt --check`, `pnpm lint`, `pnpm typecheck`, `pnpm test`, the first file's size, the licences (`node scripts/licences.mjs --check`), the Rust tests, clippy with `-D warnings`, `cargo check --examples`; and, in the job `budgets`, the ceilings of speed at 10,000 books. Run what your change touches before pushing.

- **Never a plain `cargo test`** in `src-tauri`: it links every example at once and has run a computer out of memory (Windows error 1455, shown as "invalid metadata files"). `cargo test --lib --bins -j 6`, then `cargo build --examples -j 3`.
- Tests of the interface that fail in files that have nothing to do with each other, on a busy computer: run them again with `npx vitest run --maxWorkers=4` before looking for a cause.
- On `main` the same Rust runs on Linux (the jobs `linux` and `linux-budgets`) and on a Mac (the workflow "Mac", `mac.yml`: read its job `verdict`, not the colour of the run, which is red too when GitHub has no Mac to lend). What breaks there alone is seen once merged: look at `main` after your merge when you touched what differs between systems.
- `node scripts/scorecard.mjs` says, week by week, how many pull requests were merged and how long they stayed open, those that take another back, how often `main` turned red, by which job and for how long, and what waits in the check-list. It is run by hand and asks GitHub through `gh`: half a minute for four weeks.

## What is written

- **What is written brings its tests.** A fault somebody found gets first the test that fails on `main`.
- **A test is never weakened to make it pass**: not removed, skipped, loosened, nor its expected value changed to what the code gives. When the test itself is wrong, or what is wanted has changed, the pull request says which test, why, and what now guards the same thing.
- **"Faster" and "lighter" give the figure before and after**, in one series, on the same library. A ceiling of the budgets is raised only with the figures of ten runs, written in the journal with what made the measure slower and why it is worth it.
- **A cause that is only thought is tried before anything is built on it.** In the documents, `[seen]` was read in the code, `[measured]` was timed, `[thought]` is a conclusion nothing has shown yet. If it proves wrong, say so and look for the true one.
- **What was not tried is said.** "Checked with a stand-in only", "not tried in the window", "not tried on a real reader": every entry of the journal says where its proof stops.
- **A session that draws looks at what it drew**: light, dark and the light oak bookcase, at 1,280 by 820, at 900 by 600 and at 400 by 600 (the narrowest the window is made: one column of covers), in English and in German. A theme dresses the whole window (menu, buttons, dialogs, the reader), not a palette alone; work on the look of a theme is shown to the maintainer before it is committed.
- A word shown on screen is written in the 17 languages of `src/locales/`.

## The user's books, and what a run leaves

- **Nothing is ever written to a real library or to a real e-reader.** A trial runs on a made-up library (`src-tauri/examples/make_library.rs`) or on a copy, with a data folder of its own (`ARMARIUS_DATA_DIR`) and an e-reader made from a folder (`ARMARIUS_DEVICE_DIR`). Before a run that sends to or removes from an e-reader, look whether a real one is plugged in: the application lists real readers beside the made-up one.
- The pictures of a pull request come from a made-up library: `public/dev/` (not in git) holds real covers.
- Large made-up data goes in a nested folder or the session's scratch folder, never in a new folder at the top of a disk.
- **The made-up libraries exist once**: `D:/Armarius/work/s26/w/` (1,000, 10,000 and 100,000 books, each with its data folder). They are kept from one session to the next and only read: ask before deleting any. A session that needs the large ones in a folder of its own copies the cards (`book.json`) and the data folder with their dates, and makes every other file a hard link to those of `s26/w/`: 4 GB at 100,000 books, where a plain copy weighs 71.
- **What a run copied is removed, most of it by the run itself**: `pages`, `first`, `look` and `words` of `window-run.mjs` remove their copy of the library (0.7 GB at 1,000 books) when they end well; the tables (`.md`, `.json`), the pictures and the logs stay. **Still the session's to remove**, in its own work folder, once the pull request is merged: the copy of a run that did not end well or was given `--keep` (the run says where it is); a library the session made or copied itself, with its `data`, `measure` and `webview` folders (`prepare`, `time`, `memory`, `drag` and `sharp` remove nothing); what the other scripts leave (`taking-run.mjs`, `guide`, `adopt`). On 2026-12-31 the work folders held 549 GB, 191 of them in 310 copies of the library of 1,000 books.
- `.gstack/` and `.claude/launch.json` are not ignored by git: remove them before committing.
- **The Rust build folder is emptied once the pull request is merged**: `cargo clean -p armarius` in `src-tauri`. It removes what was built from Armarius's own code (8 GB of the 10 a full build weighs) and keeps the crates Armarius uses, which the next session to work there does not build again. Nothing else ever removes these folders: on 2026-12-30 they held 673 GB in 29 checkouts. Only in the session's own worktree: in another's, a build may be running.

## The documents, at the end

- The audit: the session's line in its table, and a "Done on" of ten lines at most under its section.
- The journal: an entry with what was done, the figures, and what was not tried.
- The roadmap loses the line of what is done.
- The documents are in English, in plain words, and say things as they are: no adjective where a figure exists.

## What waits for the maintainer

A session that needs a decision, a password, a device in someone's hands or a trial in the real window does not guess: it does everything that does not depend on it, then says exactly what waits, and where. **One page holds what waits**: [docs/CHECKLIST-1.0.md](docs/CHECKLIST-1.0.md), whose lines say who can tick them (**[M]** the maintainer, **[S]** a session, **[T]** a tester). A session that leaves something to the maintainer adds its line there, and ticks the lines it closes; the lists of the audit and of the other documents say why, and are not kept up to date. Testers write to the maintainer, not to the repository: an empty `docs/testers/` does not mean that nobody answered.

**A line left to the maintainer is answered in one word.** The maintainer's time is what the work waits for most: on 2026-12-31 the check-list held 79 open lines of theirs, against 26 of a session's.

- **A choice** starts with "**À décider.**" (the check-list is in French) and holds, in this order: the question, asked so that yes or no answers it; "**Recommandé :**", what the session would do and the one reason that weighs most, with what it costs; "**Si oui :**", what happens next and who does it; "**Si non :**" where that is not plain. A recommendation is the session's own and decides nothing: nothing is built on it before the maintainer's word.
- **A trial** says where to go, what to do and what must be seen, so that "good" answers it, or what was seen instead: numbered steps, then "**Bon si :**". It goes in the sitting it belongs to (the same place, the same device), not at the end of the page.
- The page holds what is left. The lines ticked are moved, word for word, to [docs/CHECKLIST-1.0-FAIT.md](docs/CHECKLIST-1.0-FAIT.md) when the page is tidied; an identifier found nowhere in the page is looked for there.
- A line the maintainer cannot answer without reading another document first is not ready: what they need from that document is in the line.
- `node scripts/scorecard.mjs` counts what waits and names the open choices; its test refuses a choice that lacks what is recommended or what a yes sets off.
