// The made-up books of the guide's pictures (armarius.app/guide, session 74): invented titles by
// invented authors, in English or in French, each a real EPUB of a few pages with its details and
// a cover drawn here. Nothing in them comes from a book that exists: the pictures are public.
// Used by `guide.mjs`.

import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { crc32, deflateRawSync } from "node:zlib";

const PERRIGAN = "Maud Perrigan";
const VARNHOLM = "Edith Varnholm";
const HALLOWAY = "Oren Halloway";
const MARCHETTI = "Ines Marchetti";
const QUELL = "Tomas Quell";
const FERRANDIER = "Lucie Ferrandier";
const THORNEBURY = "Silas Thornebury";

const LAMPS = { en: "The Lamplighters of Harrow Quay", fr: "Les Allumeurs de Harrow Quay", de: "Die Laternenanzünder von Harrow Quay", es: "Los faroleros de Harrow Quay" };
const MAPS = { en: "The Paper Meridian", fr: "Le Méridien de papier", de: "Der papierne Meridian", es: "El meridiano de papel" };
const BELLAMY = { en: "Inspector Bellamy", fr: "Les Enquêtes de Bellamy", de: "Inspektor Bellamy ermittelt", es: "Los casos de Bellamy" };

const FANTASY = { en: "Fantasy", fr: "Fantastique", de: "Fantasy", es: "Fantasía" };
const CRIME = { en: "Crime", fr: "Policier", de: "Krimi", es: "Novela policíaca" };
const SEA = { en: "Sea", fr: "Mer", de: "Meer", es: "Mar" };
const NOVEL = { en: "Novel", fr: "Roman", de: "Roman", es: "Novela" };
const TRAVEL = { en: "Travel", fr: "Voyage", de: "Reise", es: "Viajes" };
const STORIES = { en: "Short stories", fr: "Nouvelles", de: "Erzählungen", es: "Relatos" };

