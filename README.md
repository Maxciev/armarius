# Librarian

Une bibliothèque numérique bien rangée : métadonnées justes et sourcées, séries dans l'ordre de lecture, livres manquants et nouvelles sorties, couvertures HD. Tout est validé par vous avant d'être écrit.

> Projet en tout début de développement. Nom de travail.

## Principes

- **Rien n'est écrit sans votre accord** : chaque changement est proposé, avec sa source, puis sauvegardé et contrôlé.
- **Pas de serveur** : la bibliothèque est un dossier, que vous placez où vous voulez (votre disque, Google Drive, Dropbox, iCloud, OneDrive, Syncthing, ou votre propre serveur).
- **Simple par défaut, réglable à fond** pour qui le souhaite.
- **Pensé pour l'IA** : connecteur MCP (Claude Desktop) ou clé API, au choix. Sans IA, ça marche aussi.
- **Logiciel libre** : GPL v3.

## Développer

Prérequis : [Node.js](https://nodejs.org) et [pnpm](https://pnpm.io), [Rust](https://rustup.rs), et sous Windows les outils C++ de Visual Studio (voir les [prérequis Tauri](https://tauri.app/start/prerequisites/)).

```sh
pnpm install
pnpm tauri dev      # lance l'application en mode développement
pnpm tauri build    # fabrique l'installeur
```

Pile technique : [Tauri 2](https://tauri.app), React et TypeScript, SQLite.

## Licence

[GNU GPL v3 ou ultérieure](LICENSE).
