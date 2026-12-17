# Lot 4 — Addon et données

Suite du tri du 16 décembre 2026 (`PISTES-2026-12.md` §6). Travail sur place, sans commit, sans publication,
sans mise en ligne.

## ForeverDB.net : ce que l'essai de la clé a montré (16 décembre 2026)

- La clé de Brice fonctionne : offre gratuite, **5 000 appels par jour, 30 par minute**, crédit obligatoire
  (lien visible vers https://foreverdb.net partout où la donnée s'affiche). Pas d'abonnement demandé.
- Licence des données : GPL-3.0 avec clause de crédit. Pas de cours de l'hôtel des ventes.
- Les noms de talents restent en anglais dans la réponse d'une classe, même avec `lang=fr` ; le nom français
  vient de la page du sort (un appel par talent).
- Les textes portent des caractères invisibles entre les mots (une marque de leur côté). Le fichier gardé les
  conserve ; l'application les retire seulement à l'affichage, sinon la police dessine des carrés.

## Choix d'architecture

Même schéma que le Codex wago.tools : **un outil lancé depuis le PC de Brice** lit ForeverDB et prépare un
fichier par classe ; **le serveur ne fait que servir ces fichiers au groupe**. Le serveur n'appelle jamais
ForeverDB et n'a pas besoin de la clé pour tourner (la copie posée sur le VPS le 16 décembre ne sert donc pas
encore). Les données ne sont pas dans le dépôt public ni dans l'installeur.

## Fait : les arbres de talents

- `grimoire talents [--classe paladin] [--sortie dossier]` ([src/codex_foreverdb.rs](../src/codex_foreverdb.rs)) :
  arbre de chaque classe en français, rangé dans `%LOCALAPPDATA%\LaTaverneNative\codex-cache\foreverdb\`.
  Environ 52 appels et 2 minutes par classe.
- Serveur, **en local seulement** : `POST /v1/codex/talents` (code du groupe + classe) lit
  `<état>.codex/talents-<classe>.json`. Neuf noms de classe acceptés, rien d'autre ne peut nommer un fichier.
- Application : onglet Talents de la fiche ([src/ui_talents.rs](../src/ui_talents.rs)). Les trois arbres avec
  toutes les cases, les points du personnage, les liens de prérequis, le détail au survol (rang, niveau requis,
  texte du rang, rang suivant). Copie gardée sur le PC, redemandée au bout de 7 jours. Sans serveur à jour ou
  hors ligne sans copie : la liste d'avant, avec une ligne qui dit pourquoi.
- Crédit « Data from ForeverDB.net » avec lien sous les arbres et dans chaque bulle.
- Pas d'icônes de talents : celles de ForeverDB sont sur leur site, qu'ils demandent de ne pas appeler depuis
  une application. Les cases portent le nom du talent.

## Pour mettre en ligne (accord de Brice requis au moment de le faire)

1. Construire et déployer l'image du serveur. **Elle embarque aussi le « Je ne viens pas » du lot 1.**
2. Copier les neuf fichiers dans le dossier d'état du serveur (`<état>.codex/`).
3. Publier l'application (clé de signature sur ce PC).

## Reste dans le lot

- Points d'héritage et talents non appris dans le relevé de l'addon (essai en jeu par Brice).
- Classements (héritage, score d'équipement).
- Recettes de tous les métiers et meilleur équipement par spé (ForeverDB) pour l'Atelier et les guides.
- Page des sorties complète (modifier une sortie, récurrence, placement par l'organisateur).