/** title, author, series and number, year, tags, the cover's drawing and its three colours. */
const BOOKS = [
  [
    { en: "The Last Lamp on the Quay", fr: "La Dernière Lampe du quai", de: "Die letzte Lampe am Kai", es: "La última lámpara del muelle" },
    PERRIGAN,
    [LAMPS, 1],
    2011,
    [FANTASY, SEA],
    ["lamp", "#15293b", "#f2b84b", "#f6ead2"],
  ],
  [{ en: "Salt and Paraffin", fr: "Le Sel et le Pétrole", de: "Salz und Petroleum", es: "Sal y queroseno" }, PERRIGAN, [LAMPS, 2], 2012, [FANTASY, SEA], ["waves", "#1f4a4f", "#e9d8a6", "#fbf5e4"]],
  [
    { en: "A Winter Without Ships", fr: "Un hiver sans navires", de: "Ein Winter ohne Schiffe", es: "Un invierno sin barcos" },
    PERRIGAN,
    [LAMPS, 3],
    2014,
    [FANTASY, SEA],
    ["moon", "#2c3654", "#dfe6ee", "#ffffff"],
  ],
  [{ en: "The Harbour Ledger", fr: "Le Registre du port", de: "Das Hafenregister", es: "El registro del puerto" }, PERRIGAN, [LAMPS, 4], 2016, [FANTASY], ["stripes", "#7a2e2a", "#e8c39e", "#fff4e6"]],
  [
    { en: "What the Tide Keeps", fr: "Ce que garde la marée", de: "Was die Flut behält", es: "Lo que guarda la marea" },
    PERRIGAN,
    [LAMPS, 5],
    2019,
    [FANTASY, SEA],
    ["waves", "#3a2f4d", "#c9a7c7", "#f6edf6"],
  ],
  [
    { en: "The Unfinished Map", fr: "La Carte inachevée", de: "Die unvollendete Karte", es: "El mapa inacabado" },
    VARNHOLM,
    [MAPS, 1],
    2006,
    [TRAVEL, NOVEL],
    ["contours", "#e9dfc8", "#a4552f", "#3a2a1c"],
  ],
  [{ en: "North of the Paper", fr: "Au nord du papier", de: "Nördlich des Papiers", es: "Al norte del papel" }, VARNHOLM, [MAPS, 2], 2008, [TRAVEL, NOVEL], ["hills", "#cfdcd8", "#3d6b66", "#17302e"]],
  [
    { en: "The Ink Passage", fr: "Le Passage de l’encre", de: "Die Tintenpassage", es: "El paso de la tinta" },
    VARNHOLM,
    [MAPS, 3],
    2010,
    [TRAVEL, NOVEL],
    ["contours", "#22384a", "#8fb6c9", "#eef5f8"],
  ],
  [
    { en: "Murder at the Weighbridge", fr: "Meurtre au pont-bascule", de: "Mord an der Brückenwaage", es: "Asesinato en la báscula" },
    HALLOWAY,
    [BELLAMY, 1],
    1998,
    [CRIME],
    ["window", "#e2b33c", "#1d1d1b", "#1d1d1b"],
  ],
  [
    { en: "The Clockmender’s Alibi", fr: "L’Alibi du rhabilleur", de: "Das Alibi des Uhrenflickers", es: "La coartada del relojero" },
    HALLOWAY,
    [BELLAMY, 2],
    1999,
    [CRIME],
    ["clock", "#b23a2e", "#f3e3c8", "#fff7ea"],
  ],
  [
    { en: "Seven Wet Umbrellas", fr: "Sept parapluies mouillés", de: "Sieben nasse Regenschirme", es: "Siete paraguas mojados" },
    HALLOWAY,
    [BELLAMY, 3],
    2001,
    [CRIME],
    ["umbrellas", "#2f5d73", "#f0a35e", "#fdf3e7"],
  ],
  [
    { en: "The Beekeeper of Low Street", fr: "L’Apicultrice de la rue Basse", de: "Die Imkerin der Unteren Gasse", es: "La apicultora de la calle Baja" },
    MARCHETTI,
    null,
    2015,
    // (none in German and Spanish: Armarius knows the genres by their English and French names, and
    // would propose to take the others away, in the table where only the date is to change)
    [{ en: "Historical Fiction", fr: "Roman historique" }],
    ["hexagons", "#f3c34d", "#6b3f12", "#3b2208"],
  ],
  [
    { en: "An Orchard in the Fog", fr: "Un verger dans la brume", de: "Ein Obstgarten im Nebel", es: "Un huerto en la niebla" },
    MARCHETTI,
    null,
    2018,
    [NOVEL],
    ["trees", "#d8ddd2", "#55704f", "#22331f"],
  ],
  [
    { en: "Bread, Smoke and Violins", fr: "Pain, fumée et violons", de: "Brot, Rauch und Geigen", es: "Pan, humo y violines" },
    MARCHETTI,
    null,
    2021,
    [STORIES],
    ["stripes", "#40312b", "#d98e4a", "#fbeedd"],
  ],
  [{ en: "The Quiet Observatory", fr: "L’Observatoire silencieux", de: "Die stille Sternwarte", es: "El observatorio callado" }, QUELL, null, 2003, [NOVEL], ["moon", "#101a2e", "#f0d58a", "#f8f0da"]],
  [
    { en: "Forty Stations to the Sea", fr: "Quarante gares avant la mer", de: "Vierzig Bahnhöfe bis zum Meer", es: "Cuarenta estaciones hasta el mar" },
    QUELL,
    null,
    2007,
    [TRAVEL],
    ["rails", "#e6e0d2", "#1f5c57", "#1c2b2a"],
  ],
  [{ en: "The Glass Orchardist", fr: "Le Jardinier de verre", de: "Der Gärtner aus Glas", es: "El jardinero de vidrio" }, QUELL, null, 2013, [STORIES], ["window", "#4d7c6b", "#e8f1e4", "#f8fcf5"]],
  [
    { en: "A Field Guide to Attics", fr: "Petit guide des greniers", de: "Kleiner Führer der Dachböden", es: "Pequeña guía de desvanes" },
    FERRANDIER,
    null,
    2017,
    [TRAVEL, STORIES],
    ["roofs", "#c96f4a", "#f7e6cf", "#fff8ee"],
  ],
  [
    { en: "Letters from a Closed Station", fr: "Lettres d’une gare fermée", de: "Briefe aus einem stillgelegten Bahnhof", es: "Cartas desde una estación cerrada" },
    FERRANDIER,
    null,
    2020,
    [NOVEL],
    ["rails", "#53354a", "#e7b9a4", "#fdeee7"],
  ],
  [{ en: "The Snow Tuner", fr: "L’Accordeur de neige", de: "Der Schneestimmer", es: "El afinador de nieve" }, FERRANDIER, null, 2022, [NOVEL], ["hills", "#e8eef4", "#4a6c94", "#1b2e45"]],
  [
    { en: "The House with Two Weathers", fr: "La Maison aux deux saisons", de: "Das Haus mit zwei Wettern", es: "La casa de los dos climas" },
    THORNEBURY,
    null,
    1994,
    [FANTASY],
    ["roofs", "#22453a", "#e6c65a", "#f9f3dc"],
  ],
  [
    { en: "A Bell Under the Lake", fr: "Une cloche sous le lac", de: "Eine Glocke unter dem See", es: "Una campana bajo el lago" },
    THORNEBURY,
    null,
    1996,
    [FANTASY],
    ["waves", "#0f3b57", "#7fc1c9", "#eefafb"],
  ],
  // (the two last are the ones added by hand, and found on the e-reader only)
  [
    { en: "The Umbrella Orchestra", fr: "L’Orchestre des parapluies", de: "Das Orchester der Schirme", es: "La orquesta de los paraguas" },
    MARCHETTI,
    null,
    2023,
    [STORIES],
    ["umbrellas", "#f2e4d0", "#a33b55", "#40131f"],
  ],
  [
    { en: "The Night Ferry to Sorrel", fr: "Le Bac de nuit pour Sorrel", de: "Die Nachtfähre nach Sorrel", es: "El transbordador nocturno a Sorrel" },
    QUELL,
    null,
    2009,
    [TRAVEL],
    ["lamp", "#33254a", "#f39a6b", "#fdeee4"],
  ],
];

