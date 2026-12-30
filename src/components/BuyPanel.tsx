import { useContext, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { Offer } from "../types";
import { BuyContext, type SeriesBuyInfo } from "../buyContext";
import { appleLink, buyPlan, sortLinks, type StoreLink } from "../stores";

interface Props {
  /** A missing volume, or a book an assistant proposed. */
  volume: { title: string; publisher?: string | null; isbn?: string | null };
  /** For a volume of the library's series: its authors and its language are asked of the index. */
  series?: string;
  /** For a book of no series here: its authors and its language, as they are known. */
  known?: SeriesBuyInfo;
}

/** The stores where a missing book can be bought, with what is known about DRM. */
export function BuyPanel({ volume, series, known: given }: Props) {
  const { t, i18n } = useTranslation();
  const context = useContext(BuyContext);
  // the series' main authors and language, asked when the panel opens
  const [asked, setAsked] = useState<SeriesBuyInfo | null>(null);
  useEffect(() => {
    if (series === undefined) return;
    let live = true;
    context.series(series).then(
      (found) => live && setAsked(found),
      () => live && setAsked({ authors: [], language: null }),
    );
    return () => {
      live = false;
    };
  }, [context, series]);
  const info = given ?? asked;
  const language = info?.language ?? null;
  // A stable key, so that the effect below runs once per book and not on every render.
  const authorKey = (info?.authors ?? []).join("\u0000");
  const plan = useMemo(
    () =>
      buyPlan(
        { title: volume.title, authors: authorKey ? authorKey.split("\u0000") : [], language, publisher: volume.publisher, isbn: volume.isbn },
        { preferred: context.preferredStore, interfaceLanguage: i18n.language },
      ),
    [volume, authorKey, language, context.preferredStore, i18n.language],
  );
  // what each of Apple's stores answered: an offer, or null when it does not have the book
  const [offers, setOffers] = useState<Record<string, Offer | null>>({});

  const known = info !== null;
  // (a stable key, as above)
  const storefronts = plan.appleStorefronts.join(",");
  useEffect(() => {
    // (asked once the series' authors are known)
    if (!known) return;
    let live = true;
    const authors = authorKey ? authorKey.split("\u0000") : [];
    for (const storefront of storefronts.split(",")) {
      const answered = (offer: Offer | null) => live && setOffers((known) => ({ ...known, [storefront]: offer }));
      invoke<Offer | null>("apple_offer", { title: volume.title, authors, storefront })
        .then(answered)
        // (Apple Books is one store among those offered: unasked, it is simply not among them)
        .catch(() => answered(null));
    }
    return () => {
      live = false;
    };
  }, [known, volume.title, authorKey, storefronts]);

  const apple = plan.appleStorefronts.flatMap((storefront) => {
    const offer = offers[storefront];
    return offer ? [appleLink(offer, storefront, plan)] : [];
  });
  const links: StoreLink[] = sortLinks([...plan.links, ...apple], context.preferredStore);

  const delivery = (link: StoreLink) => {
    if (link.id === "apple") return t("buy.staysInApple");
    if (link.id === "amazon") return link.delivery === "file" ? t("buy.kindleEpub") : t("buy.staysInKindle");
    if (link.delivery === "app") return t("buy.staysInApp", { store: "Bookshop.org" });
    // Without a known DRM-free policy the EPUB may be locked (Adobe DRM).
    return link.drm === "unknown" ? t("buy.epubMaybeDrm") : t("buy.fileInLibrary");
  };

  return (
    <div className="buy-panel">
      {/* Said once, before the list, as soon as one of its links pays Armarius. */}
      {links.some((link) => link.affiliate) ? (
        <p className="buy-support">
          <strong>{t("buy.supportLead")}</strong> {t("buy.supportText")}
        </p>
      ) : null}
      {plan.policy ? (
        <p className="buy-policy">
          {t(plan.policy.drm === "watermark" ? "buy.policyWatermark" : "buy.policyFree", { publisher: volume.publisher })}{" "}
          <button type="button" className="link small" onClick={() => openUrl(plan.policy!.source)}>
            {t("buy.source")}
          </button>
        </p>
      ) : (
        <p className="muted">{t("buy.checkPage")}</p>
      )}
      <ul className="stores">
        {links.map((link) => (
          <li key={link.name} className="store">
            <span className="store-main">
              <span className="store-name">{link.name}</span>
              <span className="store-meta">
                {link.drm === "free" ? <span className="badge-ok">{t("buy.drmFree")}</span> : null}
                {link.drm === "watermark" ? <span className="badge-ok">{t("buy.watermark")}</span> : null}
                <span>{delivery(link)}</span>
                {link.price ? <span>· {link.price}</span> : null}
                {link.affiliate ? <span className="badge-affiliate">{t("buy.affiliate")}</span> : null}
              </span>
            </span>
            <button type="button" className="secondary" onClick={() => openUrl(link.url)}>
              {t("buy.openStore")}
            </button>
          </li>
        ))}
        {plan.appleStorefronts.some((storefront) => offers[storefront] === undefined) ? <li className="store muted">{t("buy.lookingApple")}</li> : null}
      </ul>
    </div>
  );
}
