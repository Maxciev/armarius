import { useContext, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { Offer, UnitResult, Volume } from "../types";
import { BuyContext, type SeriesBuyInfo } from "../buyContext";
import { appleLink, buyPlan, sortLinks, type StoreLink } from "../stores";

interface Props {
  unit: UnitResult;
  volume: Volume;
}

type AppleState = { state: "loading" } | { state: "none" } | { state: "ok"; offer: Offer };

/** The stores where a missing book can be bought, with what is known about DRM. */
export function BuyPanel({ unit, volume }: Props) {
  const { t, i18n } = useTranslation();
  const context = useContext(BuyContext);
  // the series' main authors and language, asked when the panel opens
  const [info, setInfo] = useState<SeriesBuyInfo | null>(null);
  useEffect(() => {
    let live = true;
    context.series(unit.series).then(
      (found) => live && setInfo(found),
      () => live && setInfo({ authors: [], language: null }),
    );
    return () => {
      live = false;
    };
  }, [context, unit.series]);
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
  const [apple, setApple] = useState<AppleState>({ state: "loading" });

  const known = info !== null;
  useEffect(() => {
    // (asked once the series' authors are known)
    if (!known) return;
    let live = true;
    const authors = authorKey ? authorKey.split("\u0000") : [];
    invoke<Offer | null>("apple_offer", { title: volume.title, authors, storefront: plan.appleStorefront })
      .then((offer) => live && setApple(offer ? { state: "ok", offer } : { state: "none" }))
      // (Apple Books is one store among those offered: unasked, it is simply not among them)
      .catch(() => live && setApple({ state: "none" }));
    return () => {
      live = false;
    };
  }, [known, volume.title, authorKey, plan.appleStorefront]);

  const links: StoreLink[] = sortLinks(apple.state === "ok" ? [...plan.links, appleLink(apple.offer.url, plan.policy)] : plan.links, context.preferredStore);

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
          <li key={link.id} className="store">
            <span className="store-main">
              <span className="store-name">{link.name}</span>
              <span className="store-meta">
                {link.drm === "free" ? <span className="badge-ok">{t("buy.drmFree")}</span> : null}
                {link.drm === "watermark" ? <span className="badge-ok">{t("buy.watermark")}</span> : null}
                <span>{delivery(link)}</span>
                {link.id === "apple" && apple.state === "ok" && apple.offer.formattedPrice ? <span>· {apple.offer.formattedPrice}</span> : null}
                {link.affiliate ? <span className="badge-affiliate">{t("buy.affiliate")}</span> : null}
              </span>
            </span>
            <button type="button" className="secondary" onClick={() => openUrl(link.url)}>
              {t("buy.openStore")}
            </button>
          </li>
        ))}
        {apple.state === "loading" ? <li className="store muted">{t("buy.lookingApple")}</li> : null}
      </ul>
    </div>
  );
}
