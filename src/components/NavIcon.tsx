// The menu's icons: one family, drawn as the logo is (a line of 1.6 with round ends, on a grid of
// 24), one colour (the text's, or the accent's for the page open). Each is the entry's sign only:
// hidden from screen readers, the entry's words name it.

import type { ButtonHTMLAttributes, ReactNode } from "react";

const PATHS = {
  home: (
    <>
      <path d="M4 11l8-7 8 7" />
      <path d="M6 9.5V20h12V9.5" />
      <path d="M10 20v-5h4v5" />
    </>
  ),
  library: (
    <>
      <rect x="4.5" y="4" width="4" height="15.5" rx=".8" />
      <rect x="9.5" y="4" width="4" height="15.5" rx=".8" />
      <path d="M15 6l3.4-.9 3.3 13.6-3.4.9z" />
      <path d="M3 20.5h18" />
    </>
  ),
  series: (
    <>
      <rect x="5" y="4.5" width="14" height="4" rx=".8" />
      <rect x="3.5" y="10" width="16" height="4" rx=".8" />
      <rect x="5.5" y="15.5" width="15" height="4" rx=".8" />
    </>
  ),
  authors: (
    <>
      <circle cx="12" cy="8" r="3.6" />
      <path d="M5 20c1.2-3.7 3.8-5.6 7-5.6s5.8 1.9 7 5.6" />
    </>
  ),
  tags: (
    <>
      <path d="M3.5 12.3V4.5h7.8l9.2 9.2-7.8 7.8z" />
      <circle cx="7.9" cy="8.9" r="1.4" />
    </>
  ),
  myReading: (
    <>
      <path d="M12 6.5C10.3 5.2 7.6 4.6 3.5 4.7v12.6c4.1-.1 6.8.5 8.5 1.8 1.7-1.3 4.4-1.9 8.5-1.8V4.7c-4.1-.1-6.8.5-8.5 1.8z" />
      <path d="M12 6.5v5.6M8.6 11.6l3.4 3.2 4.8-5.2" />
    </>
  ),
  text: (
    <>
      <path d="M19 10V4.6a1.1 1.1 0 0 0-1.1-1.1H6.1A1.1 1.1 0 0 0 5 4.6v14.8a1.1 1.1 0 0 0 1.1 1.1h5.2" />
      <path d="M8.5 8h7M8.5 11.5h3.2" />
      <circle cx="15.4" cy="15.6" r="3.1" />
      <path d="M17.7 17.9l2.8 2.8" />
    </>
  ),
  shelves: (
    <>
      <rect x="4" y="3" width="16" height="18" rx="1" />
      <path d="M4 9.3h16M4 15.2h16" />
    </>
  ),
  shelf: (
    <>
      <path d="M4 17.5h16" />
      <rect x="6" y="7" width="3.4" height="10.5" rx=".6" />
      <rect x="10.2" y="5.5" width="3.4" height="12" rx=".6" />
      <path d="M15 8.4l2.8-.7 2.2 9.1-2.8.7z" />
    </>
  ),
  missing: (
    <>
      <rect x="5.5" y="3.5" width="13" height="17" rx="1.2" strokeDasharray="3 2.4" />
      <path d="M10 10a2 2 0 1 1 2.8 1.8c-.6.3-.8.7-.8 1.5" />
      <path d="M12 16.4v.1" />
    </>
  ),
  organize: (
    <>
      <path d="M4 20L15 9" />
      <path d="M13 7l4 4" />
      <path d="M18.5 3v3.4M16.8 4.7h3.4M19.5 13.2v2.6M18.2 14.5h2.6M7.5 3.6v2.6M6.2 4.9h2.6" />
    </>
  ),
  reader: (
    <>
      <rect x="5.5" y="2.8" width="13" height="18.4" rx="2.2" />
      <path d="M9 7.2h6M9 10.2h6M9 13.2h3.8M11 17.8h2" />
    </>
  ),
  messages: (
    <>
      <path d="M4 5.5h16v10.5H10l-4.5 3.8V16H4z" />
      <path d="M8 9.5h8M8 12.5h5" />
    </>
  ),
  column: (
    <>
      <path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z" />
      <path d="M12 3l8 4.5v9L12 21z" fill="currentColor" />
    </>
  ),
  search: (
    <>
      <circle cx="11" cy="11" r="6.4" />
      <path d="M20 20l-4.4-4.4" />
    </>
  ),
  menu: <path d="M4 6.5h16M4 12h16M4 17.5h16" />,
  settings: (
    <>
      <circle cx="12" cy="12" r="2.6" />
      <path d="M12 3.2l1.6 2.3 2.7-.8.6 2.8 2.7.9-.8 2.7L21 12.6l-2.3 1.6.8 2.7-2.8.6-.9 2.7-2.7-.8L11.4 21l-1.6-2.3-2.7.8-.6-2.8-2.7-.9.8-2.7L3 11.4l2.3-1.6-.8-2.7 2.8-.6.9-2.7 2.7.8z" />
    </>
  ),
} as const;

export type NavIconName = keyof typeof PATHS;

export function NavIcon({ name }: { name: NavIconName }) {
  return (
    <svg className="nav-icon" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {PATHS[name]}
    </svg>
  );
}

/**
 * One page of the menu: its sign, its name, how many it holds. In the narrow column (`narrow.ts`)
 * the name and the count are for the screen reader, and the name is shown under the pointer.
 */
export function NavEntry({
  active,
  rail,
  icon,
  name,
  count,
  className = "nav-item",
  ...button
}: { active: boolean; rail: boolean; icon: NavIconName; name: ReactNode; count?: ReactNode } & Omit<ButtonHTMLAttributes<HTMLButtonElement>, "name">) {
  return (
    <button type="button" className={active ? `${className} active` : className} title={rail && typeof name === "string" ? name : undefined} data-page={icon} {...button}>
      <NavIcon name={icon} />
      <span className="nav-name">{name}</span> <span className="count">{count}</span>
    </button>
  );
}
