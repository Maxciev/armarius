// What a phone or a tablet (Android, iOS) has otherwise than a computer. `cfg(desktop)` leaves out of
// its Rust what only a computer can do (docs/EVERYWHERE.md, "What a phone does not have"): a command
// left out answers as a name that does not exist, so what calls one is not shown there, and nothing
// asks for it. On a computer nothing here changes anything: `phone.test.tsx` holds both.

/** The window is on a phone or a tablet. (An iPad's WebKit says "Macintosh", as a Mac's does, which no finger touches.) */
export function onPhone(agent = navigator.userAgent, fingers = navigator.maxTouchPoints ?? 0): boolean {
  return /Android|iPhone|iPad|iPod/.test(agent) || (/Macintosh/.test(agent) && fingers > 1);
}
