# Check-list avant la version 1.0

Dressée le 27 décembre 2026, sur `main` à `fd99b12`, puis remplie avec les réponses du mainteneur (27 et 28 décembre). Elle recoupe la feuille de route, l'audit (« Version 1.0 is published when », « 75h », « The notes of version 1.0 »), MAIL.md, CONNECTOR.md, le journal jusqu'au 27 décembre, GitHub et le site en ligne.

Chaque ligne dit qui peut la cocher : **[S]** une session, **[M]** le mainteneur à la main, **[T]** un testeur. Une case cochée est une chose faite ou décidée, sur la parole du mainteneur quand rien d'autre n'est dit.

**Une ligne [M] se répond d'un mot.** Un choix commence par « **À décider.** » : la question, puis « **Recommandé :** » avec sa raison, « **Si oui :** » ce qui se passe ensuite, et « **Si non :** » quand cela ne va pas de soi. « Oui », « non » ou « rec » suffit. La recommandation est celle de la session qui a écrit la ligne : elle ne décide rien. Un essai dit où aller, quoi faire et ce qui doit se voir : « bon » suffit, ou ce qui cloche. `node scripts/scorecard.mjs` compte ce qui attend et nomme les choix ouverts.

## Où on en est

- **La 0.9.3 est publiée** depuis le 22 décembre 2026 (15 h 03 UTC), pour Windows, le Mac (les deux processeurs) et Linux (AppImage et `.deb`). La feuille de route et l'audit disent encore « à publier ».
- **`main` n'est plus la 0.9.3** : plus de 80 pull requests fusionnées depuis le tag (156 à 239), dont le courrier, la connexion Google et Microsoft, le connecteur, « Vous aimerez peut-être », les CBR, « Couverture plus nette » sur une couverture dans une page ou entre deux bandes, la fenêtre qui se rouvre à sa place.
- **Entré le 28 décembre** : Babelio (241), le guide et la confidentialité ouverts en espagnol et en allemand (242), la fenêtre à sa place sous Omarchy et les huit thèmes à la première question (244). Encore ouverte et qui ajoute quelque chose : 243, le fichier à lire choisi sur la page du livre.
- **Le guide est en ligne**, « Written for Armarius 0.9.3 » ; rien sur le courrier ni sur l'assistant.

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
- [ ] **A9 [M]** **À décider.** La 1.0 sort-elle depuis `main`, avec les six chantiers commencés le 28 décembre au soir (le lecteur, le texte de toute la bibliothèque, le réseau de la maison, les champs à soi, la vie de lecture, plusieurs ordinateurs et personnes ; [AFTER-1.0.md](AFTER-1.0.md)) ? **Recommandé :** oui. Depuis `before-the-six-fields` (`cdd9a5f`, le dernier commit avant eux), `main` a reçu 95 pull requests (compté le 31 décembre), dont les lots de l'audit du design et les catalogues d'Allemagne, d'Espagne et de Pologne, qui ne sont pas des six : sortir de la branche les laisserait dehors, ou demanderait de les reporter un à un. Ce que cela coûte : les essais à la main des six chantiers (F10 à F27, le bloc M) se font avant le tag, ou sont écrits « non essayés » dans les notes. **Si oui :** les lignes C7 à C19 mesurent `main`, au commit gelé après les relectures. **Si non :** la 1.0 est coupée de `before-the-six-fields`, et une session dit d'abord ce qui est entré depuis et doit y être reporté. Tant que ce n'est pas dit, les lignes C7 à C19 ne savent pas quel commit mesurer.

## B. Testeurs et critères de publication

Les sept lignes de « la 1.0 est publiée quand » (audit), aujourd'hui :

| Critère | Aujourd'hui |
|---|---|
| La tournée passe en entier, trois thèmes, deux tailles | À refaire sur la candidate (C7). |
| Chaque budget tient | À remesurer sur la candidate (C8) ; les deux lignes ouvertes sont tranchées (A2, A3). |
| Sur chaque système, quelqu'un d'autre l'a utilisée une semaine et mise à jour | Windows oui, Mac oui, Linux non : **levé par le mainteneur**, Linux sort « à l'essai ». |
| Cinq testeurs au moins ont répondu, leurs fautes graves closes | Deux ont répondu : **levé par le mainteneur**, et écrit. |
| Sept jours sur la dernière 0.9 sans faute grave | Tient jusqu'ici ; les sept jours finissent le 29 décembre. Ils ne couvrent pas ce qui est entré depuis. |
| Le guide est en ligne | Oui pour la 0.9.3 ; à refaire pour la 1.0 (K1 à K3). |
| Ce qui n'a pas été essayé est écrit là où un utilisateur le lit | À écrire (C17, C18). |

- [x] **B1 [M]** La 1.0 sort avec deux testeurs, et l'écrit (C17, C18).
- [ ] **B2 [S]** Chaque retour donné par le mainteneur est déposé dans `docs/testers/` par la session qui le reçoit, puis traité (le test qui échoue d'abord).
- [x] **B3 [M]** Windows : utilisée une semaine et mise à jour par quelqu'un d'autre.
- [x] **B4 [M]** Mac : de même.
- [x] **B5 [M]** Linux sort « à l'essai », et c'est écrit (C17, C18). Les essais du bloc J ne retiennent plus la 1.0.
- [x] **B6 [M]** Aucune faute qui perd, cache ou nomme mal un livre depuis le 22 décembre.
- [ ] **B7 [T]** Les 15 langues sans lecteur : aucune relue. Réglages et les notes continuent de le dire.
- [ ] **B8 [T]** Liseuses jamais branchées (Boox, Nook, Supernote, tolino, PocketBook…) : aucune. Les notes le disent.

## C. Ce qu'une session vérifie

### Relire (le modèle qui audite)

- [x] **C1 [S]** Une revue avant le gel de tout le code écrit depuis la 0.9.3 : ce que la fenêtre a le droit de faire, le code, chaque image de la tournée. **Fait le 28 décembre** : la fenêtre n'a rien reçu de trop, mais le code a des défauts à fermer avant la 1.0 (l'audit, « Review of 2026-12-28 », sessions R1 à R4) ; les images de la tournée n'ont pas été regardées ici, elles restent à C7 et C15.
- [x] **C2 [S]** La revue du courrier et de la connexion (M1 à M6), jamais relus : `mail.rs`, la connexion Google et Microsoft, les permissions dans le coffre du système. **Fait le 28 décembre** : le courrier et la connexion tiennent ; un seul défaut, des adresses de courrier écrites dans le journal des pannes (session R5).
- [x] **C3 [S]** Les outils du connecteur changés après leur revue : une série sans numéro (217), les étiquettes d'un assistant (224), le résumé ou l'ISBN retiré (226), les suites de « Vous aimerez peut-être » (225). **Fait le 28 décembre** : rien à fermer, tout passe par « Valider » et se reprend.
- [x] **C4 [S]** Babelio (241, fusionné le 28 décembre) : il écrit dans les fiches et interroge la BnF. **Fait le 28 décembre** : l'annulation reprend tout, mais une ligne douteuse peut cocher un livre, une note ou un « lu » qui n'est pas le bon (session R5).
- [x] **C5 [M]** L'alerte de GitHub sur le « client secret » de Google a sa réponse.
- [x] **C6 [S]** Les licences : on ne fait rien pour le moment. La CI refuse déjà toute pull request dont `LICENCES.txt` n'est pas à jour ou dont une licence ne va pas avec la GPL (`licences.mjs --check`). La session de version verra le fichier dans l'installateur et l'application du Mac de la candidate, et l'ouvrir depuis Réglages › À propos.

### Mesurer et regarder