const SUMMARY = {
  en: (title, author) =>
    `<p>In “${title}”, ${author} follows a handful of stubborn people through one long season, a house that will not stay shut, and a promise made too quickly.</p><p>A made-up book, written for the pictures of Armarius’s guide.</p>`,
  fr: (title, author) =>
    `<p>Dans « ${title} », ${author} suit une poignée d’obstinés le temps d’une longue saison, une maison qui refuse de rester fermée et une promesse faite trop vite.</p><p>Un livre inventé, écrit pour les images du guide d’Armarius.</p>`,
  de: (title, author) =>
    `<p>In „${title}“ begleitet ${author} eine Handvoll eigensinniger Menschen durch eine lange Jahreszeit, dazu ein Haus, das nicht geschlossen bleiben will, und ein zu schnell gegebenes Versprechen.</p><p>Ein erfundenes Buch, geschrieben für die Bilder der Anleitung von Armarius.</p>`,
  es: (title, author) =>
    `<p>En «${title}», ${author} sigue a un puñado de personas obstinadas durante una larga temporada, una casa que no quiere quedarse cerrada y una promesa hecha demasiado deprisa.</p><p>Un libro inventado, escrito para las imágenes de la guía de Armarius.</p>`,
};
const PUBLISHER = { en: "Tern & Anchor", fr: "Éditions de la Sterne", de: "Verlag Seeschwalbe", es: "Ediciones del Charrán" };
const TEXT = {
  en: "The lamp was still burning when she came down to the water. Nobody had asked for it to be lit, and nobody, that evening, thought of putting it out. She sat on the lowest step, opened the book on her knees, and waited for the first boat to say which way the wind had turned.",
  fr: "La lampe brûlait encore quand elle descendit vers l’eau. Personne n’avait demandé qu’on l’allume, et personne, ce soir-là, ne songeait à l’éteindre. Elle s’assit sur la dernière marche, ouvrit le livre sur ses genoux et attendit que le premier bateau dise de quel côté le vent avait tourné.",
  de: "Die Lampe brannte noch, als sie zum Wasser hinunterkam. Niemand hatte darum gebeten, sie anzuzünden, und niemand dachte an diesem Abend daran, sie zu löschen. Sie setzte sich auf die unterste Stufe, schlug das Buch auf ihren Knien auf und wartete, bis das erste Boot verriet, wohin der Wind gedreht hatte.",
  es: "La lámpara seguía encendida cuando ella bajó hasta el agua. Nadie había pedido que la encendieran y nadie, aquella noche, pensó en apagarla. Se sentó en el último peldaño, abrió el libro sobre las rodillas y esperó a que el primer barco dijera hacia dónde había girado el viento.",
};

