// Three themes' files of version 2, each drawn value by value and of none of the three dresses, two for the
// light and one for the dark. They were made through the connector's tools by a script in an assistant's
// place (session C9, `scripts/connector-run.mjs`), and are kept here as what the format's tests are run on.

/** A plant's label on a sheet of a herbarium: hollow corners, mounts, titles between two lines. */
const HERBARIUM = {
  armariusTheme: 2,
  name: "Herbarium",
  dark: false,
  colors: {
    bg: "#f4efdf",
    surface: "#fbf8ee",
    surface2: "#ece5cf",
    sidebar: "#e6dfc6",
    sidebarInk: "#24301f",
    ink: "#24301f",
    muted: "#55604a",
    line: "#d8d0b4",
    lineStrong: "#7d8a64",
    accent: "#39602f",
    accentInk: "#ffffff",
  },
  texture: { sidebar: "paper", sidebarStrength: 0.35, page: "paper", pageStrength: 0.25 },
  furniture: "light",
  shape: { text: "hyperlegible", titles: "garamond", radius: [2, 4, 8] },
  corners: { shape: "scoop", sizes: [6, 14, 18] },
  frames: { weight: 1 },
  column: { entries: "underlined", rule: "ruled" },
  titles: { size: 42, book: 34, rule: "ornament" },
  covers: { frame: "mount", row: "line" },
  panels: { frame: "inlaid", title: "centred", shadow: "flat" },
  buttons: { corners: "four", size: 6, edge: "line", chosen: "accent" },
  fields: { frame: "underlined", progress: "squares" },
  paper: "cream",
};

/** A printed poster: thick black lines, red, hard shadows, very large capitals. */
const POSTER = {
  armariusTheme: 2,
  name: "Poster",
  dark: false,
  colors: {
    bg: "#f3f1ea",
    surface: "#ffffff",
    surface2: "#e9e6db",
    sidebar: "#a31d13",
    sidebarInk: "#ffffff",
    ink: "#141414",
    muted: "#4c4a45",
    line: "#d2cfc4",
    lineStrong: "#141414",
    accent: "#b8231a",
    accentInk: "#ffffff",
  },
  furniture: "light",
  shape: { text: "system", titles: "hyperlegible", radius: [0, 0, 0] },
  frames: { weight: 3 },
  window: { layout: "apart", gap: 14, frame: "line" },
  corners: { shape: "round", sizes: [0, 0, 0] },
  column: { entries: "slabs", rule: "hatched" },
  titles: { size: 44, book: 36, weight: "bold", case: "heads", tracking: 0.01, rule: "line" },
  covers: { frame: "line", row: "line" },
  panels: { frame: "box", title: "slab", shadow: "printed" },
  buttons: { corners: "four", size: 0, case: "capitals", tracking: 0.04, face: "titles", edge: "line", chosen: "accent", main: "printed" },
  fields: { frame: "box", progress: "hatched" },
  darkColumn: { sidebar: "#141414", sidebarInk: "#ffffff" },
};

/** A grand hotel at night: stepped corners, gold in double lines, wide capitals. */
const HOTEL = {
  armariusTheme: 2,
  name: "Grand Hotel",
  dark: true,
  colors: {
    bg: "#0c1f1c",
    surface: "#12302b",
    surface2: "#1a3f39",
    sidebar: "#081614",
    sidebarInk: "#f3e9cf",
    ink: "#f3e9cf",
    muted: "#b9b697",
    line: "#1f4840",
    lineStrong: "#a5854a",
    accent: "#e0b660",
    accentInk: "#1c1404",
  },
  furniture: "light",
  scene: { kind: "arcade", line: "#14332e", light: "#1b433c" },
  marks: { lamp: "#f0d490" },
  shape: { text: "hyperlegible", titles: "caslon", radius: [2, 4, 6] },
  corners: { shape: "notch", sizes: [5, 9, 16] },
  window: { layout: "apart", gap: 12, frame: "double" },
  column: { entries: "framed", rule: "ruled" },
  titles: { size: 32, book: 28, weight: "light", case: "capitals", tracking: 0.06, apart: 0.16, rule: "double" },
  covers: { frame: "double", row: "dashes" },
  panels: { frame: "inlaid", title: "centred", shadow: "flat" },
  buttons: { corners: "four", size: 5, case: "capitals", tracking: 0.05, text: "small", edge: "line", chosen: "lamp" },
  fields: { frame: "cut", tick: "lamp", progress: "segments" },
  motion: "light",
  paper: "night",
};

export const MADE = [HERBARIUM, POSTER, HOTEL];
