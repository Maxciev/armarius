// The people of a library answered without the Rust side (docs/EVERYWHERE.md, "The contract"), for
// the two that hold books of their own: the tests' (`testing/backend.ts`) and the browser's
// (`devMock.ts`). Someone who sits down finds their own marks on the same books.

import { normalize } from "./library";
import { FIRST, type Person } from "./people";
import type { KnownReader } from "./readers";
import type { LifeStandIn } from "./readingLifeLocally";
import type { Book } from "./types";

const refused = (code: string, detail = "") => ({ code, detail });

type Reader = Pick<KnownReader, "key" | "person" | "owner">;

interface Held {
  books: () => Book[];
  put: (book: Book) => void;
  life: LifeStandIn;
  readers: () => readonly Reader[];
  putReader: (key: string, change: Pick<KnownReader, "person" | "owner">) => void;
}

/** What someone said of the books, while another is there. */
interface Said {
  marks: Map<number, Pick<Book, "read" | "rating" | "finished">>;
  life: ReturnType<LifeStandIn["whole"]>;
}

export class PeopleStandIn {
  people: Person[] = [{ id: FIRST, name: "", colour: null }];
  /** Who is at the window; null is the first. */
  person: string | null = null;
  private readonly away = new Map<string, Said>();
  private made = 0;
  /** The list is not there: nothing is known of who there is. */
  isAway = false;
  /** Those the list does not name, though something of theirs is there. */
  leftOut: Person[] = [];

  constructor(private readonly held: Held) {}

  /** Whether this e-reader is nobody's: not said whose, or of someone removed, once there were several. */
  isNobodys({ person }: Pick<Reader, "person">): boolean {
    return (this.made > 0 || this.isAway) && person !== FIRST && (this.isAway || !this.people.some((p) => p.id === person));
  }

  private there(id: unknown): Person {
    const person = this.people.find((p) => p.id === id);
    if (!person) throw refused("personMissing", String(id));
    return person;
  }
  private checked(name: string, but?: string): string {
    const tidy = name.trim().replace(/\s+/g, " ").slice(0, 40);
    if (!normalize(tidy)) throw refused("personName");
    const taken = this.people.find((p) => p.id !== but && normalize(p.name) === normalize(tidy));
    if (taken) throw refused("personTaken", taken.name);
    return tidy;
  }

  private sit(id: string | null) {
    if (id === this.person) return;
    const marks: Said["marks"] = new Map(this.held.books().map(({ id, read, rating, finished }) => [id, { read, rating, finished }]));
    this.away.set(this.person ?? FIRST, { marks, life: this.held.life.whole() });
    const said = this.away.get(id ?? FIRST);
    for (const { read: _read, finished: _finished, ...book } of this.held.books()) {
      const { read, rating = null, finished } = said?.marks.get(book.id) ?? {};
      this.held.put({ ...book, rating, ...(read ? { read } : {}), ...(finished ? { finished } : {}) });
    }
    this.held.life.become(said?.life ?? null);
    this.person = id;
  }

  /** The answer to a command about people; undefined when it is none. (`set_person` answers with the settings: the caller's.) */
  answer(cmd: string, args: Record<string, unknown> = {}): unknown {
    if (cmd === "people_begin_again" && args.lost) this.isAway = false;
    if (this.isAway && /^people$|^people_left_out$|^people_begin_again$|^person_|^set_person$|^reader_set_person$/.test(cmd)) throw refused("peopleUnreadable", "people.json");
    switch (cmd) {
      case "people":
        break;
      case "people_left_out":
        return this.leftOut.length;
      case "people_begin_again":
        this.people = [...this.people, ...this.leftOut.splice(0)];
        break;
      case "person_add": {
        const person = { id: `person-${++this.made}`, name: this.checked(String(args.name)), colour: null };
        this.people = [...this.people, person];
        // (those that have this first name and are nobody's are theirs)
        for (const { key, person: whose, owner } of this.held.readers()) if (!whose && owner && normalize(owner) === normalize(person.name)) this.held.putReader(key, { person: person.id, owner });
        break;
      }
      case "person_change": {
        const person = this.there(args.id);
        const change = args.change as { name?: string; colour?: string | null };
        const next = { ...person, ...change, ...(change.name === undefined ? {} : { name: this.checked(change.name, person.id) }) };
        this.people = this.people.map((p) => (p.id === person.id ? next : p));
        for (const reader of this.held.readers()) if (reader.person === person.id) this.held.putReader(reader.key, { person: person.id, owner: next.name });
        break;
      }
      case "person_remove": {
        const person = this.there(args.id);
        if (person.id === FIRST) throw refused("personMissing", FIRST);
        if (this.person === person.id) this.sit(null);
        this.people = this.people.filter((p) => p.id !== person.id);
        break;
      }
      case "set_person":
        this.sit(args.id === null || args.id === FIRST ? null : this.there(args.id).id);
        return null;
      case "reader_set_person": {
        const person = args.person === null ? null : this.there(args.person);
        this.held.putReader(String(args.key), person ? { person: person.id, owner: person.name } : { person: null, owner: null });
        return null;
      }
      default:
        return undefined;
    }
    return this.people.map((person) => ({ ...person }));
  }
}