const escape = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** The books in one language, in a form both an EPUB and calibre can be made from. */
export function books(lang) {
  return BOOKS.map(([title, author, series, year, tags, cover], i) => ({
    title: title[lang],
    author,
    authorSort: author.replace(/^(.*) (\S+)$/, "$2, $1"),
    series: series ? { name: series[0][lang], index: series[1] } : null,
    year,
    tags: tags.map((t) => t[lang]).filter(Boolean),
    publisher: PUBLISHER[lang],
    language: lang,
    summary: SUMMARY[lang](title[lang], author),
    id: `00000000-0000-4000-8000-0000000074${String(i).padStart(2, "0")}`,
    text: TEXT[lang],
    // (the one the run organizes: under 17,500 words, Armarius would propose the tag "Short Story")
    long: title.en === "The Beekeeper of Low Street",
    cover,
  }));
}

/** The name of a file, as a person would name it. */
export const fileName = (book) => `${book.title.replace(/[\\/:*?"<>|]/g, "")} - ${book.author}.epub`;

// ---------------------------------------------------------------- Covers

/** What is drawn on a cover, in a box of 800 by 1,200. */
function drawing(kind, ink, ground) {
  const of = (n, f) => Array.from({ length: n }, (_, i) => f(i)).join("");
  switch (kind) {
    case "lamp":
      return `<circle cx="400" cy="560" r="250" fill="${ink}" opacity=".18"/><circle cx="400" cy="560" r="150" fill="${ink}" opacity=".35"/><path d="M340 470h120l26 170H314z" fill="${ink}"/><path d="M360 430h80v40h-80zM300 640h200v26H300zM388 666h24v434h-24z" fill="${ink}"/>`;
    case "waves":
      return of(9, (i) => `<path d="M-60 ${520 + i * 78}q115 -90 230 0t230 0t230 0t230 0" fill="none" stroke="${ink}" stroke-width="${10 + i * 3}" opacity="${0.35 + i * 0.07}"/>`);
    case "moon":
      return `<circle cx="400" cy="610" r="190" fill="${ink}"/><circle cx="470" cy="560" r="170" fill="${ground}"/>${of(26, (i) => `<circle cx="${(i * 197) % 800}" cy="${430 + ((i * 131) % 640)}" r="${3 + (i % 3) * 2}" fill="${ink}" opacity=".8"/>`)}`;
    case "stripes":
      return of(7, (i) => `<rect x="${70 + i * 98}" y="${470 + ((i * 83) % 190)}" width="58" height="800" fill="${ink}" opacity="${0.45 + (i % 4) * 0.16}"/>`);
    case "contours":
      return of(
        9,
        (i) =>
          `<path d="M${400 - 40 * i - 40} 760c${-10 - i * 6} ${-60 - i * 34} ${60 + i * 26} ${-80 - i * 30} ${110 + i * 44} ${-50 - i * 22}s${70 + i * 30} ${120 + i * 40} ${-10 + i * 2} ${170 + i * 44}s${-90 - i * 38} ${-20 - i * 4} ${-100 - i * 46} ${-120 - i * 22}z" fill="none" stroke="${ink}" stroke-width="7" opacity="${1 - i * 0.07}"/>`,
      );
    case "hills":
      return `<circle cx="560" cy="560" r="80" fill="${ink}" opacity=".5"/><path d="M0 860q200 -190 420 -40t380 -60v440H0z" fill="${ink}" opacity=".4"/><path d="M0 970q240 -170 460 -30t340 -30v290H0z" fill="${ink}" opacity=".7"/><path d="M0 1080q180 -90 400 -20t400 -30v170H0z" fill="${ink}"/>`;
    case "window":
      return `<rect x="230" y="450" width="340" height="560" rx="170" fill="${ink}"/>${of(3, (i) => `<rect x="${300 + i * 70}" y="560" width="50" height="${i === 1 ? 380 : 300}" fill="${ground}" opacity="${0.9 - i * 0.2}"/>`)}`;
    case "clock":
      return `<circle cx="400" cy="730" r="250" fill="none" stroke="${ink}" stroke-width="22"/>${of(12, (i) => `<rect x="394" y="500" width="12" height="${i % 3 ? 26 : 50}" fill="${ink}" transform="rotate(${i * 30} 400 730)"/>`)}<path d="M400 730V570M400 730l120 70" stroke="${ink}" stroke-width="20" stroke-linecap="round"/>`;
    case "umbrellas":
      return of(7, (i) => {
        const [x, y] = [150 + (i % 3) * 250 - (i > 5 ? -250 : 0), 560 + Math.floor(i / 3) * 210];
        return `<g transform="translate(${x} ${y})"><path d="M-95 0a95 95 0 0 1 190 0z" fill="${ink}" opacity="${0.65 + (i % 3) * 0.17}"/><path d="M0 0v90a18 18 0 0 0 36 0" fill="none" stroke="${ink}" stroke-width="9"/></g>`;
      });
    case "hexagons":
      return of(19, (i) => {
        const row = Math.floor(i / 4);
        const [x, y] = [130 + (i % 4) * 180 + (row % 2) * 90, 510 + row * 156];
        return `<path transform="translate(${x} ${y})" d="M0 -92l80 46v92l-80 46l-80 -46v-92z" fill="${ink}" opacity="${[0.95, 0.35, 0.6, 0.2, 0.75][(i * 7) % 5]}"/>`;
      });
    case "trees":
      return of(8, (i) => {
        const [x, h] = [60 + i * 98, 230 + ((i * 97) % 260)];
        return `<g opacity="${0.35 + (i % 4) * 0.2}"><rect x="${x - 6}" y="${1130 - h}" width="12" height="${h}" fill="${ink}"/><circle cx="${x}" cy="${1120 - h}" r="${70 + (i % 3) * 16}" fill="${ink}"/></g>`;
      });
    case "rails":
      return `<path d="M330 460L90 1200M470 460l240 740" stroke="${ink}" stroke-width="20"/>${of(9, (i) => `<rect x="${315 - i * i * 3.6 - i * 4}" y="${490 + i * i * 9}" width="${170 + i * i * 7.2 + i * 8}" height="${9 + i * 2.6}" fill="${ink}" opacity=".8"/>`)}`;
    default:
      return of(5, (i) => `<path d="M${-40 + i * 180} 1200V${800 - ((i * 113) % 210)}l110 -110l110 110V1200z" fill="${ink}" opacity="${0.45 + (i % 3) * 0.24}"/>`);
  }
}

