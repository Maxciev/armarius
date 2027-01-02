# Check-list avant la version 1.0 : ce qui est fait

Les lignes cochées de [CHECKLIST-1.0.md](CHECKLIST-1.0.md), sorties de cette page le 31 décembre 2026 pour qu'elle ne tienne plus que ce qui reste. Elles sont ici mot pour mot, sous leurs blocs d'origine : les autres documents les citent par leur identifiant (E5, K5, M-EV2…). Une ligne cochée depuis dans la check-list vient ici au ménage suivant.

## Dit par le mainteneur le 27 décembre 2026

- **La 1.0 sort directement depuis `main`**, sans 0.9.4, avec tout ce qui y est entré et rien de plus.
- **Elle attend la validation de Google** pour la connexion. **Obtenue le 31 décembre** (K5).
- **Le connecteur est dans la 1.0.**
- **Grimoire reste dans la 1.0** tel qu'il est.
- **Les titres de la bibliothèque restent sous la couverture.** À essayer plus tard : des titres sur une jolie étiquette pour le meuble en bois ou en métal, le seul thème où la question se pose.
- **Les retours des testeurs arrivent par WhatsApp** ; le mainteneur les donne à la session au fur et à mesure.
- **Deux testeurs ont répondu.** Quelqu'un d'autre que le mainteneur l'a utilisée une semaine et mise à jour sous Windows et sur un Mac ; personne sous Linux. Aucune faute qui perd, cache ou nomme mal un livre depuis le 22 décembre.

**« Publier ainsi », le 28 décembre** : la 1.0 sort avec deux testeurs et Linux « à l'essai », les deux écrits là où un utilisateur le lit. La session a lu dans les mêmes mots l'accord sur A2 et A3, proposés dans le même message. Cela ne lance pas la publication : elle attend Google (sa validation est venue le 31 décembre), les relectures et les essais ci-dessous, et le tag reste au mainteneur.

## A. À décider

- [x] **A1 [M]** Le connecteur est dans la 1.0 : oui.
- [x] **A2 [M]** Le budget de la première lecture est « le mur affiché » (2,4 min pour 100 000 livres) ; les notes disent que toutes les couvertures demandent 7,0 min, en fond.
- [x] **A3 [M]** La lecture après une mise à jour dépasse la première de 47 s à 100 000 livres (1,1 fois) : accepté, et dit dans les notes.
- [x] **A4 [M]** Les titres restent sous la couverture. L'étiquette sur le meuble en bois : un essai, après la 1.0.
- [x] **A5 [M]** GMX et WEB.DE : une phrase sous le mot de passe quand l'un des deux est choisi, avec le lien vers leur page. Oui, fait le 28 décembre, dans les 17 langues. Pas essayé avec un vrai compte GMX.
- [x] **A6 [M]** Le Bridge de Proton : à revoir après la 1.0. D'ici là il reste refusé, et la page du guide le dit (K1).
- [x] **A7 [M]** HTTP sur l'ordinateur pour le connecteur (C11) : on ne fait rien pour le moment ; le pont `mcpo` est dit dans le guide.
- [x] **A8 [M]** Grimoire reste dans la 1.0 tel qu'il est.
- [x] **A9 [M]** La 1.0 sort depuis `main`, avec les six chantiers commencés le 28 décembre au soir ([AFTER-1.0.md](AFTER-1.0.md)) : oui, le 31 décembre. Les lignes C7 à C19 mesurent `main`, au commit gelé après les relectures. Les essais à la main des six chantiers (F10 à F27, le bloc M) se font avant le tag, ou sont écrits « non essayés » dans les notes. La branche `before-the-six-fields` (`cdd9a5f`) ne sert plus à la 1.0.

## B. Testeurs et critères de publication

