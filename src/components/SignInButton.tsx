// The button that signs in at Google or at Microsoft, drawn as each of them asks (docs/MAIL.md,
// "The buttons, as their owners ask"): their mark, its colours and its room are theirs, not the
// theme's. Google looks at it when it reviews the application.

import { useTranslation } from "react-i18next";
import type { MailSignIn } from "../types";
import { SIGN_IN_NAMES } from "../mailProviders";

/**
 * Google's "G", as the button its guidelines generate has it: in four flat colours. Their text asks
 * for a gradient one, but the buttons the same page shows as pre-approved are flat too, and a "G"
 * drawn here would be an icon of one's own, which they refuse. Chosen on 2026-12-24 (docs/MAIL.md,
 * "To be said by the maintainer", 6); if Google's review wants the gradient, it is taken from
 * Google's archive as it is, and put here.
 */
const Google = () => (
  <svg viewBox="0 0 48 48" width="20" height="20" aria-hidden="true">
    <path fill="#EA4335" d="M24 9.5c3.54 0 6.71 1.22 9.21 3.6l6.85-6.85C35.9 2.38 30.47 0 24 0 14.62 0 6.51 5.38 2.56 13.22l7.98 6.19C12.43 13.72 17.74 9.5 24 9.5z" />
    <path fill="#4285F4" d="M46.98 24.55c0-1.57-.15-3.09-.38-4.55H24v9.02h12.94c-.58 2.96-2.26 5.48-4.78 7.18l7.73 6c4.51-4.18 7.09-10.36 7.09-17.65z" />
    <path fill="#FBBC05" d="M10.53 28.59c-.48-1.45-.76-2.99-.76-4.59s.27-3.14.76-4.59l-7.98-6.19C.92 16.46 0 20.12 0 24c0 3.88.92 7.54 2.56 10.78l7.97-6.19z" />
    <path fill="#34A853" d="M24 48c6.48 0 11.93-2.13 15.89-5.81l-7.73-6c-2.15 1.45-4.92 2.3-8.16 2.3-6.26 0-11.57-4.22-13.47-9.91l-7.98 6.19C6.51 42.62 14.62 48 24 48z" />
  </svg>
);

/** Microsoft's four squares, as the logo its guidelines give. */
const Microsoft = () => (
  <svg viewBox="0 0 21 21" width="21" height="21" aria-hidden="true">
    <path fill="#f25022" d="M1 1h9v9H1z" />
    <path fill="#00a4ef" d="M1 11h9v9H1z" />
    <path fill="#7fba00" d="M11 1h9v9h-9z" />
    <path fill="#ffb900" d="M11 11h9v9h-9z" />
  </svg>
);

const MARKS = { google: Google, microsoft: Microsoft };

export function SignInButton({ provider, onClick }: { provider: MailSignIn; onClick: () => void }) {
  const { t } = useTranslation();
  const Mark = MARKS[provider];
  return (
    <button type="button" className={`sign-in-at sign-in-${provider}`} onClick={onClick}>
      <Mark />
      <span>{t("mail.signInWith", { provider: SIGN_IN_NAMES[provider] })}</span>
    </button>
  );
}