/** The page of one cover, 800 by 1,200. */
export function coverPage(book) {
  const [kind, ground, ink, letters] = book.cover;
  const size = book.title.length > 26 ? 74 : book.title.length > 18 ? 84 : 94;
  return `<!doctype html><meta charset="utf-8"><style>
html,body{margin:0;background:${ground}}
main{position:relative;width:800px;height:1200px;overflow:hidden;color:${letters};font-family:Georgia,serif}
svg{position:absolute;inset:0}
h1{position:absolute;left:60px;right:60px;top:${book.series ? 128 : 96}px;margin:0;font:700 ${size}px/1.06 Georgia,serif;letter-spacing:-1px;text-wrap:balance}
p{position:absolute;left:62px;right:60px;margin:0;font:400 30px/1.2 "Segoe UI",sans-serif;letter-spacing:2px;text-transform:uppercase}
.series{top:74px;font-size:24px;opacity:.85}
.author{top:1112px;font-size:36px;font-weight:600;color:${letters};background:${ground};width:max-content;right:auto;left:0;padding:16px 34px 16px 62px}
</style><main><svg viewBox="0 0 800 1200" width="800" height="1200">${drawing(kind, ink, ground)}</svg>
${book.series ? `<p class="series">${escape(book.series.name)} · ${book.series.index}</p>` : ""}<h1>${escape(book.title)}</h1><p class="author">${escape(book.author)}</p></main>`;
}

// ---------------------------------------------------------------- EPUB