- [x] **B1 [M]** La 1.0 sort avec deux testeurs, et l'écrit (C17, C18).
- [x] **B3 [M]** Windows : utilisée une semaine et mise à jour par quelqu'un d'autre.
- [x] **B4 [M]** Mac : de même.
- [x] **B5 [M]** Linux sort « à l'essai », et c'est écrit (C17, C18). Les essais du bloc J ne retiennent plus la 1.0.
- [x] **B6 [M]** Aucune faute qui perd, cache ou nomme mal un livre depuis le 22 décembre.
- [x] **B2 [S]** Chaque retour donné par le mainteneur est déposé dans `docs/testers/` par la session qui le reçoit, puis traité (le test qui échoue d'abord). Fait pour les retours reçus au 31 décembre : ceux de ce jour-là ([testers/2026-12-31.md](testers/2026-12-31.md)) et, relus dans le journal, ceux donnés depuis le 22 ([testers/README.md](testers/README.md)), chacun avec sa pull request et son test. Deux fautes corrigées n'ont pas de test : l'identifiant de Google dans un build (#213), le dessin de la fenêtre à côté d'une autre sous Omarchy (#244). Vu sur `cb7bd419`. La règle vaut pour chaque retour à venir ; F23 garde l'échec de la Kobo ouvert.

## C. Ce qu'une session vérifie

- [x] **C1 [S]** Une revue avant le gel de tout le code écrit depuis la 0.9.3 : ce que la fenêtre a le droit de faire, le code, chaque image de la tournée. **Fait le 28 décembre** : la fenêtre n'a rien reçu de trop, mais le code a des défauts à fermer avant la 1.0 (l'audit, « Review of 2026-12-28 », sessions R1 à R4) ; les images de la tournée n'ont pas été regardées ici, elles restent à C7 et C15.
- [x] **C2 [S]** La revue du courrier et de la connexion (M1 à M6), jamais relus : `mail.rs`, la connexion Google et Microsoft, les permissions dans le coffre du système. **Fait le 28 décembre** : le courrier et la connexion tiennent ; un seul défaut, des adresses de courrier écrites dans le journal des pannes (session R5).
- [x] **C3 [S]** Les outils du connecteur changés après leur revue : une série sans numéro (217), les étiquettes d'un assistant (224), le résumé ou l'ISBN retiré (226), les suites de « Vous aimerez peut-être » (225). **Fait le 28 décembre** : rien à fermer, tout passe par « Valider » et se reprend.
- [x] **C4 [S]** Babelio (241, fusionné le 28 décembre) : il écrit dans les fiches et interroge la BnF. **Fait le 28 décembre** : l'annulation reprend tout, mais une ligne douteuse peut cocher un livre, une note ou un « lu » qui n'est pas le bon (session R5).
- [x] **C5 [M]** L'alerte de GitHub sur le « client secret » de Google a sa réponse.
- [x] **C6 [S]** Les licences : on ne fait rien pour le moment. La CI refuse déjà toute pull request dont `LICENCES.txt` n'est pas à jour ou dont une licence ne va pas avec la GPL (`licences.mjs --check`). La session de version verra le fichier dans l'installateur et l'application du Mac de la candidate, et l'ouvrir depuis Réglages › À propos.
- [x] **C7 [S]** `window-run pages` en entier : clair, sombre, chêne clair, La Grille, à 1 280 × 820 et 900 × 600, les pages nouvelles comprises. **Fait le 31 décembre**, sur `main` à `8db0f2fe` : les 88 étapes passent dans les quatre thèmes aux deux tailles (le clair à 900 × 600 et le sombre à 1 280 × 820 en deux fois), la page « Dans le texte » dans un passage à part ; le clair essayé aussi à 400 × 600 (35 étapes : au-delà, le script cherche une étagère dans un menu qui y est fermé) ; chaque image regardée. Rien n'empêche de lire ni d'agir ; ce qui se voit est en C22 et C24. Une faute du lecteur trouvée là est corrigée, vue par son test et non dans la fenêtre. Ce qui est entré depuis (le partage retenu par réseau, la connexion à Hardcover) n'a pas été repassé.
- [x] **C9 [S]** `window-run words` : les 17 langues page par page, mots nouveaux compris. **Fait le 31 décembre** : 347 états aux deux tailles sur `8db0f2fe`, puis 67 repris sur le code corrigé ; deux seulement jamais atteints (« Organiser ces livres » juste après un ajout, « Installer et redémarrer »). Aucun mot resté en anglais ; une seule liste coupée (C22, point 11). L'allemand, le russe, l'arabe, l'hébreu et le japonais lus à l'œil à 900 × 600 : 183 phrases corrigées dans sept langues (l'italien et le néerlandais, eux, d'après l'outil et un test), le reste en C23.
- [x] **C11 [S]** Le plafond dépassé sur le Mac le 26 décembre (`07bb709`, étape « Budgets ») : une machine lente de GitHub, ou une régression. **Une machine lente**, mesuré le 31 décembre sur 80 passages : `tags-page-word` y était à 9,27 ms pour 1,2, et le même code, à l'octet près, donne 0,20 et 10,2 ms le même jour (`cdd9a5f` à `94806f4`). Ce que ce plafond coûte est la ligne C21.
- [x] **C12 [S]** Le workflow « Window » vert ; les trois pages jamais vues dans Safari. **Fait le 31 décembre** : vert sur `main` à `e5dc53d0` ; le tableau, le dialogue de plusieurs livres et la page de relecture regardés dans Safari à `7b1cf4cf`, en clair, sombre et chêne clair, aux deux tailles, sur l'interface seule et des livres inventés. L'échec de `linux` à `0deda40e` venait du script d'essai, pas d'Armarius : corrigé (0 blocage sur 600 ouvertures, contre 10 sur 300 avant).
- [x] **C13 [S]** Le workflow de publication à la main sur une branche, rien de signé. **Fait le 31 décembre** sur `8db0f2fe` (passage 52995130357) : l'installateur Windows (36,7 Mo), l'image disque du Mac (83,7 Mo), l'AppImage (124,6 Mo) et le `.deb` (49,3 Mo), sans aucun vrai certificat, `LICENCES.txt` dans chacun. Non essayé : les vraies signatures, qui demandent vos secrets et un tag (I9 pour le Mac).
- [x] **C15 [S]** Terminal clair et Grimoire regardés image par image. **Fait le 31 décembre**, sur `8db0f2fe` : 88 étapes et 187 à 197 images par passage, aux deux tailles. Tout se lit ; ce qui cloche attend votre mot en C25 (Terminal clair) et C26 (Grimoire, qui n'a pas été redessiné).
- [x] **C8 [S]** `window-run time` et `memory` à 1 000 et 100 000 livres, contre la 0.9.3, en une série. **Fait le 1er janvier 2027**, sur `main` à `8db0f2fe`, en thème clair : chaque budget que ces deux mesures regardent tient aux deux tailles (à 100 000 livres : les couvertures en 0,93 s pour 1,5 ; une lettre en 43 ms pour 200 ; 584 Mo au repos pour 700). Le démarrage est un peu plus lent que celui de la 0.9.3 (0,82 → 0,93 s) : les notes ne disent pas « plus rapide ». **À refaire sur le commit gelé** s'il diffère par ce qui pèse sur ces mesures. Le détail et ce qui n'a pas été essayé : journal, « `main` against 0.9.3: the times and the memory ».
- [x] **C21 [S]** Le plafond `tags-page-word` du Mac (1,2 ms), dépassé environ une fois sur cinq. **Corrigé le 1er janvier** : la page des étiquettes confiait ses noms, même six, à tous les fils du processeur, et les réveiller prend 4 ms sur un Mac occupé. Elle travaille maintenant sur un seul fil : sur les Mac de GitHub, aucun dépassement sur 1 200 mesures, pour 47 avant. Le plafond n'a pas bougé.
- [x] **C20 [M]** **À décider.** Le README cesse-t-il de dire « Early access » (accès anticipé) le jour où la 1.0 sort ? **Recommandé :** oui pour Windows et le Mac, où quelqu'un d'autre que vous l'a utilisée une semaine ; Linux reste « à l'essai ». Ce que cela coûte : la 1.0 sort avec deux testeurs, et le passage le dit juste en dessous. **Si oui :** la session du gel colle le passage de C17 tel quel. **Si non :** elle garde la ligne « Early access » au-dessus et retire une phrase du passage.
  - **Répondu par le mainteneur le 2 janvier 2027 : oui**, comme recommandé. La session du gel colle le passage de C17.
- [x] **C25 [M]** **À décider.** (Même tournée, Terminal clair) Les cartes reçoivent-elles un filet autour d'elles ? À voir : `D:\Armarius\work\c7-tournee\printout-1280x820\18-liseuse.png` : le fond des cartes est presque celui de la bande verte du papier, et « Sur la liseuse » et « Livres à envoyer » se fondent en une seule. **Recommandé :** oui, un filet d'un point, de la couleur de celui des boutons ; le papier ne change pas. **Si oui :** une session le fait et vous montre les planches avant la fusion. **Si non :** rien à faire, tout se lit.
  - **Répondu par le mainteneur le 2 janvier 2027 : oui.** À faire : C25b.
- [x] **C26 [M]** **À décider.** (Même tournée, Grimoire, qui vous attend depuis l'audit du design) Les boutons secondaires de Grimoire reçoivent-ils un bord, comme ceux des autres thèmes ? À voir : `D:\Armarius\work\c7-tournee\grimoire-900x600\05-book.png` (« Marquer comme non lu », « Envoyer sur Kobo », « Modifier » : des mots en gras, sans rien qui dise bouton, alors qu'un bouton éteint, lui, a un fond) et `08-series-one.png` (la lune passe à travers « 1956 · Fichesoull », et le filtre choisi, « Tous », ne se distingue pas). **Recommandé :** oui pour ces trois points, et rien d'autre du thème : c'est le seul où l'on ne reconnaît pas un bouton. **Si oui :** une session les corrige et vous montre les planches avant la fusion. **Si non :** Grimoire sort ainsi, ou vous dites s'il faut l'ôter de la 1.0.
  - **Répondu par le mainteneur le 2 janvier 2027 : oui, ces trois points seulement.** À faire : C26b.
- [x] **C24 [M]** **À décider.** (Tournée du 31 décembre, La Grille) Une session met-elle un fond sous les mots que le décor traverse dans La Grille ? À voir : `D:\Armarius\work\c7-tournee\lines-1280x820\57-fields-book.png` (la grille passe à travers « Envoyer sur Kobo » et « Modifier ») et `lines-1280x820\06-accueil.png` (la première couverture de chaque rangée coupée à gauche). **Recommandé :** oui, le décor reste et seuls les boutons et les titres reçoivent un fond ; cela coûte une session, et un regard de vous sur ses planches. **Si oui :** la session vous montre les planches avant/après avant de rien fusionner. **Si non :** le thème sort ainsi : tout se lit, avec des traits à travers certains mots.
  - **Répondu par le mainteneur le 2 janvier 2027 : oui.** Fait le même jour, et accepté sur planches : le fond est celui de la page, sous les titres, les boutons secondaires, « Retour » et « Tout voir ». Les autres mots (l'auteur, la série, les légendes) restent sans fond. La première couverture d'une rangée de l'accueil n'est plus coupée.
- [x] **C25b [S]** **Terminal clair : un filet autour des cartes** (C25, oui le 2 janvier) : un filet d'un point, de la couleur de celui des boutons ; le papier ne change pas. À voir : `D:\Armarius\work\c7-tournee\printout-1280x820\18-liseuse.png`. Planches avant/après montrées au mainteneur avant la fusion.
  - **Fait le 2 janvier 2027**, accepté sur planches par le mainteneur. Le tableau des livres prend le même trait ; une carte de série sous la souris, la couleur d'accent.
- [x] **C26b [S]** **Grimoire : trois points, et rien d'autre du thème** (C26, oui le 2 janvier) : un bord aux boutons secondaires (« Marquer comme non lu », « Envoyer sur Kobo », « Modifier » : `D:\Armarius\work\c7-tournee\grimoire-900x600\05-book.png`) ; la lune qui passe à travers « 1956 · Fichesoull » et le filtre choisi, « Tous », qui ne se distingue pas (`08-series-one.png`). Planches avant/après montrées au mainteneur avant la fusion.
  - **Fait le 2 janvier 2027**, accepté sur planches par le mainteneur : un bord, le ciel vu au travers ; la lune descend dans la marge droite, plus petite ; un anneau doré autour du filtre choisi.

## D. À la main sous Windows, sur l'installateur de la candidate

- [x] **D8 [M]** Le livre inventé écrit sur la Kobo par la session 68 : retiré.

## E. « Fait ou dit non fait » avant la 1.0

- [x] **E1 [M]** La coupure pour de vrai : essayée, concluante, aucune erreur ; le fichier d'origine est resté à sa place (28 décembre).
- [x] **E2 [M]** Un disque sans corbeille ; une clé USB avec « déplacer ». **Essayé par le mainteneur le 31 décembre 2026 : bon.**
- [x] **E4 [M]** Un index et un lot laissés par la 0.4.0 : clos, plus aucune installation de la 0.4.0 n'existe.
- [x] **E5 [M]** Le Narrateur sur cinq pages ; le thème de contraste de Windows.
- [x] **E6 [M]** Alt+Gauche, les boutons latéraux de la souris, la touche de menu.
- [x] **E7 [M]** Le dossier surveillé : corbeille, dossier sorti puis revenu, réseau, disque débranché.
- [x] **E8 [M]** Un livre converti, lu sur une vraie liseuse.

## F. Entré depuis la 0.9.3, vu par les tests seulement

- [x] **F1 [M]** « Couverture plus nette » sur une couverture entre deux bandes blanches.
- [x] **F2 [M]** … sur une couverture trouvée en ligne dans une page blanche ; « Arrêter ».
- [x] **F3 [M]** Un CBR lu dans la fenêtre, puis converti en CBZ ; un vrai CBR en RAR 5.
- [x] **F4 [M]** Le PDF d'une bande dessinée fait CBZ, lu sur une liseuse. **Essayé par le mainteneur le 31 décembre 2026 : bon.**
- [x] **F5 [M]** La fenêtre qui se rouvre à sa place, avec deux écrans.
- [x] **F6 [M]** Babelio (fusionné le 28 décembre) : votre fichier, ce qu'il propose, puis Ctrl+Z. **Essayé par le mainteneur le 31 décembre 2026 : bon.**
- [x] **F7 [M]** Le mur groupé par auteur, série et étiquette dans la vraie fenêtre : les petits groupes à la suite sur une étagère, le défilement d'une grande bibliothèque, les flèches du clavier. **Essayé par le mainteneur le 31 décembre 2026 : bon.**
- [x] **F8 [M]** La colonne du menu dans la vraie fenêtre, thème Omarchy : sa largeur ne change plus quand une couverture est améliorée depuis « À organiser » ; vos étagères au nom long sur deux lignes. **Essayé par le mainteneur le 31 décembre 2026 : bon.**
- [x] **F9 [M]** La fenêtre réduite à la main jusqu'à son plus petit, 400 par 300 points (elle s'arrêtait à 900 par 600) : le mur sur une seule colonne de couvertures, le tableau, la page d'un livre, un livre lu, « À organiser », les Paramètres ; fermée petite, elle se rouvre petite ; ouverte pour la première fois (un dossier de données neuf), elle fait toujours 900 par 600 au moins. Vu dans Edge seulement (journal, « The window made as small as one column of covers »). **Essayé par le mainteneur le 31 décembre 2026 : bon.**
- [x] **F10 [M]** Les champs à soi, à votre main (la tournée les essaie déjà sur une bibliothèque inventée, colonnes écrites par calibre comprises) : Paramètres › Ma bibliothèque, un champ de chaque sorte ; un livre rempli, puis plusieurs à la fois ; la colonne dans le tableau, le tri, les filtres ; un champ retiré, puis Ctrl+Z ; les colonnes de calibre sur une copie (avec D5) : chaque sorte de colonne, une à plusieurs valeurs, une note, Ctrl+Z, puis la copie rouverte dans calibre. **Essayé par le mainteneur le 31 décembre 2026 : bon.**
- [x] **F12 [M]** Une bibliothèque qui a des champs, ouverte par une 0.9.3 : les valeurs sont encore là après la modification d'un livre. **Essayé par le mainteneur le 31 décembre 2026 : bon.**
- [x] **F13 [M]** « Livres manquants » dans la vraie fenêtre, après « Vérifier cette série » : The Chronicles of the Black Company est comparée à sa propre liste Hardcover et « They Cry » (tome 12) manque ; Darkblade et Knights of Bretonnia n'ont plus de manquants (leurs omnibus sont rangés dans « Warhammer Chronicles ») ; The Long Price Quartet montre les tomes 3 et 4. Vu sur une copie de l'index, avec l'outil de vérification seulement (journal, « The right list of a series, and the books that hold several volumes »). **Essayé par le mainteneur le 31 décembre 2026 : bon.**
- [x] **F14 [M]** Le texte de toute la bibliothèque (« Dans le texte ») : l'index fait sur votre vraie bibliothèque. Combien de temps, combien de place, et la fenêtre reste-t-elle vive pendant ce temps, sur le portable et sur batterie ? Mesuré sur des livres inventés seulement : 37 Mo pour 100 Mo de texte, 10 000 livres en 3 min 24 ; aucun PDF parmi eux. **Essayé par le mainteneur le 31 décembre 2026 : bon.**
- [x] **F16 [M]** Un assistant connecté peut lire ce que contiennent vos champs à soi, une fois allumé un interrupteur de Paramètres › Assistant, éteint d'origine : oui, le 31 décembre. Fait le même jour, dans les 17 langues (« Lire ce que contiennent vos propres champs ») : éteint, aucune valeur n'est dans une réponse ; allumé, `book_get` les donne, dites « écrites par d'autres ». Vu par les tests et dans l'aperçu, sur une branche partie de `8db0f2f` ; pas par un vrai assistant (F28).
- [x] **F25 [M]** **Les droits d'Armarius chez Hardcover.** Fait le 31 décembre : la page d'accord de Hardcover, ouverte par vous, montre les cinq droits demandés, `read:library` et `write:library` compris, sous le nom « Armarius ». Une session les a ajoutés à `SCOPE` (pull request 388) ; reste à se reconnecter une fois (F25b).
  1. Dans l'inscription d'Armarius chez Hardcover (celle du 27 novembre, au nom d'« Armarium »), ajoutez les droits `read:library` et `write:library`.
  2. Dites-le à une session : elle les ajoute alors à `SCOPE` (`src-tauri/src/hardcover_auth.rs`). **Dans cet ordre seulement** : demandés avant d'être accordés, ils casseraient la connexion de tout le monde.
  - **Bon si :** les deux droits paraissent dans l'inscription. D'ici là, seule une clé personnelle ouvre les étagères (F26).
- [x] **F11 [M]** **Les mots de Paramètres › « Partage ».** Sans rien activer.
  1. Lisez la page, surtout l'avertissement (« Pour la maison seulement, jamais pour Internet. Ce qui passe n'est pas chiffré… »).
  - **Bon si :** quelqu'un qui ne connaît pas le sujet comprendrait ce qu'il risque et ce qu'il donne. Sinon : la phrase à changer.
  - **Essayé par le mainteneur le 2 janvier 2027 : bon.**
- [x] **F19 [M]** **Un vrai export de Goodreads, un vrai de The StoryGraph** (les vôtres ou ceux d'un testeur).
  1. Paramètres › « Ma bibliothèque » › « Reprendre vos lectures ». Suivez le chemin que la fenêtre indique pour demander le fichier sur chaque site : est-ce le bon ?
  2. Donnez le fichier. Lisez ce qu'Armarius propose **avant** d'accepter : les jours de fin, les livres abandonnés, les demi-étoiles.
  3. Acceptez, regardez deux fiches, puis Ctrl+Z.
  - **Bon si :** le chemin est juste, les propositions aussi, et Ctrl+Z remet les fiches comme avant.
  - **Essayé par le mainteneur le 2 janvier 2027 : bon.**
- [x] **F17 [M]** **Surlignages, notes et marque-pages.**
  1. Ouvrez un vrai EPUB. Sélectionnez un passage : surlignez-le en jaune ; quatre autres passages dans les quatre autres couleurs.
  2. « Affichage » : passez par les trois papiers. Les cinq couleurs se lisent-elles sur chacun ?
  3. Sélectionnez un passage, « Note » : écrivez deux lignes. Ctrl+B met un marque-page. Ctrl+Maj+N montre la liste.
  4. Retirez un surlignage, puis « Annuler » sur le message : il revient.
  5. Fermez le livre, rouvrez-le : tout y est.
  6. Si le livre a un autre format (ligne « Fichier à lire » de sa fiche, O5), ouvrez-le dans cet autre format : les passages y sont-ils retrouvés, ou dits « Introuvable dans ce fichier » ?
  7. Un PDF : « Note sur cette page », fermez, rouvrez.
  - **Bon si :** rien ne se perd entre deux ouvertures, et l'autre format retrouve les passages ou dit clairement lesquels il ne retrouve pas.
  - **Essayé par le mainteneur le 2 janvier 2027 : bon.** Les surlignages et les notes d'un EPUB se retrouvent dans l'autre format ; une note prise sur une page de PDF n'est pas retrouvée dans l'EPUB du même livre : F17b.
- [x] **F25b [M]** **Se reconnecter à Hardcover, pour ouvrir vos étagères.** Le build d'essai de `6a4cf96` le permet (pull request 388). **Essayé le 2 janvier** : votre nom est dit dans « Sources », mais « Lire mes étagères Hardcover » n'est pas proposé dans « Ma bibliothèque ». Ce bouton ne dépend que d'une chose (`hardcover_shelves`, `src-tauri/src/settings.rs`) : la connexion a-t-elle reçu le droit de lire vos étagères, ou une clé personnelle est-elle enregistrée. Ce que la connexion a reçu est dans le coffre de Windows, qu'une session ne lit pas : trois regards disent où cela s'arrête.
  1. Paramètres › « Sources », partie « Hardcover » : à côté de votre nom, y a-t-il un bouton « Se connecter à Hardcover », et dessous la phrase « Pour vos propres étagères (Paramètres › Ma bibliothèque), connectez-vous, une fois de plus si vous l'êtes déjà… » ?
  2. S'il y est, pressez-le. Dans le navigateur, comptez les droits que la page de Hardcover montre : cinq sont attendus, dont lire et écrire votre bibliothèque. Acceptez, revenez à Armarius.
  3. Regardez de nouveau « Sources », puis « Ma bibliothèque ».
  - **Bon si :** après l'étape 2, « Se connecter à Hardcover » n'est plus à côté de votre nom, et « Lire mes étagères Hardcover » est proposé dans « Ma bibliothèque ». Sinon, dites lequel : **(a)** le bouton n'était pas là à l'étape 1 ; **(b)** la page de Hardcover montrait moins de cinq droits ; **(c)** cinq droits acceptés, et « Se connecter à Hardcover » est revenu à côté de votre nom. (a) et (c) sont des fautes d'Armarius, (b) vient de son inscription chez Hardcover.
  - **Essayé par le mainteneur le 2 janvier 2027 : bon.** « Se connecter à Hardcover » était à côté du nom (la connexion d'avant n'avait que trois droits) ; la page de Hardcover a montré les cinq ; l'accord donné, « Sources » ne montre plus que le nom et « Se déconnecter », et « Ma bibliothèque » propose « Lire mes étagères Hardcover » et « Envoyer à Hardcover… ». C'est la première vraie connexion avec ces droits ; rien n'était en faute.

## G. Les livres envoyés par courrier

- [x] **G1 [M]** Un vrai compte avec un mot de passe d'application : « Essayer », le message reçu.
- [x] **G2 [M]** Un vrai Kindle, l'adresse approuvée : un EPUB reçu, son titre, son auteur, sa couverture.
- [x] **G3 [M]** L'adresse non approuvée chez Amazon : ce qu'Amazon écrit.
- [x] **G4 [M]** Un fournisseur qui refuse : les mots affichés sont justes.
- [x] **G6 [M]** Connecté chez Google : un livre reçu sur le Kindle.
- [x] **G7 [M]** Connecté chez Microsoft, adresse Outlook.com : un livre reçu.

## H. Le connecteur (essayé sur le build de `c5e540d` ; le build d'essai est depuis le 1er janvier 2027 celui de `6a4cf96`, dans `armarius-with-connector-next`)

- [x] **H1 [M]** Claude Desktop : Armarius s'ouvre à la première question, pas avant.
- [x] **H8 [M]** « À organiser » mesuré avec un vrai assistant.

## I. Le Mac

- [x] **I1 [T]** L'image disque ouverte sur un Mac : macOS nomme Alder'Hand.
- [x] **I2 [T]** La mise à jour vue sur un Mac.

## J. Linux

- [x] **J5 [M]** Sous Omarchy, avec une AppImage qui contient la 250 (`d615be4`) : la fenêtre dans un tiers d'écran, puis dans une place basse ; la bibliothèque, la page d'un livre, le lecteur, les réglages. Tout fonctionne (journal, « Seen on Omarchy: the small tiles »).

## K. Le site et le reste

- [x] **K5 [M]** La validation de Google : demandée le 27 décembre, **obtenue le 31** pour `gmail.send`. Le 28, Google a envoyé sa liste de contrôle, et l'examen ne reprend qu'une fois ce mail répondu. **Fait le 29** par le mainteneur : le site envoyé à son hébergeur (la page de confidentialité dit que l'envoi par courrier fait partie de la 1.0), puis le mail répondu (`docs/MAIL.md`, « Google's checklist »). Le 31, la console dit « In production », et le mainteneur s'est connecté sans l'écran « Google hasn't verified this app ». À ne pas changer sans une nouvelle demande : le nom, le logo, les adresses et le domaine de l'écran de Google, les permissions (`docs/MAIL.md`, « Google's review has passed »).
- [x] **K8 [S]** **Fait le 31 décembre.** Après la réponse de Google (K5) : « mail » devient « e-mail » dans l'anglais de la fenêtre (« By mail », « Send by mail to… », « mail address »), comme sur le site. Pas avant : le texte envoyé à Google cite « Send by mail to my Kindle », et la vidéo le montre.
- [x] **K9 [M]** (fait le 31 décembre, à la demande du mainteneur ; journal, « The work folders ») Les dossiers de build Rust (`src-tauri/target`) que le ménage du 30 décembre a laissés, à vider ou à garder (journal, « The Rust build folders ») : ceux des quatre sessions alors en cours (`nw1-server-rust` 112 Go, `of1-fields-rust` 42 Go, `suspicious-haibt` 31 Go, `tx2-text-window` 24 Go), à vider par `cargo clean -p armarius` une fois leur pull request fusionnée ; `angry-dubinsky` et `vigilant-meitner` (62 Go à eux deux), compilés le 30 au matin sans session connue ; `D:\Armarius\work\night\src` (47 Go), dont le dossier `release` sert à préparer le build d'essai suivant ; `D:\Armarius\work\s41` (7 Go). Ce qu'ils sont devenus : ceux des sessions sont partis avec leurs dossiers de travail, une fois les sessions archivées ; celui du build d'essai garde son `release` (4 Go) et perd son `debug` (42 Go) ; ceux de `work\s41`, `work\s40` et `work\s34` sont supprimés.
- [x] **K14 [M]** **Oui, dit le 31 décembre** : au rangement, Armarius demandera Wikidata en ligne pour un livre qui n'est pas en anglais et qu'aucune autre source n'a mis dans une série. Après la 1.0, et sans fichier de Wikidata ni de Wikipédia sur armarius.app. Une session l'écrira (feuille de route, « Missing books, buying, organizing ») : la règle qui écarte les collections d'éditeur (5 séries fausses sur 18 à l'essai), et son essai sur de vrais livres en portugais ; le titre original n'est pas pris à Wikidata (11 donnés par lui seul, 11 faux). (Journal, « Wikidata and Wikipedia as a file on armarius.app ».)
- [x] **K12 [M]** **À décider.** Une tâche planifiée lance-t-elle, chaque lundi matin sur votre ordinateur, une session qui lit `node scripts/scorecard.mjs` et corrige le test en cause quand `main` a tourné au rouge par `checks`, ou qu'un passage a dû être relancé ? **Recommandé :** oui, chaque semaine et non chaque jour : du 7 au 31 décembre, `main` a tourné au rouge 8 fois, dont 3 par `checks` (4 par le Mac, 1 par Linux), et 7 passages ont été relancés ; une session par jour n'aurait le plus souvent rien à faire. **Si oui :** une session crée la tâche (elle tourne sur votre abonnement) et sa consigne : regarder d'abord si une pull request ouverte corrige déjà la faute, puis écrire le test qui échoue avant le correctif, jamais un test relancé jusqu'à ce qu'il passe. **Si non :** le tableau de bord reste lancé à la main. (Repris de la méthode de gstack avec Capy ; journal, « What was taken from gstack's way with Capy ».)
  - **Répondu par le mainteneur le 2 janvier 2027 : oui**, chaque semaine. La tâche est créée le même jour dans les tâches planifiées de l'application : `armarius-main-au-rouge`, « Armarius : ce qui a fait rougir main (le lundi) », le lundi vers 8 h 40, en mode Auto, sur le modèle par défaut. Elle travaille dans un dossier à elle, ouvre une pull request par faute et rend un bilan de vingt lignes. Son premier passage, le 4 janvier, n'a pas encore eu lieu.
- [x] **K13 [M]** **À décider.** Les cinq prochains changements que `risk.mjs` nomme sont-ils lus aussi par Codex (OpenAI), pour compter ce qu'un modèle d'une autre famille trouve que `risk-reviewer` ne trouve pas ? **Recommandé :** oui, comme un essai de cinq lectures et pas encore comme une règle : aujourd'hui Claude relit Claude, et rien n'a montré ici qu'un autre modèle trouve davantage. Le dépôt est public : rien n'y part qui ne se lise déjà. **Si oui :** vous vérifiez que Codex est connecté à votre compte (`codex login`, dans un terminal ; il est installé, sa connexion n'a pas été regardée) ; chaque session concernée note dans sa pull request ce que chacun des deux a trouvé ; après cinq, une session écrit le compte dans le journal et propose la règle, ou son abandon. **Si non :** rien ne change. (Même origine que K12.)
  - **Répondu par le mainteneur le 2 janvier 2027 : pas encore**, un second abonnement, à une autre IA, étant prévu bientôt. Rien ne change d'ici là ; la question se reposera avec cet abonnement.

## M. Les six chantiers

- [x] **M-NWR1 [S]** (fait le 29 décembre ; docs/NETWORK.md, « By the session that put NWR's findings right ») Le serveur du partage relu (NWR, 29 décembre ; l'audit, « Review of 2026-12-29, on the home server », constat 1). À corriger avant d'offrir le partage : l'adresse d'un Kobo, une fois acceptée, fait oublier les mauvais mots de passe de celui qui l'envoie (mesuré : 270 mauvais mots de passe en 0,3 s, aucune attente). Compter à part les mauvais mots de passe et les mauvaises adresses de Kobo ; le test : neuf mauvais mots de passe, l'adresse d'un Kobo, deux autres, et le second attend.
- [x] **M-NWR2 [M]** (décidé le 31 décembre : oui ; écrit le même jour, docs/NETWORK.md, « By the session of 2026-12-31 ») (NWR, constat 2) Le partage n'est donné que sur le réseau où il a été allumé ; ailleurs il est en pause, et la fenêtre propose « Partager aussi sur ce réseau ». HTTPS, demandé le même jour, est gardé pour l'application du téléphone (docs/NETWORK.md, décision 5).
- [x] **M-NWR3 [S]** (fait le 29 décembre ; docs/NETWORK.md, « By the session that put NWR's findings right ») (NWR, constat 12) À corriger avant d'offrir le partage : l'adresse d'un Kobo peut marquer « lu », au jour qu'elle dit, n'importe quel livre de son étagère, et rien ne le reprend (ni Ctrl+Z, ni `history/`). Mesuré sur trois livres inventés. Garder la fiche d'avant dans `history/` pour une lecture venue du réseau, et montrer dans « Qui s'est connecté aujourd'hui » combien de fiches chaque appelant a écrites.
- [x] **M-NWR4 [S]** (fait le 29 décembre ; docs/NETWORK.md, « By the session that put NWR's findings right ») (NWR, constat 15) À corriger avant d'offrir le partage : `scripts/risk.mjs` ne nomme ni `src-tauri/src/served/` ni `src-tauri/src/commands/served.rs`. Un changement de « qui reçoit une réponse » ou de « quel fichier est donné » se fusionne sans être relu par un autre. Ajouter la zone.
- [x] **M-NWR5 [M]** (décidé le 31 décembre : oui ; écrit le même jour) (NWR, constat 9) Une recherche venue du réseau ne trouve plus rien par ce qu'aucune page ne montre : lu, note, organisé, ajouté, et les mots de vos champs à vous (ces derniers étaient trouvés même tapés seuls, ce que la relecture n'avait pas vu).
- [x] **M-NWR6 [S]** (fait le 29 décembre ; docs/NETWORK.md, « By the session that put NWR's findings right ») (NWR) Les constats de poids faible, à peser par la session qui tient le serveur, sans retenir le partage : 3 et 4 (l'attente ne vaut que par adresse, « password » est accepté, personne n'est prévenu des essais), 5 (64 connexions muettes tiennent leur adresse dehors), 6 et 7 (ce qui est dit sans mot de passe ; l'adresse des surlignages dit si un livre est dans la bibliothèque), 8 (une recherche sans longueur), 10 (l'adresse d'un Kobo survit au changement de mot de passe), 13 (des fichiers récrits en entier à chaque appel, jusqu'à 20 Mo), 14 (un nom d'utilisateur de KOReader ne protège rien : le dire).
- [x] **M-EV2 [M]** (décidé le 30 décembre : corriger maintenant, puis relire) Les personnes d'une bibliothèque, côté Rust (EV2, [PR 323](https://github.com/Maxciev/armarius/pull/323)). La septième relecture dit `PASS`. Rien n'en est visible : la fenêtre des personnes est EV3.
- [x] **M-EV6 [M]** (décidé le 31 décembre : oui, pas d'application pour téléphone pour le moment, à prévoir ensuite ; écrit le même jour) « Vos livres, pour Armarius sur un téléphone » est éteint d'origine. Qui a déjà enregistré un réglage du partage garde le sien. À rallumer d'origine le jour où une application existe (M-EV4).
- [x] **M-IT1 [S]** Avant la prochaine version publiée : les pages de confidentialité du site (dépôt `armarius-site`, toutes les langues) nomment OPAC SBN, le catalogue des bibliothèques d'Italie, interrogé pour les livres en italien seulement : il reçoit le titre, le nom de famille de l'auteur et l'ISBN, **sans chiffrement**, le protocole des bibliothèques n'en ayant pas. **Fait** : `armarius-site`, pull request 20 (30 décembre). Relu le 31 décembre dans les sept langues, contre le code de `main` à `8db0f2fe` : l'hôte, les deux ports, ce qui part et l'absence de chiffrement y sont. Déjà en ligne ce jour-là, dans les sept langues.
- [x] **M-DE1 [S]** Avant la prochaine version publiée, avec M-IT1 : les pages de confidentialité du site nomment aussi la Deutsche Nationalbibliothek (services.dnb.de), interrogée pour les livres en allemand seulement : elle reçoit le titre, le nom de famille de l'auteur et l'ISBN, par une liaison chiffrée. **Fait le 31 décembre** : `armarius-site`, pull request 22, dans les sept langues, d'après le code de `main` à `8db0f2fe` (`dnb.rs`). En ligne avec L4.
- [x] **M-ES2 [S]** Avant la prochaine version publiée, avec M-IT1 et M-DE1 : les pages de confidentialité du site nomment aussi la Biblioteca Nacional de España (catalogo.bne.es), interrogée pour les livres en espagnol seulement : elle reçoit le titre, un ou deux noms de l'auteur et l'ISBN, par une liaison chiffrée. **Fait le 31 décembre** : `armarius-site`, pull request 22, dans les sept langues, d'après le code de `main` à `8db0f2fe` (`bne.rs`) ; si M-ES1 fait retirer la BNE, sa ligne est à ôter des sept pages. En ligne avec L4.
- [x] **M-PL1 [S]** Avant la prochaine version publiée, avec M-IT1 : les pages de confidentialité du site nomment aussi la Biblioteka Narodowa (data.bn.org.pl), interrogée pour les livres en polonais seulement : elle reçoit le titre, le nom de famille de l'auteur et, quand le titre ne suffit pas, l'ISBN, par une liaison chiffrée. **Fait le 31 décembre** : `armarius-site`, pull request 22, dans les sept langues, d'après le code de `main` à `8db0f2fe` (`bn_pl.rs`). En ligne avec L4.
- [x] **M-TX2 [M]** **« Dans le texte », sur votre bibliothèque** (l'index est fait : F14).
  1. Avant : ouvrez un livre lu il y a longtemps, notez la page où il s'ouvre, fermez-le.
  2. Page « Dans le texte » : tapez deux mots dont vous savez qu'ils sont dans ce livre. Cliquez le passage trouvé : le lecteur s'ouvre dessus.
  3. Fermez le lecteur, rouvrez le livre depuis sa fiche.
  4. Refaites 2 avec un passage trouvé dans un PDF, puis dans un AZW3.
  - **Bon si :** le passage est le bon dans les trois formats, et à l'étape 3 le livre s'ouvre à la page notée à l'étape 1, pas au passage trouvé.
  - **Essayé par le mainteneur le 2 janvier 2027 : bon dans l'ensemble**, dans les trois formats. Deux ou trois mots se trouvent bien, une longue phrase moins, et le lecteur ne montre que son premier mot : M-TX2b.
- [x] **M-TX4 [M]** **« Livres contenus dans d'autres ».**
  1. « À organiser » › « Livres contenus dans d'autres » › « Comparer le texte de mes livres ». Attendez la fin.
  2. Pour trois recueils ou intégrales de la liste : les parties nommées sont-elles bien dans le livre ?
  3. Dans « Doublons », ceux dont la raison est « Même texte » : ouvrez les deux livres de deux ou trois paires. Ne fusionnez rien.
  - **Bon si :** les parties sont les bonnes et les « Même texte » sont vraiment le même livre. Sinon : la paire qui est fausse.
  - **Essayé par le mainteneur le 2 janvier 2027 : bon.**
- [x] **M-RD5 [M]** **Un mot cherché dans le Wiktionnaire** (jamais interrogé pour de vrai).
  1. Paramètres › « Sources » › « Dictionnaire » : activez « Chercher les mots dans le Wiktionnaire ».
  2. Dans un livre français, sélectionnez un mot peu courant : « Définir ».
  3. Puis un mot conjugué ou au pluriel. Puis un mot dans un livre anglais.
  - **Bon si :** les sens viennent en quelques secondes et sont ceux du mot, dans la langue du livre.
  - **Essayé par le mainteneur le 2 janvier 2027 : bon.**
- [x] **M-RD6 [M]** **Un livre lu en défilement.**
  1. Dans le lecteur : « Affichage » › « Pages » › « En défilement ».
  2. À la molette, allez jusqu'à la fin d'un chapitre, puis un cran de plus.
  3. La même chose au pavé tactile, à deux doigts, d'un geste long.
  4. « Affichage » : choisissez une de vos polices dans la liste, ou tapez son nom.
  - **Bon si :** le chapitre suivant ne vient qu'au geste d'après la fin, et jamais un chapitre n'est sauté, même d'un grand geste au pavé tactile ; la police choisie s'applique.
  - **Essayé par le mainteneur le 2 janvier 2027 : bon.**
- [x] **M-RD7 [M]** **Un livre écouté** (personne n'a encore entendu cette lecture).
  1. Le son allumé, un de vos livres français : « Lire à voix haute » (Ctrl+Maj+U). Écoutez un chapitre entier.
  2. Changez la vitesse. Arrêtez, reprenez.
  3. Un livre anglais : le bouton n'est pas là, et « Affichage » dit pourquoi (ce PC n'a que des voix françaises). Si vous ajoutez une voix anglaise dans les réglages de Windows, il doit paraître.
  - **Bon si :** la voix est supportable, la vitesse juste, le silence entre deux phrases naturel, et la page suit ce qui est dit. Sur un Mac, la même écoute est à un testeur.
  - **Essayé par le mainteneur le 2 janvier 2027 : cela marche.** La page suit ce qui est dit, la vitesse, l'arrêt et la reprise aussi ; pour un livre anglais le bouton n'est pas là, et « Affichage » dit pourquoi. **Mais la voix du système est pénible à écouter** : une voix de qualité, gratuite à l'usage, est à étudier (feuille de route, « In the reader »).
- [x] **M-RD8 [M]** **Une vraie BD, un vrai manga, un PDF agrandi.**
  1. Une BD : « Affichage » › « Deux pages ». La couverture est seule, puis les pages vont par deux (2–3, 4–5).
  2. Un manga : « De droite à gauche ». La page de droite est la première.
  3. La page sur toute la largeur, puis Ctrl et la molette pour agrandir, puis deux doigts écartés sur le pavé tactile. Déplacez la page agrandie.
  4. Un PDF sur l'écran du portable, agrandi de même.
  - **Bon si :** les deux pages côte à côte sont les bonnes, le sens du manga est juste, et la page agrandie est nette et se déplace sans à-coup.
  - **Essayé par le mainteneur le 2 janvier 2027 : bon pour les deux pages côte à côte, le sens du manga et le PDF agrandi.** Ctrl et la molette agrandissent ; deux doigts écartés sur le pavé tactile, non ; la page agrandie se déplace au pavé tactile, pas en la tirant à la souris : M-RD8b.

## N. L'audit du design (30 décembre)

- [x] **N1 [S]** Les lots A (le formulaire et la sortie du lecteur au clavier), C (titres longs et grands nombres) et E (dettes d'accessibilité), lancés le 30 décembre : une session par lot, qui regarde d'abord si chaque constat tient encore sur `main`. A est fait le 30 décembre. C aussi, et C8 (la couverture entière du mur) avec le lot B. E est fait le 30 décembre ; reste à l'essayer avec un lecteur d'écran et avec les thèmes de contraste de Windows. D (ce qui bouge sous la main, la petite fenêtre) est fait le 30 décembre ; reste à l'essayer dans la vraie fenêtre (N5). G (le premier regard, la palette, l'aide) est fait le 30 décembre ; reste à l'essayer dans la vraie fenêtre (N7). **Clos le 31 décembre 2026 : les cinq lots sont faits ; ce qui reste à voir dans la vraie fenêtre est aux lignes O12 (lot E), N5 (lot D) et N7 (lot G).**
- [x] **N3 [S]** La couverture qui voyage vers la fiche (H4) : chronométrée le 30 décembre dans la fenêtre de publication, dix départs de chaque côté. Le titre est dessiné à 39,7 ms, pour 41,1 ms avant : elle reste.
- [x] **N9 [M]** Omarchy, la ligne sous le titre d'une couverture : votre choix du 31 décembre, sur images, est de garder 13 px en resserrant les lettres. C'est fait : 185 lignes coupées sur 480 dans l'aperçu, pour 455.
- [x] **N10 [S]** Les autres restes des lots : faits le 31 décembre (le formulaire d'un livre, les poignées du tableau, la petite fenêtre, le chêne clair, le texte à copier, la barre de sélection). Vus dans l'aperçu seulement.
- [x] **N2 [M]** **Les boutons, le petit texte et la couverture entière** (lots B et C8 de l'audit du design, vus par vous sur dix planches d'images le 30 décembre, pas dans la fenêtre).
  1. Le mur, en couvertures : cherchez un livre dont la couverture n'a pas la forme habituelle (une BD large, un livre carré). Elle se voit en entier, sans être rognée.
  2. La fiche d'un livre, puis la barre qui vient quand vous cochez deux livres, puis Paramètres : ce qui se clique a un fond ou un bord qui le dit ; un bouton qui ne peut pas servir est plus pâle, sans bord.
  3. Le petit texte (la ligne sous les titres du mur, le tableau, la fiche) se lit sans effort sur votre écran, en français.
  - **Bon si :** rien ne vous arrête. Sinon : quelle page, quel bouton.
  - **Essayé par le mainteneur le 2 janvier 2027 : bon.** À noter : autour d'une couverture plus petite que les autres, le cadre de ce qui se clique garde la forme d'une case ordinaire ; il devrait suivre la forme du livre (N2b).
- [x] **N2b [S]** **Le cadre d'une couverture qui n'a pas la forme ordinaire** (vu par le mainteneur le 2 janvier, thème Omarchy) : sur le mur, une couverture plus étroite ou plus basse que les autres est montrée entière, mais le cadre qui dit « ceci se clique » (au survol, au clavier, cochée) garde autour d'elle la forme d'une case ordinaire. À faire : il suit la forme de la couverture, dans tous les thèmes. Images avant/après montrées au mainteneur avant la fusion.
  - **Fait le 2 janvier 2027**, accepté sur planches par le mainteneur. Ce n'était pas le cadre, qui suivait déjà la couverture dans les huit thèmes : c'était ce qui répond à la souris, resté grand comme une case ordinaire (140 × 258 pour une image de 140 × 105). Seuls l'image et les mots dessous répondent maintenant.
- [x] **N5 [M]** **La plus petite fenêtre, puis l'interface à 130 %** (lot D).
  1. Réduisez la fenêtre à la main jusqu'à ce qu'elle refuse d'aller plus loin (400 par 300 points).
  2. Ouvrez un livre et revenez ; passez des couvertures au tableau ; cherchez un mot.
  3. Paramètres › « Taille de l'interface » : 130 %. Refaites l'étape 2 dans une fenêtre de taille moyenne.
  - **Bon si :** rien ne bouge sous la souris au moment où vous cliquez (le titre, le bouton que vous venez de presser), et « ⋯ » et « + », qui remplacent « Grouper par » et « Ajouter des livres… » quand la place manque, se comprennent sans explication.
  - **Essayé par le mainteneur le 2 janvier 2027 : bon.**
- [x] **N8 [M]** **Le mouvement** (lot H).
  1. Depuis le mur, ouvrez dix livres à la souris, puis dix avec les flèches et Entrée.
  2. Cochez deux livres : la barre des livres choisis arrive par le bas. Décochez : elle s'en va.
  3. Ouvrez un dialogue (« Modifier » sur une fiche) et fermez-le ; provoquez un message (marquez un livre lu).
  - **Bon si :** la couverture part bien de sa place sur le mur vers la fiche, la barre, le dialogue et le message arrivent et s'en vont en fondu, et le tout vous plaît encore à la dixième fois. Sinon : trop lent, trop vif, ou gênant, et où.
  - **Essayé par le mainteneur le 2 janvier 2027 : bon.**
- [x] **N11 [M]** **Trois restes de l'audit du design.**
  1. Modifiez un livre, tapez un mot dans un champ, puis cliquez « Auteurs » dans le menu sans enregistrer : Armarius demande-t-il quoi faire de ce que vous avez tapé ?
  2. Le thème de la bibliothèque en chêne clair, le mur : les noms des séries sont plus foncés qu'avant, l'ombre du montant gauche plus légère.
  3. Thème Omarchy, le mur : la ligne sous chaque titre a ses lettres resserrées.
  - **Bon si :** la question vient ; les deux thèmes vous plaisent et se lisent.
  - **Essayé par le mainteneur le 2 janvier 2027 : bon.**

## O. Entré depuis le 28 décembre, sans ligne jusqu'ici

- [x] **O8 [M]** **Les cases qui se complètent.**
  1. Sur la fiche d'un livre, « Modifier » : dans la case de la série, tapez les trois premières lettres d'une série que vous avez. La suite est proposée.
  2. Entrée ou Tab la prend ; Échap la laisse ; un nom plus long se tape par-dessus sans que la proposition s'impose.
  3. De même un auteur, une étiquette, un éditeur.
  4. Cochez plusieurs livres, « Modifier les livres choisis » : pareil. Puis dans « À organiser », la colonne « Mon choix ».
  5. Fermez sans enregistrer.
  - **Bon si :** la liste vient sans attendre sur votre bibliothèque entière, et ne vous force jamais la main.
  - **Essayé par le mainteneur le 2 janvier 2027 : bon.**
- [x] **O10 [M]** **« Où l'acheter », avec les vraies réponses d'Apple.**
  1. Dans « Livres manquants », choisissez un tome en français qui vous manque : « Où l'acheter ».
  2. Puis un tome en anglais.
  - **Bon si :** pour le livre français, deux lignes, « Apple Books (FR) » puis « Apple Books (US) », chacune avec son prix ; pour le livre anglais, « Apple Books » seul, sans pays.
  - **Essayé par le mainteneur le 2 janvier 2027 : bon.** Cultura vient en premier pour le livre français. Sa question : puisque le prix d'Apple est montré, peut-on montrer celui des autres boutiques ? Aujourd'hui non : Apple est la seule à donner ses prix par un service ouvert (`src-tauri/src/stores.rs`) ; les autres lignes sont des liens vers la recherche de chaque boutique, à qui Armarius ne demande rien.
- [x] **O12 [M]** **Le Narrateur et un thème de contraste, de nouveau** (E5 a été coché avant le lot E, qui a changé les noms dits, l'ordre du clavier et les contours).
  1. Ctrl+Windows+Entrée lance le Narrateur. Avec Tab et les flèches seulement, parcourez cinq pages : le mur, la fiche d'un livre, « À organiser », Paramètres, le lecteur.
  2. Ctrl+Windows+Entrée l'arrête. Puis Paramètres de Windows › Accessibilité › Thèmes de contraste : choisissez-en un, « Appliquer », et revoyez les cinq pages. Remettez « Aucun » ensuite.
  - **Bon si :** chaque bouton est dit par son nom (jamais « bouton » seul), l'ordre suit la page, on sort du lecteur au clavier ; sous le thème de contraste, chaque bouton et chaque case a son contour, et rien n'est illisible.
  - **Essayé par le mainteneur le 2 janvier 2027 : bon.**
- [x] **O5 [M]** **Le fichier à lire, choisi sur la fiche.**
  1. La fiche d'un livre qui a un EPUB et un PDF : sous « Lire », une ligne « Fichier à lire : EPUB ». Choisissez le PDF.
  2. Lisez quelques pages, fermez, rouvrez : il s'ouvre dans le PDF, à la page quittée.
  3. Choisissez de nouveau l'EPUB, ouvrez.
  4. La fiche d'un livre d'un seul fichier.
  - **Bon si :** à l'étape 3 l'EPUB s'ouvre à la même part du livre que le PDF quitté ; à l'étape 4 la ligne n'existe pas.
  - **Essayé par le mainteneur le 2 janvier 2027 : bon.**

