// Publishers known to sell their ebooks without DRM, in every store. Whether a book
// has DRM is the publisher's decision: this is the only reliable signal available
// before buying, since no store exposes it through an API.
//
// Each entry cites its source. Add a publisher only with a source; Black Library,
// for example, is not listed because its policy could not be confirmed.

export interface PublisherPolicy {
  id: string;
  /** Normalized names (see normalizePublisher) that designate the publisher. */
  names: string[];
  /** "free": no DRM at all; "watermark": no DRM, but the file carries the buyer's mark. */
  drm: "free" | "watermark";
  source: string;
}

export const DRM_FREE_PUBLISHERS: PublisherPolicy[] = [
  {
    id: "tor",
    names: ["tor", "tor books", "tor teen", "tordotcom", "tor publishing group", "tor uk", "forge", "tor forge"],
    drm: "free",
    source: "https://reactormag.com/torforge-e-books-are-now-drm-free/",
  },
  { id: "baen", names: ["baen", "baen books", "baen publishing enterprises"], drm: "free", source: "https://en.wikipedia.org/wiki/Baen_Ebooks" },
  { id: "angry-robot", names: ["angry robot", "angry robot books"], drm: "free", source: "https://ebookfriendly.com/drm-free-ebooks-websites-online-sources-tips/" },
  { id: "belial", names: ["le belial", "belial"], drm: "free", source: "https://mnemoread.com/blog/drm-free-books-for-language-learners" },
  { id: "actusf", names: ["actusf", "actu sf", "editions actusf"], drm: "free", source: "https://mnemoread.com/blog/drm-free-books-for-language-learners" },
  { id: "bragelonne", names: ["bragelonne", "editions bragelonne"], drm: "watermark", source: "https://www.numilog.com/ResultatRecherche/bragelonne/521.Editeur" },
];

/** Lower case, no accents or punctuation, without "publishing", "inc."… */
export function normalizePublisher(name: string): string {
  return name
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[’'.,&/()-]+/g, " ")
    .replace(/\b(publishing|publishers|publisher|inc|llc|ltd|limited|group|press|editions?|editora)\b/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

export function publisherPolicy(name: string | null | undefined): PublisherPolicy | null {
  if (!name) return null;
  const wanted = normalizePublisher(name);
  if (!wanted) return null;
  return (
    DRM_FREE_PUBLISHERS.find((p) =>
      p.names.some((n) => {
        const candidate = normalizePublisher(n);
        return wanted === candidate || wanted.startsWith(`${candidate} `);
      }),
    ) ?? null
  );
}