/** A zip of `files` ([name, bytes]), the first one stored as it is (an EPUB's `mimetype`). */
function zip(files) {
  const parts = [];
  const directory = [];
  let at = 0;
  files.forEach(([name, content], i) => {
    const raw = Buffer.from(content);
    const packed = i === 0 ? raw : deflateRawSync(raw);
    const named = Buffer.from(name);
    const head = Buffer.alloc(30);
    head.writeUInt32LE(0x04034b50, 0);
    head.writeUInt16LE(20, 4);
    head.writeUInt16LE(0x0800, 6);
    head.writeUInt16LE(i === 0 ? 0 : 8, 8);
    head.writeUInt16LE(0x5c21, 12); // 2026-01-01
    head.writeUInt32LE(crc32(raw), 14);
    head.writeUInt32LE(packed.length, 18);
    head.writeUInt32LE(raw.length, 22);
    head.writeUInt16LE(named.length, 26);
    const entry = Buffer.alloc(46);
    entry.writeUInt32LE(0x02014b50, 0);
    entry.writeUInt16LE(20, 4);
    head.copy(entry, 6, 4, 30);
    entry.writeUInt32LE(at, 42);
    directory.push(entry, named);
    parts.push(head, named, packed);
    at += 30 + named.length + packed.length;
  });
  const listed = Buffer.concat(directory);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(files.length, 8);
  end.writeUInt16LE(files.length, 10);
  end.writeUInt32LE(listed.length, 12);
  end.writeUInt32LE(at, 16);
  return Buffer.concat([...parts, listed, end]);
}

/** A whole EPUB: its details, its cover, a few chapters. */
export function epub(book, cover) {
  const chapters = [1, 2, 3];
  const page = (title, body) =>
    `<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml" xml:lang="${book.language}"><head><title>${escape(title)}</title></head><body>${body}</body></html>`;
  const series = book.series ? `<meta name="calibre:series" content="${escape(book.series.name)}"/><meta name="calibre:series_index" content="${book.series.index}"/>` : "";
  const opf = `<?xml version="1.0" encoding="utf-8"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf"><dc:identifier id="id" opf:scheme="uuid">${book.id}</dc:identifier><dc:title>${escape(book.title)}</dc:title><dc:creator opf:role="aut" opf:file-as="${escape(book.authorSort)}">${escape(book.author)}</dc:creator><dc:language>${book.language}</dc:language><dc:date>${book.year}-03-01</dc:date><dc:publisher>${escape(book.publisher)}</dc:publisher><dc:description>${escape(book.summary)}</dc:description>${book.tags.map((t) => `<dc:subject>${escape(t)}</dc:subject>`).join("")}${series}<meta name="cover" content="cover"/></metadata><manifest><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/><item id="cover" href="cover.jpg" media-type="image/jpeg"/>${chapters.map((n) => `<item id="c${n}" href="c${n}.xhtml" media-type="application/xhtml+xml"/>`).join("")}</manifest><spine toc="ncx">${chapters.map((n) => `<itemref idref="c${n}"/>`).join("")}</spine></package>`;
  return zip([
    ["mimetype", "application/epub+zip"],
    [
      "META-INF/container.xml",
      `<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>`,
    ],
    ["content.opf", opf],
    [
      "toc.ncx",
      `<?xml version="1.0" encoding="utf-8"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head><meta name="dtb:uid" content="${book.id}"/></head><docTitle><text>${escape(book.title)}</text></docTitle><navMap>${chapters.map((n) => `<navPoint id="n${n}" playOrder="${n}"><navLabel><text>${n}</text></navLabel><content src="c${n}.xhtml"/></navPoint>`).join("")}</navMap></ncx>`,
    ],
    ["cover.jpg", cover],
    ...chapters.map((n) => [`c${n}.xhtml`, page(`${n}`, `<h2>${n}</h2>${`<p>${escape(book.text)}</p>`.repeat(book.long ? 400 : 12)}`)]),
  ]);
}

/**
 * The books' covers and files written under `to` (`covers/<n>.jpg`, `files/<name>.epub`), the
 * covers drawn by `draw(html)`, which gives a JPEG of 800 by 1,200. Gives the books, each with
 * the paths of its two files.
 */
export async function makeBooks(lang, to, draw) {
  const made = [];
  for (const [i, book] of books(lang).entries()) {
    const cover = join(to, "covers", `${String(i).padStart(2, "0")}.jpg`);
    const file = join(to, "files", fileName(book));
    for (const path of [cover, file]) mkdirSync(dirname(path), { recursive: true });
    const jpeg = await draw(coverPage(book));
    writeFileSync(cover, jpeg);
    writeFileSync(file, epub(book, jpeg));
    made.push({ ...book, coverFile: cover, file });
  }
  return made;
}
