// The form of a book's page, open with something typed in it: whatever would show another page asks
// first (the menu, the search box, a book opened from the palette), as Escape and "Back" do. The
// page says here what to ask while its form is open; `useNavigation.ts` asks it.

/** True when nothing would be lost; else the answer to the question, false when the form stays. */
type Ask = () => true | Promise<boolean>;

let ask: Ask | null = null;

/** The form open says what to ask; gives back what takes it away. */
export function guardForm(own: Ask): () => void {
  ask = own;
  return () => {
    if (ask === own) ask = null;
  };
}

/** The form was saved, or its loss agreed to: what comes next asks nothing. */
export function freeForm(): void {
  ask = null;
}

/** Whether the page shown may be left: true at once when no form holds anything typed. */
export function mayLeaveForm(): true | Promise<boolean> {
  return ask ? ask() : true;
}
