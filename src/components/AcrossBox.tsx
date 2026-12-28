// A box for a table that may be wider than the page: it scrolls sideways inside it, the page never
// does, and it says so at the side where more is (see `narrow.ts`).

import { useRef, type ReactNode } from "react";
import { useMoreAcross } from "../narrow";

export function AcrossBox({ className, children }: { className?: string; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  useMoreAcross(box, true);
  return (
    <div className={className ? `across-box ${className}` : "across-box"} ref={box}>
      {children}
    </div>
  );
}
