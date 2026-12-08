// The order the window gives a thousand names, in each of its 17 languages: what the index's keys
// of order (`src-tauri/src/folder/order.rs`) are checked against.
//
//   node scripts/order-names.mjs
//
// Writes `src-tauri/src/folder/order_names.json`: the names, and for each language the names'
// places in the order `Intl.Collator` gives them (as `src/library.ts` makes it: the language
// shown, `sensitivity: "base"`, `numeric: true`), with a sort that keeps the first of two equal
// names first, and which of them are equal to the one before. Node's ICU is said in the file: the
// window's (WebView2's, WebKit's) may be another version.
//
// The names are made, not drawn: titles and authors as sorted in the scripts of the 17 languages
// and of the made-up libraries, with their accents and special letters, numbers, capitals and
// punctuation, each also with a number after it.

import { writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const LANGUAGES = ["en", "zh-Hans", "zh-Hant", "es", "fr", "de", "it", "pt-BR", "ru", "uk", "pl", "nl", "tr", "ja", "ko", "ar", "he"];

const BASES = [
  // English, and what any language's titles hold
  "The Hobbit", "the hobbit", "THE HOBBIT", "Hobbit, The", "A Wizard of Earthsea", "Wizard of Earthsea, A", "1984", "2001: A Space Odyssey", "20,000 Leagues Under the Sea",
  "Catch-22", "Fahrenheit 451", "(Untitled)", "'Salem's Lot", "\"Quoted\"", "-dash", "...And Then There Were None", "#hashtag", "@home", "_under", "Zen", "zebra", "Zoë", "Zoe",
  "Le Guin, Ursula K.", "Pratchett, Terry", "O'Brien, Flann", "McCarthy, Cormac", "Mc Carthy, Cormac", "MacDonald, George", "van Gogh, Vincent", "Van Gogh, Vincent", "de la Mare, Walter",
  "Book 1", "Book 2", "Book 10", "Book 100", "Volume 3", "Vol. 12", "Part II", "Part IV", "Part 9", "x", "X", "", " ", "a", "A", "b", "B",
  // French
  "Les Dépossédés", "Le Cœur cousu", "Le Coeur cousu", "L'Étranger", "L’Étranger", "Étranger, L'", "Été", "ete", "Ève", "Œuvres complètes", "Oeuvres completes", "Ça", "Ca", "Côté", "Coté", "Cote", "Côte",
  "À la recherche du temps perdu", "A la recherche du temps perdu", "Bérénice", "Berenice", "Élise", "élan", "Zola, Émile", "Dumas, Alexandre", "Tome 2", "Tome 10", "Tome 1",
  // German
  "Über", "Uber", "Ueber", "Ärger", "Arger", "Aerger", "Öl", "Ol", "Oel", "Straße", "Strasse", "Der Zauberberg", "Zauberberg, Der", "Müller, Heinrich", "Mueller, Heinrich", "Muller, Heinrich", "Göthe", "Goethe, Johann Wolfgang von",
  // Spanish
  "Niño", "Nino", "Ñandú", "Nandu", "Llama", "Luz", "Chávez", "Chavez", "Cien años de soledad", "Cien anos de soledad", "Cervantes, Miguel de", "¿Quién?", "¡Hola!",
  // Italian, Portuguese
  "Il nome della rosa", "Calvino, Italo", "Perché", "Perche", "São Paulo", "Sao Paulo", "Coração", "Coracao", "Lição", "Saramago, José", "Pessoa, Fernando",
  // Polish
  "Łódź", "Lodz", "Żółw", "Zolw", "Źródło", "Zrodlo", "Ślub", "Slub", "Ąkacja", "Akacja", "Ćma", "Cma", "Lalka", "Prus, Bolesław", "Sienkiewicz, Henryk", "Ósmy", "Osmy", "Ńaa", "Naa",
  // Dutch
  "IJsland", "Ijsland", "Ysland", "IJzer", "Iris", "Mulisch, Harry", "'t Hooft", "Hooft, 't",
  // Turkish
  "Işık", "Isik", "İstanbul", "Istanbul", "istanbul", "ılık", "ilik", "Şeker", "Seker", "Çiçek", "Cicek", "Ğa", "Ga", "Öykü", "Oyku", "Ümit", "Umit", "Pamuk, Orhan",
  // Nordic, Czech, Greek (in the made-up libraries' other languages, and the maintainer's)
  "Ål", "Al", "Ørn", "Orn", "Æble", "Aeble", "Čapek, Karel", "Capek, Karel", "Chata", "Hrad", "Ωμέγα", "Άλφα", "Alpha", "Βήτα",
  // Russian, Ukrainian
  "Война и мир", "война и мир", "Ёлка", "Елка", "Еж", "Ёж", "Жизнь", "Яблоко", "Щука", "Толстой, Лев", "Достоевский, Фёдор", "Їжак", "Іван", "Иван", "Ґанок", "Ганок", "Гора", "Єва", "Ева", "Шевченко, Тарас", "Ь", "Ъ",
  // Arabic
  "ألف ليلة وليلة", "الأمير", "أمير", "بيت", "كتاب", "محفوظ، نجيب", "ياسمين", "إبراهيم", "آدم", "ابراهيم",
  // Hebrew
  "אהבה", "בית", "שלום", "תל אביב", "עוז, עמוס", "גרוסמן, דוד", "ירושלים",
  // Chinese
  "三体", "红楼梦", "紅樓夢", "西游记", "西遊記", "水浒传", "刘慈欣", "劉慈欣", "鲁迅", "魯迅", "一", "二", "十", "阿Q正传", "中国", "中國", "张爱玲", "張愛玲", "长恨歌", "长", "長",
  // Japanese
  "ノルウェイの森", "こころ", "ココロ", "雪国", "村上春樹", "むらかみはるき", "ムラカミハルキ", "あ", "ア", "ぁ", "か", "が", "カ", "ガ", "東京", "とうきょう", "トウキョウ", "夏目漱石", "ハリー・ポッター", "ハリーポッター",
  // Korean
  "채식주의자", "소년이 온다", "한강", "가", "나", "다", "까", "한국", "서울", "김영하", "ㄱ",
];

/** Each name, and the same with a number after it ("Tome 2", "Tome 10"…), once each. */
function names() {
  const out = new Set(BASES);
  // (every name first, then each with a number: the thousand hold every script)
  for (const n of [2, 10, 1, 11]) for (const base of BASES) out.add(base ? `${base} ${n}` : `${n}`);
  return [...out];
}

const all = names().slice(0, 1000);
const orders = {};
for (const language of LANGUAGES) {
  const collator = new Intl.Collator(language, { sensitivity: "base", numeric: true });
  // (Array.prototype.sort keeps equal names in the order they come: the first first)
  const order = all.map((_, i) => i).sort((a, b) => collator.compare(all[a], all[b]));
  const ties = order.map((i, k) => (k > 0 && collator.compare(all[order[k - 1]], all[i]) === 0 ? "1" : "0")).join("");
  orders[language] = { order, ties };
}
const out = fileURLToPath(new URL("../src-tauri/src/folder/order_names.json", import.meta.url));
writeFileSync(out, `${JSON.stringify({ icu: process.versions.icu, cldr: process.versions.cldr, node: process.version, names: all, orders })}\n`);
console.log(`${all.length} names in ${LANGUAGES.length} languages: ${out}`);
