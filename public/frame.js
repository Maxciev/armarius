// The frame of the window (the column, the page's ground) in the colours of the theme last shown,
// read before the window's script and its styles have come: see `index.html` and `src/frame.ts`,
// which keeps it under "armarius.frame". A file of its own and not a script in the page: the
// application's content security policy lets in the scripts of its own files only.
(function () {
  try {
    var root = document.documentElement;
    // the language last chosen: its direction puts the column on its side
    var language = localStorage.getItem("armarius.language");
    if (language) root.lang = language;
    if (language === "ar" || language === "he") root.dir = "rtl";
    var frame = JSON.parse(localStorage.getItem("armarius.frame") || "null");
    if (!frame) return;
    if (frame.bg && frame.column) {
      root.style.setProperty("--bg", frame.bg);
      root.style.setProperty("--sidebar", frame.column);
      if (frame.ink) root.style.setProperty("--ink", frame.ink);
      root.style.setProperty("color-scheme", frame.dark ? "dark" : "light");
    }
    if (frame.evening) root.dataset.evening = "on";
  } catch (e) {
    // nothing kept, or nothing readable: the plain frame
  }
})();
