import type { ReactNode } from "react";

/** One thing that waits for the user: what it is, more about it, and what does it. */
export interface Ask {
  key: string;
  said: ReactNode;
  more?: ReactNode;
  act?: ReactNode;
}

/**
 * What asks for a gesture on a page, before the rest of it: a line each, all marked alike. A page
 * says there what somebody has to do, and nowhere what is only good to know.
 */
export function Asks({ asks }: { asks: readonly Ask[] }) {
  if (!asks.length) return null;
  return (
    <ul className="asks">
      {asks.map(({ key, said, more, act }) => (
        <li key={key} className="ask">
          <svg className="ask-mark" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
            <circle cx="12" cy="12" r="9" />
            <path d="M12 7.5v5.5M12 16.4v.1" />
          </svg>
          <div className="ask-said">
            <p>{said}</p>
            {more}
          </div>
          {act}
        </li>
      ))}
    </ul>
  );
}
