// The session Safari is asked for on GitHub's Macs (scripts/webkit-run.mjs, `page`).
//
// `safaridriver` starts Safari and gives it 30 seconds to be ready. On the slowest of the Intel Macs
// lent, the first start of Safari takes longer: the session is refused, before any page is opened
// (docs/JOURNAL.md, 2026-12-29). It is then asked for a second time, once, and the log says so. Nothing
// else is tried again: neither another refusal, nor anything of a page.

/** The one refusal that says Safari was too slow to start, and nothing about what is tried. */
export const tooSlowToStart = (error) => /^POST \/session: session not created\b.*\btimed out while connecting to a Safari instance\b/s.test(error?.message ?? "");

/**
 * The session `open` gives, asked for twice at most. `say`: a line of the log; `state`: what the
 * computer was doing, said beside a refusal; `now`: the time, in ms.
 */
export async function safariSession(open, { say = console.log, state = () => "", now = Date.now } = {}) {
  for (let attempt = 1; ; attempt++) {
    const from = now();
    const took = () => `${((now() - from) / 1000).toFixed(1)} s`;
    try {
      const session = await open();
      say(`Safari gave a session in ${took()}${attempt > 1 ? ", the second time it was asked" : ""}`);
      return session;
    } catch (error) {
      if (attempt === 2 || !tooSlowToStart(error)) throw error;
      say(`::warning::Safari was not ready after ${took()}, before any page was opened: a session is asked for once more. ${error.message}`);
      const seen = state();
      if (seen) say(seen);
    }
  }
}
