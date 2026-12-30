// The first stop of Tab: past the menu and its sixteen entries, to the head of what is shown (the
// page, a book's page over it, the book being read). Out of sight until the keyboard is on it
// (`.to-page`, 02-base.css).

import { useTranslation } from "react-i18next";

export function ToPage({ onGo }: { onGo: () => void }) {
  const { t } = useTranslation();
  return (
    <a
      href="#page"
      className="to-page"
      onClick={(e) => {
        // (the address is the window's, and stays)
        e.preventDefault();
        onGo();
      }}
    >
      {t("nav.toPage")}
    </a>
  );
}
