import { useEffect } from "react";
import type { Reader } from "./reader";
import { hearVoices, VOICES } from "./voices";

/** Draws nothing: asks the system its voices while the book is open, for the tools offered to know them. */
export default function AskVoices({ reader: { keep } }: { reader: Reader }) {
  useEffect(() => hearVoices((voices) => keep(VOICES, voices)), [keep]);
  return null;
}