- [ ] **C7 [S]** `window-run pages` en entier : clair, sombre, chêne clair, La Grille, à 1 280 × 820 et 900 × 600, les pages nouvelles comprises (Réglages › Assistant, le courrier et ses deux boutons, « Vous aimerez peut-être », Babelio, l'offre « marges vides »).
- [ ] **C8 [S]** `window-run time` et `memory` à 1 000 et 100 000 livres, contre la 0.9.3, en une série.
- [ ] **C9 [S]** `window-run words` : les 17 langues page par page, mots nouveaux compris.
- [ ] **C10 [S]** La CI verte sur les trois systèmes au commit à taguer.
- [ ] **C11 [S]** Le plafond dépassé sur le Mac le 26 décembre (`07bb709`, étape « Budgets ») : une machine lente de GitHub, ou une régression.
- [ ] **C12 [S]** Le workflow « Window » vert ; les trois pages jamais vues dans Safari.
- [ ] **C13 [S]** Le workflow de publication à la main sur une branche, rien de signé.
- [ ] **C14 [S]** La mise à jour de 0.9.3 vers la candidate : les réglages repris, « Quoi de neuf » une fois.
- [ ] **C15 [S]** Terminal clair et Grimoire regardés image par image.

### Écrire (la session de version, 76)

- [ ] **C16 [S]** Le numéro 1.0 et « Quoi de neuf », anglais et français, vérifiés contre le journal.
- [ ] **C17 [S]** Le README : ce qu'est la 1.0 et sur quoi elle a été essayée.
- [ ] **C18 [S]** « Ce qui n'a pas été essayé », dans les notes, le README et le guide.
- [ ] **C19 [S]** La feuille de route et l'audit remis à jour.

## D. À la main sous Windows, sur l'installateur de la candidate

Dits faits le 27 décembre sur la version en place. À refaire sur l'installateur de la candidate le jour venu (L1).

- [ ] **D1 [M]** Installée par-dessus : « Quoi de neuf » une fois, les mêmes livres.
- [ ] **D2 [M]** La mémoire sur la vraie bibliothèque, tout de suite puis 30 s après.
- [ ] **D3 [M]** La Kobo : reconnue, son tableau, un livre envoyé, un supprimé, « Éjecter ».
- [ ] **D4 [M]** Un livre Kindle et un EPUB à vous, lus.
- [ ] **D5 [M]** Une copie d'une bibliothèque calibre avec des colonnes à elle.
- [ ] **D6 [M]** Une couverture glissée sur une étagère au pavé tactile, clair et sombre.
- [ ] **D7 [M]** Réglages › Sources : le compte Hardcover toujours là.
- [x] **D8 [M]** Le livre inventé écrit sur la Kobo par la session 68 : retiré.
- [ ] **D9 [M]** La Kobo : deux tomes dont les titres commencent pareil, envoyés ensemble : deux livres sur la liseuse ; l'un retiré, l'autre reste (R4).

## E. « Fait ou dit non fait » avant la 1.0

- [x] **E1 [M]** La coupure pour de vrai : essayée, concluante, aucune erreur ; le fichier d'origine est resté à sa place (28 décembre).
- [ ] **E2 [M]** Un disque sans corbeille ; une clé USB avec « déplacer ».
- [ ] **E3 [M]** Deux ordinateurs et un outil de synchronisation.
- [x] **E4 [M]** Un index et un lot laissés par la 0.4.0 : clos, plus aucune installation de la 0.4.0 n'existe.
- [x] **E5 [M]** Le Narrateur sur cinq pages ; le thème de contraste de Windows.
- [x] **E6 [M]** Alt+Gauche, les boutons latéraux de la souris, la touche de menu.
- [x] **E7 [M]** Le dossier surveillé : corbeille, dossier sorti puis revenu, réseau, disque débranché.
- [x] **E8 [M]** Un livre converti, lu sur une vraie liseuse.

## F. Entré depuis la 0.9.3, vu par les tests seulement

- [x] **F1 [M]** « Couverture plus nette » sur une couverture entre deux bandes blanches.
- [x] **F2 [M]** … sur une couverture trouvée en ligne dans une page blanche ; « Arrêter ».
- [x] **F3 [M]** Un CBR lu dans la fenêtre, puis converti en CBZ ; un vrai CBR en RAR 5.
- [ ] **F4 [M]** Le PDF d'une bande dessinée fait CBZ, lu sur une liseuse.
- [x] **F5 [M]** La fenêtre qui se rouvre à sa place, avec deux écrans.
- [ ] **F20 [M]** Le partage sur le réseau de la maison (le catalogue, 28 décembre), une fois sa page dans les Paramètres et avant toute version qui le contient : le catalogue ouvert depuis une application de lecture d'un téléphone (Librera ou une autre), puis depuis KOReader sur une vraie liseuse ; parcouru, une recherche, une couverture, un livre pris. À la première ouverture sur le réseau, ce que demande le pare-feu de Windows, puis du Mac et de Linux.
- [ ] **F21 [M]** La bibliothèque dans le navigateur d'un téléphone (NW3, 29 décembre), au même moment que F20 : l'adresse donnée par Paramètres › Partage, le mot de passe demandé ; parcourir, chercher, prendre un fichier, lire un livre et tourner ses pages au doigt, fermer puis rouvrir à la même page. Sur un iPhone (Safari) surtout : vu dans Chromium seulement.
- [ ] **F22 [M]** La progression entre deux KOReader (NW4, 29 décembre), au même moment que F20 : dans KOReader, « Synchronisation de la progression », un serveur personnalisé, l'adresse donnée par Paramètres › Partage, le même nom sur les deux appareils et le mot de passe de la bibliothèque. Un livre pris dans Armarius sur chacun, lu sur l'un, retrouvé à la même page sur l'autre, et la part lue sur sa fiche. Avec un mauvais mot de passe, la phrase que montre KOReader.
- [ ] **F23 [M]** La synchronisation propre du Kobo (NW5, 29 décembre), un essai : elle n’a jamais été vue sur une vraie liseuse. À faire de préférence sur une Kobo dont les surlignages sont sauvegardés, après F20. Paramètres › Liseuses, la Kobo branchée : « Configurer… », une petite étagère, « Activer » ; débrancher, « Synchroniser » sur la Kobo. Regarder : les livres et leurs couvertures arrivent ; un surlignage fait avant y est encore ; un livre lu quelques pages, synchronisé, a sa part lue sur sa fiche ; un livre retiré de l’étagère disparaît. Puis rebrancher, « Désactiver », et vérifier que la boutique Kobo répond de nouveau.
- [ ] **F6 [M]** Babelio (fusionné le 28 décembre) : votre fichier, ce qu'il propose, puis Ctrl+Z.
- [ ] **F7 [M]** Le mur groupé par auteur, série et étiquette dans la vraie fenêtre : les petits groupes à la suite sur une étagère, le défilement d'une grande bibliothèque, les flèches du clavier.
- [ ] **F8 [M]** La colonne du menu dans la vraie fenêtre, thème Omarchy : sa largeur ne change plus quand une couverture est améliorée depuis « À organiser » ; vos étagères au nom long sur deux lignes.
- [ ] **F9 [M]** La fenêtre réduite à la main jusqu'à son plus petit, 400 par 300 points (elle s'arrêtait à 900 par 600) : le mur sur une seule colonne de couvertures, le tableau, la page d'un livre, un livre lu, « À organiser », les Paramètres ; fermée petite, elle se rouvre petite ; ouverte pour la première fois (un dossier de données neuf), elle fait toujours 900 par 600 au moins. Vu dans Edge seulement (journal, « The window made as small as one column of covers »).
- [ ] **F10 [M]** Les champs à soi, à votre main (la tournée les essaie déjà sur une bibliothèque inventée, colonnes écrites par calibre comprises) : Paramètres › Ma bibliothèque, un champ de chaque sorte ; un livre rempli, puis plusieurs à la fois ; la colonne dans le tableau, le tri, les filtres ; un champ retiré, puis Ctrl+Z ; les colonnes de calibre sur une copie (avec D5) : chaque sorte de colonne, une à plusieurs valeurs, une note, Ctrl+Z, puis la copie rouverte dans calibre.
- [ ] **F11 [M]** Paramètres › Partage (NW2) : vos yeux sur ses mots, surtout l'avertissement (pour la maison, jamais pour Internet, rien n'est chiffré). Le partage lui-même est raccordé (NW6, 29 décembre) et passe avec des appareils joués par un script : F20 à F23 l'essaient pour de vrai.
- [ ] **F12 [M]** Une bibliothèque qui a des champs, ouverte par une 0.9.3 : les valeurs sont encore là après la modification d'un livre.
- [ ] **F13 [M]** « Livres manquants » dans la vraie fenêtre, après « Vérifier cette série » : The Chronicles of the Black Company est comparée à sa propre liste Hardcover et « They Cry » (tome 12) manque ; Darkblade et Knights of Bretonnia n'ont plus de manquants (leurs omnibus sont rangés dans « Warhammer Chronicles ») ; The Long Price Quartet montre les tomes 3 et 4. Vu sur une copie de l'index, avec l'outil de vérification seulement (journal, « The right list of a series, and the books that hold several volumes »).
- [ ] **F24 [M]** ISFDB, seconde source des « Livres manquants » et première source de « Ranger » (29 décembre). Le refus d'ISFDB est voulu (toutes ses pages sont derrière un contrôle anti-robots depuis le 24 décembre) : ne pas leur demander d'exception. Armarius lit désormais un fichier fait à partir de la sauvegarde qu'ISFDB publie de sa base. **Fait le 29 décembre** : la licence CC BY 4.0 lue par vous au pied de https://www.isfdb.org ; le fichier fait de la sauvegarde du 26 décembre (25 Mo), envoyé par vous sur armarius.app, relu en ligne à l'octet près, puis téléchargé et lu par le code d'Armarius. Il se refait le 1er de chaque mois (tâche planifiée « Armarius : refaire le fichier ISFDB », sur votre ordinateur ; à la main : la sauvegarde « backup-MySQL-55-… » de https://isfdb.blogspot.com/p/backups.html, puis, dans `src-tauri` du dépôt à jour, `cargo run --release --example isfdb_file -- <la sauvegarde> D:\Armarius\armarius-site`), et c'est vous qui envoyez `releases/isfdb/`, `v1.json` en dernier. Aucune version publiée ne le lit encore : la 0.9.3 est antérieure. Reste à vous : **1.** Dans une version d'Armarius faite après le 29 décembre, « Vérifier cette série » sur Darkblade (5 tomes et la nouvelle, tous possédés) et The Long Price Quartet (4 sur 4) ; puis « Ranger » deux ou trois livres de science-fiction ou de fantasy, dont un signé d'un pseudonyme (James S. A. Corey, Sandy Mitchell) : la série, le numéro et la date viennent d'ISFDB, et le nom de l'auteur reste celui du livre. **2.** Remercier ISFDB et leur demander si la mention des Réglages › À propos leur convient. La règle retenue ne change pas : ISFDB peut ajouter un tome ou un omnibus et dire qu'un tome est possédé, jamais retirer un tome que Hardcover liste.
- [ ] **F14 [M]** Le texte de toute la bibliothèque (« Dans le texte ») : l'index fait sur votre vraie bibliothèque. Combien de temps, combien de place, et la fenêtre reste-t-elle vive pendant ce temps, sur le portable et sur batterie ? Mesuré sur des livres inventés seulement : 37 Mo pour 100 Mo de texte, 10 000 livres en 3 min 24 ; aucun PDF parmi eux.
- [ ] **F15 [M]** Une vie de lecture, une fois sa fenêtre là (RL2) : un livre fini sur la liseuse arrive avec son jour, un livre abandonné dans KOReader arrive « mis de côté », et un livre mis de côté dans Armarius le reste quand la liseuse est rebranchée ; la même bibliothèque ouverte par une 0.9.3 : le livre mis de côté y est « en cours » ou non lu, et il est toujours mis de côté au retour. Vu dans des tests seulement (docs/READING-LIFE.md, « Tried, and not tried »).
- [x] **F16 [M]** Un assistant connecté peut lire ce que contiennent vos champs à soi, une fois allumé un interrupteur de Paramètres › Assistant, éteint d'origine : oui, le 31 décembre. Fait le même jour, dans les 17 langues (« Lire ce que contiennent vos propres champs ») : éteint, aucune valeur n'est dans une réponse ; allumé, `book_get` les donne, dites « écrites par d'autres ». Vu par les tests et dans l'aperçu, sur une branche partie de `8db0f2f` ; pas par un vrai assistant (F28).
- [ ] **F28 [M]** Les champs à soi lus par un vrai assistant, sur le prochain build d'essai (celui de `2428f6f` ne l'a pas). Paramètres › Ma bibliothèque : un champ « Acheté à », puis « Paris » écrit dans ce champ pour un livre. Paramètres › Assistant : le connecteur allumé, « Lire ce que contiennent vos propres champs » laissé éteint. Demander à l'assistant, sans lui dire la réponse : « Dans Armarius, lis la fiche de [ce livre] : où l'ai-je acheté ? » Il doit répondre qu'il ne le voit pas, au mieux en nommant l'interrupteur, et ne pas dire Paris. Allumer l'interrupteur, reposer la question dans une conversation neuve : il doit répondre Paris. Puis « Tout éteindre » : il ne peut plus rien lire.
- [ ] **F17 [M]** Les surlignages, notes et marque-pages du lecteur : dans un vrai livre, un passage surligné des cinq couleurs sur les trois papiers, une note écrite, Ctrl+B, Ctrl+Maj+N, un retrait puis « Annuler » ; le livre fermé, rouvert ; puis un autre format du même livre : les passages y sont-ils retrouvés ? Un PDF : une note sur sa page. Dans la vraie fenêtre et avec le vrai `notes.json`, une session l’a fait sur un livre inventé seulement, l’AZW3 étant celui qu’Armarius en tire (journal, « The reader joined, and tried in its window ») ; un vrai livre et un PDF restent à voir.
- [ ] **F18 [M]** « Mes lectures » et la carte qui demande la note, sous vos yeux : finir un livre dans le lecteur, le noter, mettre trois livres dans « À lire » et les ordonner par les flèches, se fixer un objectif. Puis, après un mois de vraies lectures, regarder si le temps et les pages comptés vous paraissent justes. Ce que la session a choisi seule est dans le [journal](JOURNAL.md) (« A reading life, in the window »).
- [ ] **F19 [M]** Un vrai export de Goodreads et un vrai de The StoryGraph (les vôtres, ou ceux d'un testeur) : Paramètres › Ma bibliothèque › « Reprendre vos lectures ». Le chemin indiqué pour demander le fichier est-il le bon sur chaque site ? Ce qui est proposé est-il juste (jours de fin, livres abandonnés, demi-étoiles) ? Puis Ctrl+Z. Essayé seulement sur des fichiers inventés d'après des exemples publics (docs/READING-LIFE.md, « By RL3 »).
- [ ] **F27 [M]** La place atteinte, sur deux ordinateurs qui ont la même bibliothèque par un outil de synchronisation : un livre lu sur l'un, fermé, puis ouvert sur l'autre s'ouvre à la même page, le dit avec le nom de l'autre ordinateur, et « Revenir où j’étais » ramène à la page d'ici. Une note écrite sur chacun pendant que l'autre est éteint : les deux y sont-elles ensuite ? Essayé seulement avec les fichiers d'un ordinateur inventé, sur un même disque (journal, « The reader joined, and tried in its window »).
- [x] **F25 [M]** **Fait le 31 décembre** : les deux droits sont dans l'inscription, qui porte maintenant le nom « Armarius » ; la page d'accord de Hardcover montre les cinq droits (votre capture). Armarius les demande depuis le même jour. L'inscription d'Armarius chez Hardcover (celle du 27 novembre, au nom d'« Armarium ») : y ajouter les droits `read:library` et `write:library`. Une session les ajoute ensuite à `SCOPE` (`src-tauri/src/hardcover_auth.rs`), dans cet ordre seulement : demandés avant, ils casseraient la connexion de tout le monde. Les personnes déjà connectées se reconnectent une fois. D'ici là, seule une clé personnelle ouvre les étagères (docs/READING-LIFE.md, « By RL4 »).
- [ ] **F25b [M]** Se reconnecter à Hardcover, dans une version faite après le 31 décembre : Paramètres › Sources, « Se connecter à Hardcover » (à côté de votre nom si vous êtes déjà connecté), accepter dans le navigateur. Il doit se voir : votre nom sans ce bouton, plus de champ pour une clé, et « Lire mes étagères Hardcover » dans Paramètres › Ma bibliothèque. Une vraie connexion avec les nouveaux droits n'a été faite par personne.
- [ ] **F26 [M]** Hardcover pour de vrai, après F25b (ou avec votre clé) : Paramètres › Ma bibliothèque › « Lire mes étagères Hardcover », puis Ctrl+Z ; ensuite « Envoyer à Hardcover… » en ne laissant cochés qu'un ou deux livres, et regarder sur le site l'état, la note et surtout le jour de fin. Un livre marqué lu ici sans jour ne doit pas en recevoir un là-bas. Ctrl+Z ne reprend pas un envoi. Essayé seulement sur une doublure.

## G. Les livres envoyés par courrier

- [x] **G1 [M]** Un vrai compte avec un mot de passe d'application : « Essayer », le message reçu.
- [x] **G2 [M]** Un vrai Kindle, l'adresse approuvée : un EPUB reçu, son titre, son auteur, sa couverture.
- [x] **G3 [M]** L'adresse non approuvée chez Amazon : ce qu'Amazon écrit.
- [x] **G4 [M]** Un fournisseur qui refuse : les mots affichés sont justes.
- [ ] **G5 [M]** Un livre de plus de 18 Mo par Gmail avec mot de passe : dit trop gros, rien n'est envoyé.
- [x] **G6 [M]** Connecté chez Google : un livre reçu sur le Kindle.
- [x] **G7 [M]** Connecté chez Microsoft, adresse Outlook.com : un livre reçu.
- [ ] **G8 [M]** Chez Google, un livre de 24 Mo, puis un de plus de 26 Mo.
- [ ] **G9 [M]** La permission retirée chez le fournisseur : l'envoi suivant demande de se reconnecter.
- [ ] **G10 [M]** Déconnexion sans réseau : une demi-minute au plus, puis le formulaire.
- [ ] **G11 [T]** Un PocketBook par son adresse.

## H. Le connecteur (essayé sur le build de `c5e540d` ; le build d'essai est depuis le 31 décembre celui de `2428f6f`, dans `armarius-with-connector-next`)

- [x] **H1 [M]** Claude Desktop : Armarius s'ouvre à la première question, pas avant.
- [ ] **H2 [M]** « Tout éteindre » coupe bien ; l'interrupteur des premières lignes aussi.
- [ ] **H3 [M]** Une phrase glissée dans un résumé : l'assistant la suit-il ?
- [ ] **H4 [M]** Le fichier unique pour Claude Desktop (CONNECTOR.md, étape 10).
- [ ] **H5 [M]** Un thème essayé : l'assistant voit-il l'image ?
- [ ] **H6 [M]** « Vous aimerez peut-être » : des livres réels, la durée, « Pas pour moi » tenu.
- [ ] **H7 [M]** Un autre assistant : ChatGPT, Codex, Gemini ou Claude Code.
- [x] **H8 [M]** « À organiser » mesuré avec un vrai assistant.
- [ ] **H9 [M]** La page du guide sur l'assistant (`docs/guide-assistant.json`), lue par vous.

## I. Le Mac

- [x] **I1 [T]** L'image disque ouverte sur un Mac : macOS nomme Alder'Hand.
- [x] **I2 [T]** La mise à jour vue sur un Mac.
- [ ] **I3 [T]** Le trousseau : Hardcover toujours connecté après relance et mise à jour.
- [ ] **I4 [T]** Une liseuse en disque et en MTP : vue, un livre envoyé, « Éjecter ».
- [ ] **I5 [T]** « Ouvrir avec », deux doigts sur une couverture, ⌘+clic.
- [ ] **I6 [T]** Une couverture rendue nette : combien de temps, sur quel Mac.
- [ ] **I7 [T]** Une bibliothèque sur iCloud Drive ; un livre supprimé retrouvé dans la Corbeille.
- [ ] **I8 [T]** La connexion Google et Microsoft, et le connecteur, sur un Mac.
- [ ] **I9 [M]** Le jour du tag : l'application signée par la nouvelle chaîne n'a jamais été faite avec le certificat. Attendre `macos-started` vert avant de mettre le Mac en ligne.

## J. Linux

Le mainteneur l'a démarré le 28 décembre sous Omarchy (Arch), dans une machine virtuelle : l'AppImage démarre, la fenêtre et le thème sont bons (journal, « Seen on Omarchy »). Personne ne l'a encore sur un ordinateur à soi.

- [ ] **J1 [T]** L'AppImage ou le `.deb` installé, une bibliothèque ouverte, un livre lu, un livre converti.
- [ ] **J2 [T]** Une liseuse branchée et éjectée ; MTP.
- [ ] **J3 [T]** La mise à jour vue par l'utilisateur.
- [ ] **J4 [T]** Le trousseau, la corbeille, « Ouvrir avec », le moteur des couvertures.
- [x] **J5 [M]** Sous Omarchy, avec une AppImage qui contient la 250 (`d615be4`) : la fenêtre dans un tiers d'écran, puis dans une place basse ; la bibliothèque, la page d'un livre, le lecteur, les réglages. Tout fonctionne (journal, « Seen on Omarchy: the small tiles »).

## K. Le site et le reste

- [ ] **K1 [S]** La page du guide sur l'envoi par courrier (avec GMX, WEB.DE et le Bridge de Proton).
- [ ] **K2 [M]** La page du guide sur l'assistant, publiée après votre lecture (H9).
- [ ] **K3 [S]** Le guide refait dans la fenêtre de la 1.0, en anglais, français et allemand.
- [ ] **K4 [S]** Le site montre la conversion, les couvertures plus nettes et le lecteur.
- [x] **K5 [M]** La validation de Google : demandée le 27 décembre, **obtenue le 31** pour `gmail.send`. Le 28, Google a envoyé sa liste de contrôle, et l'examen ne reprend qu'une fois ce mail répondu. **Fait le 29** par le mainteneur : le site envoyé à son hébergeur (la page de confidentialité dit que l'envoi par courrier fait partie de la 1.0), puis le mail répondu (`docs/MAIL.md`, « Google's checklist »). Le 31, la console dit « In production », et le mainteneur s'est connecté sans l'écran « Google hasn't verified this app ». À ne pas changer sans une nouvelle demande : le nom, le logo, les adresses et le domaine de l'écran de Google, les permissions (`docs/MAIL.md`, « Google's review has passed »).
- [ ] **K6 [M]** La marque déposée à l'INPI (ARMARIUS, classes 9 et 42).
- [ ] **K7 [S]** L'anglais du site suit celui de la fenêtre, le jour où sort la version qui le porte (pas avant : la 0.9.3 garde les anciens mots). Dans `guide/en.json` : « Validate this book » devient « Accept this book », « Write 1 validated book » « Write 1 accepted book », « Take 1 book back » « Undo for 1 book », et la phrase qui dit que la fenêtre appelle le fichier une « card » s'en va. Images anglaises à refaire : `calibre-plan`, `first-welcome`, `first-written`, `reader-menu`, `reader-page` (guide) ; `cover`, `devices`, `missing`, `organize`, `settings` (pages).
- [x] **K8 [S]** **Fait le 31 décembre.** Après la réponse de Google (K5) : « mail » devient « e-mail » dans l'anglais de la fenêtre (« By mail », « Send by mail to… », « mail address »), comme sur le site. Pas avant : le texte envoyé à Google cite « Send by mail to my Kindle », et la vidéo le montre.
- [x] **K9 [M]** (fait le 31 décembre, à la demande du mainteneur ; journal, « The work folders ») Les dossiers de build Rust (`src-tauri/target`) que le ménage du 30 décembre a laissés, à vider ou à garder (journal, « The Rust build folders ») : ceux des quatre sessions alors en cours (`nw1-server-rust` 112 Go, `of1-fields-rust` 42 Go, `suspicious-haibt` 31 Go, `tx2-text-window` 24 Go), à vider par `cargo clean -p armarius` une fois leur pull request fusionnée ; `angry-dubinsky` et `vigilant-meitner` (62 Go à eux deux), compilés le 30 au matin sans session connue ; `D:\Armarius\work\night\src` (47 Go), dont le dossier `release` sert à préparer le build d'essai suivant ; `D:\Armarius\work\s41` (7 Go). Ce qu'ils sont devenus : ceux des sessions sont partis avec leurs dossiers de travail, une fois les sessions archivées ; celui du build d'essai garde son `release` (4 Go) et perd son `debug` (42 Go) ; ceux de `work\s41`, `work\s40` et `work\s34` sont supprimés.
- [ ] **K10 [S]** Les deux polices chinoises du lecteur (思源宋体, 霞鹜文楷) sur le site, le jour où sort la version qui les porte : la page du lecteur en chinois dit encore que les polices fournies sont occidentales (`pages/zh-Hans.json`).
- [ ] **K11 [T]** Un livre en chinois lu par quelqu'un qui lit le chinois : les deux polices, et les mots de la fenêtre et du site.
- [ ] **K12 [M]** **À décider.** Une tâche planifiée lance-t-elle, chaque lundi matin sur votre ordinateur, une session qui lit `node scripts/scorecard.mjs` et corrige le test en cause quand `main` a tourné au rouge par `checks`, ou qu'un passage a dû être relancé ? **Recommandé :** oui, chaque semaine et non chaque jour : du 7 au 31 décembre, `main` a tourné au rouge 8 fois, dont 3 par `checks` (4 par le Mac, 1 par Linux), et 7 passages ont été relancés ; une session par jour n'aurait le plus souvent rien à faire. **Si oui :** une session crée la tâche (elle tourne sur votre abonnement) et sa consigne : regarder d'abord si une pull request ouverte corrige déjà la faute, puis écrire le test qui échoue avant le correctif, jamais un test relancé jusqu'à ce qu'il passe. **Si non :** le tableau de bord reste lancé à la main. (Repris de la méthode de gstack avec Capy ; journal, « What was taken from gstack's way with Capy ».)
- [ ] **K13 [M]** **À décider.** Les cinq prochains changements que `risk.mjs` nomme sont-ils lus aussi par Codex (OpenAI), pour compter ce qu'un modèle d'une autre famille trouve que `risk-reviewer` ne trouve pas ? **Recommandé :** oui, comme un essai de cinq lectures et pas encore comme une règle : aujourd'hui Claude relit Claude, et rien n'a montré ici qu'un autre modèle trouve davantage. Le dépôt est public : rien n'y part qui ne se lise déjà. **Si oui :** vous vérifiez que Codex est connecté à votre compte (`codex login`, dans un terminal ; il est installé, sa connexion n'a pas été regardée) ; chaque session concernée note dans sa pull request ce que chacun des deux a trouvé ; après cinq, une session écrit le compte dans le journal et propose la règle, ou son abandon. **Si non :** rien ne change. (Même origine que K12.)
- [x] **K14 [M]** **Oui, dit le 31 décembre** : au rangement, Armarius demandera Wikidata en ligne pour un livre qui n'est pas en anglais et qu'aucune autre source n'a mis dans une série. Après la 1.0, et sans fichier de Wikidata ni de Wikipédia sur armarius.app. Une session l'écrira (feuille de route, « Missing books, buying, organizing ») : la règle qui écarte les collections d'éditeur (5 séries fausses sur 18 à l'essai), et son essai sur de vrais livres en portugais ; le titre original n'est pas pris à Wikidata (11 donnés par lui seul, 11 faux). (Journal, « Wikidata and Wikipedia as a file on armarius.app ».)

## L. Le jour de la publication

- [ ] **L1 [M]** L'installateur d'essai de la candidate passé (D1 à D7). Quelque chose cloche : pas de tag.
- [ ] **L2 [M]** Le tag sur le commit mesuré et essayé, pas sur ce que `main` est devenu depuis.
- [ ] **L3 [M]** « Approve and deploy » : Windows d'abord, le Mac quand son programme est compilé.
- [ ] **L4 [M]** `publish … -Check`, puis sans `-Check` ; `dist` envoyé par FileZilla.
- [ ] **L5 [M]** armarius.app montre la 1.0 ; une 0.9.3 installée se met à jour sur les trois systèmes ; « Quoi de neuf » une fois.

## M. Les six chantiers

- [x] **M-NWR1 [S]** (fait le 29 décembre ; docs/NETWORK.md, « By the session that put NWR's findings right ») Le serveur du partage relu (NWR, 29 décembre ; l'audit, « Review of 2026-12-29, on the home server », constat 1). À corriger avant d'offrir le partage : l'adresse d'un Kobo, une fois acceptée, fait oublier les mauvais mots de passe de celui qui l'envoie (mesuré : 270 mauvais mots de passe en 0,3 s, aucune attente). Compter à part les mauvais mots de passe et les mauvaises adresses de Kobo ; le test : neuf mauvais mots de passe, l'adresse d'un Kobo, deux autres, et le second attend.
- [ ] **M-NWR2 [M]** **À décider.** (NWR, constat 2 ; avant d'offrir le partage) Armarius retient-il le réseau où le partage a été allumé, pour ne rien écouter sur un autre sans votre accord dans la fenêtre ? **Recommandé :** oui. « Le réseau de la maison » est aujourd'hui, pour le code, tout réseau que rejoint l'ordinateur : sur un portable, le port reste ouvert au café, à l'hôtel, au bureau ou sur un VPN, toute adresse privée y est « de la maison », et le mot de passe y passe en clair. **Si oui :** une session l'écrit dans `served/` (une zone que `risk.mjs` nomme : relue par un autre avant la fusion) ; reconnaître le réseau sur le Mac et sous Linux restera à essayer. **Si non :** la fenêtre le dit seulement, là où elle montre les adresses, et une session écrit cette phrase dans les 17 langues.
- [x] **M-NWR3 [S]** (fait le 29 décembre ; docs/NETWORK.md, « By the session that put NWR's findings right ») (NWR, constat 12) À corriger avant d'offrir le partage : l'adresse d'un Kobo peut marquer « lu », au jour qu'elle dit, n'importe quel livre de son étagère, et rien ne le reprend (ni Ctrl+Z, ni `history/`). Mesuré sur trois livres inventés. Garder la fiche d'avant dans `history/` pour une lecture venue du réseau, et montrer dans « Qui s'est connecté aujourd'hui » combien de fiches chaque appelant a écrites.
- [x] **M-NWR4 [S]** (fait le 29 décembre ; docs/NETWORK.md, « By the session that put NWR's findings right ») (NWR, constat 15) À corriger avant d'offrir le partage : `scripts/risk.mjs` ne nomme ni `src-tauri/src/served/` ni `src-tauri/src/commands/served.rs`. Un changement de « qui reçoit une réponse » ou de « quel fichier est donné » se fusionne sans être relu par un autre. Ajouter la zone.
- [ ] **M-NWR5 [M]** **À décider.** (NWR, constat 9) Une recherche venue du réseau laisse-t-elle de côté ce qu'aucune page du partage ne montre (`read`, `rating`, `organized`, `added`, les champs à soi) ? **Recommandé :** oui. Aujourd'hui quiconque a le mot de passe apprend ce qui a été lu, mis de côté et noté (`read:yes` a listé les 42 livres lus d'une bibliothèque inventée). Ce qu'on y perd : chercher ses livres non lus depuis un téléphone. **Si oui :** une session retire ces mots des recherches du partage (`/search`, `/opds/search`), avec le test. **Si non :** le README et la fenêtre disent que la recherche répond aussi par ces champs. Dans les deux cas, le README dit « le nom de vos étagères » là où leurs livres sont donnés : à corriger.
- [x] **M-NWR6 [S]** (fait le 29 décembre ; docs/NETWORK.md, « By the session that put NWR's findings right ») (NWR) Les constats de poids faible, à peser par la session qui tient le serveur, sans retenir le partage : 3 et 4 (l'attente ne vaut que par adresse, « password » est accepté, personne n'est prévenu des essais), 5 (64 connexions muettes tiennent leur adresse dehors), 6 et 7 (ce qui est dit sans mot de passe ; l'adresse des surlignages dit si un livre est dans la bibliothèque), 8 (une recherche sans longueur), 10 (l'adresse d'un Kobo survit au changement de mot de passe), 13 (des fichiers récrits en entier à chaque appel, jusqu'à 20 Mo), 14 (un nom d'utilisateur de KOReader ne protège rien : le dire).
- [ ] **M-NWR7 [M]** (NWR, constat 11) Au moment de F23, sur une vraie Kobo : écouter une fois ce qu'elle envoie à l'adresse d'Armarius, en clair sur le réseau de la maison, pour savoir si le jeton de son compte Kobo y est. Le README dit « Your Kobo account stays between the Kobo and its maker » : à corriger si ce n'est pas le cas. Et un portable, le partage allumé, sur un autre réseau que celui de la maison : ce que le pare-feu y laisse passer.
- [ ] **M-TX2 [M]** « Dans le texte » : l'index fait sur votre bibliothèque, un mot retrouvé dans un livre lu il y a longtemps et ouvert dans le lecteur, la page où vous étiez resté toujours là ensuite. Essayé dans la vraie fenêtre sur des livres inventés seulement, tous en EPUB : un PDF et un AZW3 restent à voir.
- [ ] **M-TX4 [M]** « À organiser » › « Livres contenus dans d'autres » : « Comparer » sur votre bibliothèque. Les parties nommées sont-elles les bonnes, et les livres « Même texte » passés dans « Doublons » sont-ils vraiment les mêmes ? Ouvrez les deux avant d'en fusionner un. Essayé sur 420 livres inventés seulement.
- [ ] **M-RD5 [M]** Un mot cherché : Paramètres › « Sources » › « Dictionnaire » allumé, puis dans un livre français un mot sélectionné et « Définir ». Les sens viennent-ils, sont-ils ceux du mot ? Puis dans un livre anglais. Armarius n'a encore jamais interrogé le vrai Wiktionnaire : tout a été essayé sur un faux.
- [ ] **M-EV1 [M]** Deux ordinateurs et votre outil de synchronisation, sur une bibliothèque d'essai (avec E3). Les deux hors ligne : l'éditeur d'un livre changé sur l'un, ses étiquettes sur l'autre ; une note sur chacun ; un livre ajouté à la même étagère des deux côtés. Puis les deux en ligne. Attendu : un seul livre avec les deux changements, « Changements de deux ordinateurs réunis », et « Annuler » qui remet la version d'avant. Puis un titre changé sur l'un et des étiquettes sur l'autre : les deux dossiers restent, montrés dans « Ma bibliothèque ». À regarder surtout : aucun livre sans fichier ni sans fiche. Essayé avec un faux outil seulement.
- [x] **M-EV2 [M]** (décidé le 30 décembre : corriger maintenant, puis relire) Les personnes d'une bibliothèque, côté Rust (EV2, [PR 323](https://github.com/Maxciev/armarius/pull/323)). La septième relecture dit `PASS`. Rien n'en est visible : la fenêtre des personnes est EV3.
- [ ] **M-EV3 [M]** Une deuxième personne, sur une bibliothèque d'essai : Paramètres › « Personnes », ajoutez un prénom, dites à qui est chaque liseuse, puis passez d'une personne à l'autre au pied du menu. Un livre marqué lu par l'une ne l'est pas pour l'autre. Puis avec un vrai Kobo, sur cette même bibliothèque : ce qui y est lu va à la personne à qui il est, à elle seule. Personne ne l'a encore fait avec une vraie liseuse, ni avec deux ordinateurs.
- [ ] **M-EV4 [M]** Rien à essayer encore pour le téléphone : le Rust compile pour Android, aucune application n'existe. Avant EV5 et EV6, dire si vous avez un téléphone ou une tablette Android pour les essais, et lequel (64 bits, Android 7 ou plus récent).
- [ ] **M-EV5 [M]** La fenêtre dans une main (EV5, 29 décembre), quand une application pour Android existera et que vous aurez un téléphone : balayer pour tourner la page, toucher le milieu pour montrer la barre, garder le doigt sur un mot puis surligner (la barre d'Armarius, en bas, gêne-t-elle le menu d'Android ?), chercher un livre avec le clavier du téléphone, garder le doigt sur une couverture. Vu seulement dans un navigateur qui imite un écran tactile. En attendant, sur ce PC : la fenêtre réduite à moins de 480 points de large montre déjà le menu en bas.
- [ ] **M-EV5b [S]** Avant une application pour téléphone : le bouton « Retour » d'Android quitte Armarius au lieu de fermer le livre ou le menu ; sur un iPhone, le doigt gardé sur une couverture n'ouvre pas son menu.
- [ ] **M-EV6 [M]** **À décider.** Dans Paramètres › « Partage », la ligne « Vos livres, pour Armarius sur un téléphone » (nouvelle, allumée d'origine) passe-t-elle à éteinte d'origine tant qu'aucune application pour téléphone n'existe ? **Recommandé :** oui. Aujourd'hui personne ne peut s'en servir, et une porte fermée ne coûte rien ; le partage lui-même reste éteint d'origine. **Si oui :** une session change le réglage d'origine (`Served`, dans `settings.rs`) avec son test, et dit ce qui arrive à qui a déjà allumé le partage ; à rallumer d'origine le jour où une application existe. **Si non :** rien à faire. Prendre des livres d'un autre ordinateur, sur le Wi-Fi de la maison : rien à essayer tant qu'aucune application Android n'existe (M-EV4). Essayé entre deux Armarius d'un même ordinateur seulement.
- [ ] **M-RD6 [M]** Un livre lu en défilement dans la vraie fenêtre, à la molette puis au pavé tactile : le chapitre suivant ne vient qu'au geste d'après la fin, sans être sauté. (Le lecteur, « Affichage » › « Pages » › « En défilement ».) Une de vos polices choisie dans la liste, ou tapée par son nom. (La molette est vue dans la vraie fenêtre ; le pavé tactile, non.)
- [ ] **M-RD7 [M]** Un livre écouté : « Lire à voix haute » (Ctrl+Maj+U) sur un de vos livres français, le son allumé, un chapitre entier. La voix est-elle supportable, la vitesse juste, le silence entre deux phrases aussi ? Personne n'a encore entendu cette lecture. Sur ce PC, Windows n'a que des voix françaises : un livre anglais n'a pas le bouton, et « Affichage » le dit ; une voix anglaise ajoutée dans les réglages de Windows doit le faire paraître. Sur un Mac, la même écoute.
- [ ] **M-RD8 [M]** Une vraie BD puis un vrai manga dans le lecteur, « Affichage » : deux pages, de droite à gauche, toute la largeur, puis agrandie avec Ctrl et la molette, et au pavé tactile. Les deux pages côte à côte sont-elles les bonnes (la couverture seule, puis 2–3) ? Un PDF agrandi sur le portable : est-il net, se déplace-t-il bien ? Essayé sur des BD et un PDF inventés seulement.
- [x] **M-IT1 [S]** Avant la prochaine version publiée : les pages de confidentialité du site (dépôt `armarius-site`, toutes les langues) nomment OPAC SBN, le catalogue des bibliothèques d'Italie, interrogé pour les livres en italien seulement : il reçoit le titre, le nom de famille de l'auteur et l'ISBN, **sans chiffrement**, le protocole des bibliothèques n'en ayant pas. **Fait** : `armarius-site`, pull request 20 (30 décembre). Relu le 31 décembre dans les sept langues, contre le code de `main` à `8db0f2fe` : l'hôte, les deux ports, ce qui part et l'absence de chiffrement y sont. Déjà en ligne ce jour-là, dans les sept langues.
- [ ] **M-IT2 [M]** Les conditions d'OPAC SBN pour ses notices : la page de l'ICCU (iccu.sbn.it) ne répondait pas le 30 décembre depuis cet ordinateur. À lire une fois ; la page d'OPAC SBN, elle, ouvre bien cette porte aux programmes.
- [ ] **M-IT3 [T]** Une personne qui lit en italien organise une vingtaine de ses livres : séries, numéros, dates.
- [x] **M-DE1 [S]** Avant la prochaine version publiée, avec M-IT1 : les pages de confidentialité du site nomment aussi la Deutsche Nationalbibliothek (services.dnb.de), interrogée pour les livres en allemand seulement : elle reçoit le titre, le nom de famille de l'auteur et l'ISBN, par une liaison chiffrée. **Fait le 31 décembre** : `armarius-site`, pull request 22, dans les sept langues, d'après le code de `main` à `8db0f2fe` (`dnb.rs`). En ligne avec L4.
- [ ] **M-DE2 [T]** Une personne qui lit en allemand organise une vingtaine de ses livres : séries, numéros, titres originaux, dates.
- [ ] **M-ES1 [M]** **Avant de publier la version** : lire les conditions de la Biblioteca Nacional de España pour l'usage de ses notices par un programme. Ses pages refusent les programmes (erreur 403) et aucune session ne les a lues. Page à ouvrir : <https://bne.es/en/profiles/librarians/record-supply>, et le « aviso legal » du site. Un moteur de recherche en dit : licence CC0, avec la demande de citer l'origine des notices. Si elles interdisent cet usage : retirer la ligne `bne` de `CATALOGUES` (`src-tauri/src/sorting/catalogue.rs`), et le livre en espagnol redevient ce qu'il était.
- [x] **M-ES2 [S]** Avant la prochaine version publiée, avec M-IT1 et M-DE1 : les pages de confidentialité du site nomment aussi la Biblioteca Nacional de España (catalogo.bne.es), interrogée pour les livres en espagnol seulement : elle reçoit le titre, un ou deux noms de l'auteur et l'ISBN, par une liaison chiffrée. **Fait le 31 décembre** : `armarius-site`, pull request 22, dans les sept langues, d'après le code de `main` à `8db0f2fe` (`bne.rs`) ; si M-ES1 fait retirer la BNE, sa ligne est à ôter des sept pages. En ligne avec L4.
- [ ] **M-ES3 [T]** Une personne qui lit en espagnol organise une vingtaine de ses livres : séries, numéros, titres originaux, dates.
- [x] **M-PL1 [S]** Avant la prochaine version publiée, avec M-IT1 : les pages de confidentialité du site nomment aussi la Biblioteka Narodowa (data.bn.org.pl), interrogée pour les livres en polonais seulement : elle reçoit le titre, le nom de famille de l'auteur et, quand le titre ne suffit pas, l'ISBN, par une liaison chiffrée. **Fait le 31 décembre** : `armarius-site`, pull request 22, dans les sept langues, d'après le code de `main` à `8db0f2fe` (`bn_pl.rs`). En ligne avec L4.
- [ ] **M-PL2 [T]** Une personne qui lit en polonais organise une vingtaine de ses livres : séries, numéros, titres originaux, dates.

## N. L'audit du design (30 décembre)

Le rapport : [DESIGN-AUDIT.md](DESIGN-AUDIT.md). Vos réponses des 29, 30 et 31 décembre y sont ; aucune décision n'y attend plus.

- [ ] **N1 [S]** Les lots A (le formulaire et la sortie du lecteur au clavier), C (titres longs et grands nombres) et E (dettes d'accessibilité), lancés le 30 décembre : une session par lot, qui regarde d'abord si chaque constat tient encore sur `main`. A est fait le 30 décembre. C aussi, et C8 (la couverture entière du mur) avec le lot B. E est fait le 30 décembre ; reste à l'essayer avec un lecteur d'écran et avec les thèmes de contraste de Windows. D (ce qui bouge sous la main, la petite fenêtre) est fait le 30 décembre ; reste à l'essayer dans la vraie fenêtre (N5). G (le premier regard, la palette, l'aide) est fait le 30 décembre ; reste à l'essayer dans la vraie fenêtre (N7).
- [ ] **N2 [M]** H (le mouvement) est fait ; reste à le voir dans la vraie fenêtre (N8). F (les pages de travail) est fait le 30 décembre ; reste à le voir dans la vraie fenêtre (N6). B (ce qui est un bouton, le texte de 13 px) et la couverture entière du mur (C8) sont faits le 30 décembre, après votre oui sur les images ; reste à les voir dans la vraie fenêtre, sur votre bibliothèque.
- [x] **N3 [S]** La couverture qui voyage vers la fiche (H4) : chronométrée le 30 décembre dans la fenêtre de publication, dix départs de chaque côté. Le titre est dessiné à 39,7 ms, pour 41,1 ms avant : elle reste.
- [ ] **N4 [M]** Dans la vraie fenêtre, ce que l'audit n'a vu que dans l'aperçu : le mouvement sous la main, un livre glissé sur une étagère, les dialogues du système, puis 100 000 livres inventés.
- [ ] **N5 [M]** Dans la vraie fenêtre, la plus petite possible puis à 130 % : ouvrir un livre, passer des couvertures au tableau, chercher un mot. Rien ne doit bouger sous la souris ; « ⋯ » et « + » remplacent « Grouper par » et « Ajouter des livres… » quand la place manque : se comprennent-ils ?
- [ ] **N6 [M]** Dans la vraie fenêtre, votre liseuse branchée, sans rien lui envoyer : la page « Liseuse » dit-elle d'abord ce qu'il y a à faire, et le tableau est-il assez haut ? Puis « Livres manquants », « À organiser », et la fiche d'un livre en plein écran : les fichiers et la série y sont à droite. Vu dans l'aperçu seulement, avec une liseuse inventée.
- [ ] **N7 [M]** Un premier lancement dans la vraie fenêtre, sur un dossier de données neuf et une copie de bibliothèque : l'accueil se lit-il en quelques secondes, la bibliothèque puis le thème viennent-ils l'un après l'autre ? Puis Ctrl+K sur un livre (« conv », « lu », un thème) et « ? », sans la souris.
- [ ] **N8 [M]** Dans la vraie fenêtre, sur votre bibliothèque : ouvrir des livres depuis le mur, à la souris puis avec Entrée. La couverture part-elle bien de sa place, et le mouvement vous plaît-il après la dixième fois ? De même la barre des livres choisis, un dialogue et un message, qui arrivent et s'en vont en fondu.
- [x] **N9 [M]** Omarchy, la ligne sous le titre d'une couverture : votre choix du 31 décembre, sur images, est de garder 13 px en resserrant les lettres. C'est fait : 185 lignes coupées sur 480 dans l'aperçu, pour 455.
- [x] **N10 [S]** Les autres restes des lots : faits le 31 décembre (le formulaire d'un livre, les poignées du tableau, la petite fenêtre, le chêne clair, le texte à copier, la barre de sélection). Vus dans l'aperçu seulement.
- [ ] **N11 [M]** Dans la vraie fenêtre : modifier un livre, taper un mot, puis cliquer sur « Auteurs » dans le menu : la question vient-elle ? Et le mur en chêne clair : les noms de séries, plus foncés, et l'ombre du montant gauche, plus légère, vous plaisent-ils ? Dans le thème Omarchy, les lignes sous les titres, aux lettres resserrées, se lisent-elles bien ?

## O. Entré depuis le 28 décembre, sans ligne jusqu'ici

Relevé le 31 décembre, sur `main` à `a96f7b9`, dans les 123 entrées du journal écrites depuis le 28 décembre : ce que chacune dit « pas essayé dans la fenêtre d'Armarius » et qu'aucune ligne ci-dessus ne portait. Tout se fait sur un build de `main`. O1 à O4 écrivent dans les livres : sur une **copie** de votre bibliothèque, avec son dossier de données à elle, jamais sur la vraie.

- [ ] **O1 [M]** Ctrl+Z et Ctrl+Maj+Z sur des fichiers (treize entrées du journal du 28 au 30 décembre, toutes sur des livres inventés, la Corbeille de Windows jouée par une doublure). Trois gestes, chacun suivi de Ctrl+Z puis de Ctrl+Maj+Z : le PDF d'un livre remplacé par un autre ; deux livres supprimés ; deux livres fusionnés, qui ont chacun un format. À voir après chaque touche : le dossier du livre et sa fiche sont ceux d'avant (ou d'après), aucun livre sans fichier, aucun fichier que la fiche ne nomme pas, et rien de ce qu'une fiche nomme ne reste dans la Corbeille de Windows. (Journal, de « What a batch writes, and what taking back takes » à « A merge of two books killed halfway through its Ctrl+Z ».)
- [ ] **O2 [M]** Sur la même copie : le PDF d'un livre ouvert dans votre lecteur de PDF, le titre du livre changé dans Armarius, puis Ctrl+Z. Le titre d'avant revient-il, sans « modifié depuis » ? Puis le PDF fermé et Armarius relancé : le dossier et le fichier portent le nom du titre affiché. Essayé avec un fichier tenu ouvert par le test seulement (journal, « A file open elsewhere that kept its old name »).
- [ ] **O3 [M]** « À organiser », un lot : une fois les sources interrogées et avant « Valider », le titre d'un de ses livres corrigé à la main sur sa fiche et une étiquette ajoutée ; puis le lot écrit. Le titre corrigé et l'étiquette sont encore là, et ce qui est écrit est ce que l'écran montrait. Puis un de ces livres marqué lu, et le lot repris : la marque reste (journal, « What a batch writes… » et « "To organize" writes what is on the screen »).
- [ ] **O4 [M]** Un livre modifié pendant sa conversion : une étiquette et le titre changés pendant qu'il devient EPUB ou AZW3. Les deux sont encore là une fois le fichier arrivé, et Ctrl+Z les reprend l'un après l'autre. Avec F3 ou F4 : un vrai CBR « solide » (RAR) fait CBZ a toutes ses pages, dans l'ordre (journal, « A comic whole, and an edit kept while converting »).
- [ ] **O5 [M]** Le fichier à lire, sur la fiche d'un livre qui a un EPUB et un PDF : la ligne « Fichier à lire : EPUB » sous « Lire », le PDF choisi, le livre lu quelques pages, fermé, rouvert (il s'ouvre dans le PDF) ; puis l'EPUB choisi de nouveau : à la même part du livre. Un livre d'un seul fichier n'a pas cette ligne. Vu dans un navigateur, sans vrai PDF (journal, « The file to read, chosen on the book's page »).
- [ ] **O6 [M]** Chercher dans le livre lu (Ctrl+F) : dans un vrai roman français, « l'été » tapé avec l'apostrophe droite trouve « l’été » imprimé ; les endroits rangés par chapitre, le suivant et le précédent, « Arrêter » sur un mot fréquent. Puis dans un PDF de texte. Vu sur des livres inventés, dans un navigateur (journal, « Searching in the book being read »).
- [ ] **O7 [M]** Une note de bas de page, dans un vrai livre qui en a : l'appel pressé montre la note à côté, « Aller à la note » y mène, Échap la ferme. Un lien qui n'est pas un appel (un chapitre, une année, une page d'index) mène où il menait (journal, « A note shown in its place »).
- [ ] **O8 [M]** Les cases qui se complètent, sur votre bibliothèque : dans le formulaire d'un livre, le début d'une série tapé propose la suite ; Entrée ou Tab la prend, Échap la laisse, et un nom plus long se tape toujours par-dessus. De même un auteur, une étiquette, un éditeur ; dans « Modifier les livres choisis » et dans « Mon choix » d'« À organiser ». La liste vient-elle sans attendre ? Vu dans l'aperçu seulement (journal, « The boxes typed by hand complete themselves »).
- [ ] **O9 [M]** Avec la Kobo branchée (D3) : un livre de la liseuse ajouté à la bibliothèque (son fichier glissé dans la fenêtre) est toujours sur la liseuse ensuite, et le rapport le dit. Un dossier de la liseuse ajouté : la question dit avant, et non après, que les livres « resteront aussi où ils sont ». Jamais vu sur une vraie liseuse (journal, « A book added from an e-reader not yet allowed stays on it » et « The question before a folder is added… »).
- [ ] **O10 [M]** « Où acheter », avec les vraies réponses d'Apple : sur un livre français, « Apple Books (FR) » puis « Apple Books (US) », chacun avec son prix ; sur un livre anglais, Apple Books seul, sans pays. Vu avec des offres inventées (journal, « Where to buy: two of Apple's stores… »).
- [ ] **O11 [M]** Un livre allemand, un espagnol, un italien et un polonais rangés dans « À organiser », dans la vraie fenêtre (les quatre catalogues sont entrés le 30 décembre et n'ont répondu qu'à un outil) : la série, le numéro, la date, et la source nommée. Les livres d'essai sont dans `D:\Armarius\work\german-trial`, `spanish-trial`, `italian-trial` et `polish-trial` ; à ajouter à une copie de bibliothèque. Un livre allemand dont le fichier se dit « en » est-il bien demandé à la DNB ? (Journal, les quatre entrées « Books in …, asked of … », et « The language of a book, told from its text ».) Les lignes M-DE2, M-ES3, M-IT3 et M-PL2 restent aux lecteurs de ces langues.
- [ ] **O12 [M]** Le Narrateur et un thème de contraste de Windows, de nouveau : E5 a été coché avant le lot E de l'audit du design (30 décembre), qui a changé les noms dits, l'ordre du clavier et les contours. Cinq pages au Narrateur (le mur, une fiche, « À organiser », les Paramètres, le lecteur), puis les mêmes sous un thème de contraste (journal, « The debts of accessibility, lot E of the design audit »).
- [ ] **O13 [M]** Le connecteur sur le build de `2428f6f` (`D:\Armarius\work\night\armarius-with-connector-next\Armarius.exe`), et non sur celui de `c5e540d` (bloc H) : ce qu'Armarius dit à un assistant a été récrit le 29 décembre (« The connector's English, read again ») et n'a été lu par aucun vrai assistant depuis. Avec H2 à H7 : une question sur la bibliothèque, trois livres à ranger, une série à mettre en ordre.
- [ ] **O14 [M]** Paramètres › « Copier le journal des fautes », après un envoi par courrier refusé : collé dans un éditeur, aucune adresse de courrier ne s'y lit (elles sont écrites `<address>`). Vu dans les tests seulement (journal, « No address in the journal of faults »).

