//! The reference scripts' own French sentences for each message code.
//!
//! Used for two things only: reading decisions written for those scripts (their `drop_flags` name
//! alerts by their text), and the check tool that compares the engine with them. The interface
//! never shows these sentences: it translates the codes.

use super::text::head;
use super::{Cover, Message, Source};
use serde_json::Value;

fn lang_name(code: &str) -> String {
    match code {
        "eng" => "anglais",
        "fra" => "français",
        "spa" => "espagnol",
        "deu" => "allemand",
        "ita" => "italien",
        "rus" => "russe",
        "pol" => "polonais",
        other => other,
    }
    .to_string()
}

fn source_name(code: &str) -> &str {
    match code {
        "apple" => "Apple",
        "hardcover" => "Hardcover",
        "gbooks" => "Google Books",
        "ol" => "Open Library",
        "calibre" => "étiquettes actuelles",
        other => other,
    }
}

fn strs(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// Number or text parameter as printed by the scripts.
fn p(msg: &Message, key: &str) -> String {
    match msg.params.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

pub fn render_source(source: &Source) -> String {
    source.iter().map(render).collect::<Vec<_>>().join(" + ")
}

pub fn render(msg: &Message) -> String {
    let p = |k: &str| p(msg, k);
    match msg.code.as_str() {
        "text" => p("text"),
        // sources
        "numberRemoved" => "numéro retiré du titre".into(),
        "fanficSeries" => "série à part pour les fanfictions (choix de Maxime)".into(),
        "sagaTimeline" => "frise de lecture Wookieepedia".into(),
        "isfdbSagaPlace" => format!("place dans toute la saga {} sur ISFDB : {} sur {}, dans l’ordre de parution", p("saga"), p("position"), p("total")),
        "noSeriesRule" => "hors série (choix de Maxime)".into(),
        "aiIdentShifted" => "identification IA (champs décalés à l’import)".into(),
        "aiIdent" => "identification IA".into(),
        "userChoice" => "choix de Maxime".into(),
        "isfdb" => "ISFDB".into(),
        "wookieepedia" => "Wookieepedia".into(),
        "openLibraryYear" => "Open Library (année seule)".into(),
        "openLibrary" => "Open Library".into(),
        "wikipedia" => "Wikipedia".into(),
        "wikipediaMonth" => "Wikipedia (mois)".into(),
        "hardcover" => "Hardcover".into(),
        "hardcoverVote" => format!("Hardcover + {} (ISFDB donne {})", p("agree"), p("isfdbYear")),
        "apple" => format!("Apple Books {}", p("store")),
        "googleBooks" => "Google Books".into(),
        "wookSummary" => "Wookieepedia (texte éditeur)".into(),
        "googleBooksCalibre" => "Google Books (via calibre)".into(),
        "tagsVote" => {
            let parts: Vec<String> = msg
                .params
                .get("tags")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|t| {
                            let names: Vec<String> = strs(t.get("sources")).iter().map(|s| source_name(s).to_string()).collect();
                            format!("{} ({})", t.get("tag").and_then(Value::as_str).unwrap_or(""), names.join(", "))
                        })
                        .collect()
                })
                .unwrap_or_default();
            format!("accord des sources : {}", parts.join("; "))
        }
        "languageText" => "langue reconnue sur le texte du livre".into(),
        "languageDeclared" => "langue déclarée dans le fichier".into(),
        // notes
        "sagaChronology" => {
            let era = p("era");
            format!("Chronologie de la saga : {}{}.", p("year"), if era.is_empty() { String::new() } else { format!(" ({era})") })
        }
        "shortOrNovella" => "Nouvelle ou novella.".into(),
        "unpublished" => "Texte non publié par un éditeur : ni résumé ni couverture à chercher.".into(),
        "juvenile" => "Roman jeunesse.".into(),
        "anthology" => "Recueil de nouvelles.".into(),
        "isfdbTitle" => format!("ISFDB l’enregistre sous le titre « {} ».", p("title")),
        "isfdbShortFiction" => "ISFDB le classe comme nouvelle (et non roman).".into(),
        "writingDateUnknown" => "Date d’écriture inconnue : la date actuelle est conservée.".into(),
        "dateFromWookieepedia" => "Absent de la base ISFDB : date de sortie relevée sur Wookieepedia.".into(),
        "originallyTitled" => format!("Publié à l’origine sous le titre « {} ».", p("title")),
        "standaloneShortFiction" => "Nouvelle publiée isolément (et non un roman).".into(),
        "dateVoted" => format!("Date : ISFDB donne {}, mais Hardcover et une autre source s’accordent sur {}.", p("isfdbYear"), p("year")),
        "yearConfirmedHc" => format!("Absent d’ISFDB ; année {} confirmée par Hardcover.", p("year")),
        "yearConfirmedHcOl" => format!("Absent d’ISFDB ; année {} confirmée par Hardcover et Open Library.", p("year")),
        "isbnMatchesApple" => format!("ISBN lu dans le fichier ({}) = édition Apple Books {}.", p("isbn"), p("store")),
        "languageMismatch" => {
            format!("Le fichier se déclare en {}, mais le texte est en {}.", strs(msg.params.get("declared")).iter().map(|c| lang_name(c)).collect::<Vec<_>>().join(", "), lang_name(&p("text")))
        }
        // alerts
        "aiPlacement" => format!("Placement dans l’ordre de lecture décidé par l’IA : {}", p("note")),
        "isfdbCycleRank" => format!("Rang dans le cycle : ISFDB donne {} (série « {} »), j’ai {}.", p("isfdb"), p("series"), p("mine")),
        "omnibus" => "Ce fichier est un omnibus (recueil de plusieurs romans).".into(),
        "notFoundSaga" => "Titre non trouvé sur ISFDB ni daté sur Wookieepedia : date à vérifier.".into(),
        "notInIsfdb" => "Titre absent de la bibliographie ISFDB de l’auteur ou de l’autrice : série et date à vérifier.".into(),
        "isfdbNotRead" => "ISFDB n’a pas répondu : série et date à vérifier.".into(),
        "wikiDateDiffers" => {
            let source: Source = msg.params.get("source").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
            format!("Date de 1re publication : {} donne {}, Wikipedia donne {} (« {} ») — à vérifier.", render_source(&source), p("year"), p("wikiYear"), p("raw"))
        }
        "hcRank" => format!("Rang dans la série : Hardcover donne {} (série « {} »), je propose {}.", p("position"), p("series"), p("mine")),
        "hcSeriesNoNumber" => format!("Série « {} », sans numéro, donnée par Hardcover seulement : à vérifier.", p("series")),
        "hcSeriesOnly" => format!("Série « {} » n° {} donnée par Hardcover seulement : à vérifier.", p("series"), p("position")),
        "hcDateDiffers" => format!("Date de 1re publication : la date actuelle donne {}, Hardcover donne {} — à vérifier.", p("year"), p("hcYear")),
        "isfdbHcDate" => format!("Date de 1re publication : ISFDB donne {}, Hardcover donne {} — à vérifier.", p("isfdbYear"), p("hcYear")),
        "noSummary" => "Aucun résumé éditeur trouvé.".into(),
        "hdScansOnly" => "Couvertures HD disponibles uniquement en numérisations de bibliothèque (qualité variable) : à choisir vous-même.".into(),
        "noHdBest" => format!("Aucune couverture HD (≥ {} px de haut) : la meilleure trouvée fait {}×{}.", p("min"), p("w"), p("h")),
        "noHdSmall" => format!("Aucune couverture HD (≥ {} px de haut) : seules des images plus petites ou des numérisations sont proposées.", p("min")),
        "noBetterCover" => "Aucune couverture meilleure que l’actuelle n’a été trouvée.".into(),
        "wookCoversOnly" => "Aucune couverture téléchargeable automatiquement ; Wookieepedia en propose (liens ci-dessous).".into(),
        "wookHd" => format!("Couverture HD disponible sur Wookieepedia ({}×{}) : à enregistrer depuis le lien, puis à déposer avec « Ajouter une image ».", p("w"), p("h")),
        "tagsUnsure" => format!("Étiquettes peu sûres : aucune source n’est d’accord avec une autre ; je propose « {} ».", strs(msg.params.get("tags")).join(", ")),
        "noGenre" => "Aucun genre trouvé dans les sources : étiquettes à choisir.".into(),
        "languageUnknown" => "Langue inconnue (texte illisible et aucune langue déclarée) : à choisir.".into(),
        // title question and cover labels
        "titleVariants" => "Ce livre a paru sous plusieurs titres. La raison du changement n’est pas documentée dans mes sources.".into(),
        "originalTitle" => format!("titre d’origine ({})", p("year")),
        "otherTitle" => format!("autre titre ({})", p("year")),
        "bothOriginalFirst" => "les deux, titre d’origine en premier".into(),
        "bothOtherFirst" => "les deux, autre titre en premier".into(),
        "mainCover" => "couverture de la fiche".into(),
        other => format!("[{other}]"),
    }
}

/// A cover's label as the scripts wrote it.
pub fn cover_label(c: &Cover) -> String {
    let publisher = c.publisher.as_deref().map(|p| head(p, 22).to_string()).unwrap_or_default();
    let year = c.year.clone().unwrap_or_default();
    match c.kind.as_str() {
        "apple" => format!("Apple Books {}{}", c.store.as_deref().unwrap_or(""), if c.mine { " · votre édition" } else { "" }),
        "ol" => {
            let parts: Vec<&str> = ["Open Library ·", publisher.as_str(), year.as_str()].into_iter().filter(|x| !x.is_empty()).collect();
            format!("{}{}", parts.join(" "), if c.scan { " · scan" } else { "" })
        }
        "gbooks" => match c.publisher.as_deref() {
            Some(p) => format!("Google Books · {p}"),
            None => "Google Books".into(),
        },
        "hardcover" => {
            let edition = format!("{publisher} {year}").trim().to_string();
            let same = if c.same_isbn { "même ISBN que votre fichier" } else { "" };
            ["Hardcover", c.format.as_deref().unwrap_or(""), edition.as_str(), same].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")
        }
        _ => String::new(),
    }
}
