# La Taverne — statut du sprint

Ce fichier est la seule vue d'ensemble. Il est mis à jour à chaque commit qui change l'état d'une brique.
Les `NOUVEAUTES-x.md` gardent le détail de chaque version.

Dernière mise à jour : 12 décembre 2026.

## Échelle d'état

`idée` → `cadré` → `codé` → `testé hors jeu` → `essayé en jeu` → `déployé` (serveur) → `publié` (les amis l'ont)

**Pour qui** : `moi` (Brice / Groki uniquement), `groupe` (tous les joueurs de la bande).

## Où en sont les versions

| Version | Contenu | Branche / PR | Serveur | Client chez les amis |
|---|---|---|---|---|
| 0.6.0 | mémoire du groupe | `main` | déployé | **publiée** (dernière version distribuée) |
| 0.7.0 | partage d'écran, présence dans les salons | PR contactcapai/la-taverne-native#1, ouverte | déployé (`native-20261129-r1`) | publiée dans la 0.8.0 (12/12) |
| 0.8.0 | Grimoire (empilé sur la 0.7) | PR contactcapai/la-taverne-native#2, ouverte | déployé (`native-20261130-r3`, puis Codex `native-20261201-r1`) | publiée le 12 décembre 2026, compilée et signée sur le PC fixe ; l'exe n'a pas été lancé avant publication |
| 1.0.0 | refonte de l'interface « Le Feu de camp » ([NOUVEAUTES-1.0.0.md](NOUVEAUTES-1.0.0.md)) | `feature/1.0.0-feu-de-camp` | inchangé | publiée le 12 décembre 2026 ; vérifiée sur captures, pas essayée à la souris avant publication |
| 1.0.1 | sélecteur de partage d'écran : nom de l'application en premier ([NOUVEAUTES-1.0.1.md](NOUVEAUTES-1.0.1.md)) | `feature/1.0.0-feu-de-camp` | inchangé | publiée le 12 décembre 2026 ; sélecteur non vu à l'écran avant publication |
| 1.1.0 | décors de saison, Noël en premier ([NOUVEAUTES-1.1.0.md](NOUVEAUTES-1.1.0.md)) | `feature/1.1.0-decor-de-saison` (PR contactcapai/la-taverne-native#3) | inchangé | publiée le 15 décembre 2026 ; vérifiée sur captures, pas essayée à la souris avant publication |
| 1.1.1 | bonnet au-dessus du médaillon, grelots de Noël, carnet en cartes, 36 portraits par race, classe et sexe ([NOUVEAUTES-1.1.1.md](NOUVEAUTES-1.1.1.md)) | `feature/1.1.0-decor-de-saison` (PR contactcapai/la-taverne-native#3) | inchangé | publiée le 15 décembre 2026 ; vérifiée sur captures, pas essayée à la souris avant publication |
| 1.1.2 | les 42 portraits dans le choix du profil, partagés comme une petite image pour les versions plus anciennes ([NOUVEAUTES-1.1.2.md](NOUVEAUTES-1.1.2.md)) | `feature/1.1.0-decor-de-saison` (PR contactcapai/la-taverne-native#3) | inchangé | **publiée le 15 décembre 2026** (dernière version distribuée) ; vérifiée sur captures, pas essayée à la souris ni entre deux postes avant publication |
| Addon 0.6.2 | relevé complet | dans la 0.8 | — | pas publié ; 0.6.1 essayée en jeu, 0.6.2 seulement testée hors jeu |
| Taverne web | La Taverne dans un navigateur | branche `docs/cadrage-taverne-web` | — | cadré seulement |

## Briques

### Groupe (la Taverne)
| Brique | État | Pour qui | Limite connue |
|---|---|---|---|
| Vocal, effets de voix par race, micro / raccourci | publié | groupe | — |
| Jukebox partagé (YouTube) | publié | groupe | — |
| Outils du jukebox hors de l'exe (téléchargés une fois, au premier usage) | **testé + outils déposés sur le serveur** (1/12) | groupe | exe 217 → 85 Mo ; voir « Allègement » ci-dessous |
| Discussion + images | publié | groupe | — |
| **Fil du salon compact** (12/12) : une ligne par message (heure, nom en couleur, texte), arrivées et départs en ligne discrète, séparateurs de jour ; recherche, filtre et menu sur la ligne du titre ; saisie sur une ligne avec menu « + » (image, capture, objet WoW) ; bannière réduite à 72 px, barres haute et basse amincies ; textes d’aide grisés partout ; fenêtres de réglages sans repli, tenues entre les deux barres | **codé, 227 tests OK, vu sur les 35 captures hors ligne** (1250×820 et 940×640) ; pas commité, pas publié | groupe | jamais essayé dans un vrai salon connecté ; captures dans `livrables/ux-salon-2026-12-12` |
| Calendrier du groupe, rappels, annonces Discord | publié | groupe | — |
| **Calendrier des raids** : sorties de 5, 10, 20 ou 40, rôles réglables (composition par défaut 2/3/5, 3/5/12, 5/10/25), inscription « Je viens », « Peut-être » ou « Remplaçant », composition affichée (Tank 1/2…). Les clients 0.7 et avant reçoivent une vue compatible (sorties de 5, inscrits fermes) | **serveur déployé** (`native-20261201-r2`, 1/12) ; client à publier | groupe | les amis ne voient les raids qu’après la mise à jour du client ; sorties récurrentes pas faites ; retour arrière du serveur : un calendrier avec un raid empêcherait une ancienne API de démarrer (voir STATUT, déploiement) |
| Carnet d'aventures (fiches perso, sacs, équipement, quêtes Dungeon Journal) | publié | groupe | chacun ne voit que ses propres persos en détail |
| Atelier (artisanat, AHledger web, prix) | publié | groupe | — |
| Mémoire du groupe (« qui fabrique quoi ») | publié | groupe | — |
| **Préparation de sortie** : case « Partager aussi ma préparation » (quêtes de donjon prises ou faites, verrous en cours, durabilité ; jamais l’or ni les sacs) ; dans le calendrier, volet « Préparation » de chaque sortie : par inscrit, durabilité, verrou sur ce lieu, quêtes du donjon encore à prendre | **serveur déployé** (`native-20261201-r3`, 1/12) ; client à publier | groupe | les quêtes du donjon viennent du journal (ForeverDungeonJournal) du PC qui regarde ; un serveur non mis à jour ignore le bloc |
| Partage d'écran (+ son) | déployé | groupe | client non publié |
| Voir qui est dans les salons sans entrer | déployé | groupe | client non publié |

### Personnel (le Grimoire)
| Brique | État | Pour qui | Limite connue |
|---|---|---|---|
| Addon : relevé complet (argent, rép., quêtes, sorts, banque…) | essayé en jeu (0.6.1) | toutes classes | talents (`C_Traits`) et compétences absents sur Forever |
| **Addon 0.7.0** : classe exacte (`classFile`), race, sexe ; spécialisation et double spé ; talents par `C_Traits` (Forever) ; verrous d’instance avec leur fin. Appli : spé sous le nom, onglet Talents, verrous dans le résumé, filtre des quêtes de classe par la classe exacte | **codé, testé hors jeu** (1/12) | toutes classes | à essayer en jeu (WoW fermé pour que l’appli installe la 0.7.0) |
| Archive locale datée + `etat_actuel.json` | testé hors jeu | moi | dossier proposé = `D:\COWORK\wow\base\releves` |
| Prix Auctionator | testé hors jeu | moi | royaume « PvE Horde » |
| Base Grimoire sur le serveur (SQLite) | déployé | **moi seul** | une seule clé (`TAVERNE_GRIMOIRE_KEY`) = un seul joueur |
| Référentiel GearQuest | déployé | **paladin seul** | ingéré avec `--classes PALADIN` (toutes classes : 213 Mo) ; licence GearQuest inconnue → pas redistribuable |
| Guide Polestar « équipement » | déployé + bouton client | **paladin prot seul** | spécialisation `protection` écrite en dur dans le client |
| **Fiche personnage complète** : or, monnaies (Faveur), position, xp et repos, durabilité, caractéristiques ; onglets Banque, Réputations, Quêtes (journal, terminées, commissions) | **vu et validé par Brice** (1/12) | groupe | à voir dans l'application lancée ; rien de ces sections n'est partagé (salon ni groupe) |
| **Onglet Guides** : chaque guide généré est gardé sur le PC (20 derniers par perso, `%LOCALAPPDATA%\LaTaverneNative\guides\<guid>\`), étapes lisibles, « Copier pour Polestar » | **vu et validé par Brice** (1/12) | groupe | génération encore paladin prot seul (serveur) ; la clé Grimoire doit être posée par Brice lui-même (un fichier posé par Claude dans %LOCALAPPDATA% est invisible pour son appli) |
| Guides réputation / métier / programme du jour | cadré | — | seul `type=gear` existe |
| **Codex** : objets et factions du client Forever (wago.tools), `grimoire codex` | **déployé** (`native-20261201-r1`, 1/12) | groupe | 19 403 objets EN/FR, faction et classes autorisées ; stats des objets : viendront de ForeverDB.net. Voir [CODEX.md](CODEX.md) |
| **Codex** : ForeverDB.net (meilleur équipement par spé et niveau, quêtes, métiers, butin) | accès accordé (16/12), clé à créer par Brice | groupe | clé côté serveur seulement, jamais dans l'appli ; crédit « Data from ForeverDB.net » visible partout où la donnée s'affiche |
| **Mes alts** : tous les personnages du compte lus dans Polestar (`PolestarDB.alts.chars`) : niveau, xp, or, repos, zone, métiers, dernière connexion ; total de l’or ; ceux que La Taverne n’a pas encore relevés sont signalés. Lecteur Lua sûr (`src/alts.rs`, rien n’est exécuté) | **codé, testé sur le vrai fichier** (1/12 : 2 persos, 2 ms) | groupe (privé) | page « Tous mes personnages » ; demande Polestar installé |
| Import du guide dans Polestar | testé hors jeu (`verifier-import-polestar.lua`) | — | jamais essayé en jeu |
| Addon pack Polestar, addon pont temps réel | cadré | — | — |

## Allègement du client

### Outils du jukebox (1er décembre 2026)
- yt-dlp, node et ffmpeg ne sont plus dans l'exe (136 Mo retirés : **217 → 85 Mo**, taille de chaque mise à jour).
  L'exe garde leur taille et leur SHA-256 ; l'application les télécharge une seule fois, au premier usage du
  jukebox (recherche : yt-dlp + node ; lecture : + ffmpeg), depuis
  `https://taverne-native.esportdessacres.fr/updates/music-tools/2026.10.26-v1/<outil>.gz`, avec la progression
  dans le jukebox. Une mise à jour qui garde les mêmes outils ne télécharge rien ; les PC qui ont déjà utilisé le
  jukebox ont déjà les outils (même dossier). SHA-256 vérifié une fois par session, plus à chaque action.
- `TAVERNE_MUSIC_TOOLS_URL` remplace l'adresse (essais). Changer d'outils = nouveau dossier de version
  (`TOOLS_VERSION` dans `src/local_youtube.rs`) + `scripts/Fetch-MusicTools.ps1` + dépôt sur le serveur.
- Tests : 214 de l'application ; essai réel `real_tools_download` (ignoré par défaut) depuis un serveur local
  (11 s) puis depuis le serveur de production (13 s), dossier vide → 3 outils vérifiés, second appel 0,001 s.
- Serveur (accord de Brice) : sauvegarde `backups/updates-nginx.avant-outils-20261201T084708Z.conf` ; 3 fichiers
  `.gz` (143 Mo, empreintes vérifiées sur place) dans `updates/music-tools/2026.10.26-v1/` ; `location` dédiée
  dans `config/updates-nginx.conf` (cache immuable), `nginx -t` OK ; seul `native-updates` recréé. Retour arrière :
  remettre la sauvegarde et recréer `native-updates` (les anciens clients n'utilisent pas ce chemin).

### Déploiement du calendrier des raids (1er décembre 2026, accord de Brice)
- Sauvegarde `backups/avant-raids-20261201T110105Z` (sources, config, état ; aucun fichier de calendrier n’existait encore sur le serveur).
- Envoyés : `server/api.rs` (vue compatible selon `features`), `server/announce.rs` (« n / taille inscrits »), `src/adventures.rs` (tailles, rôles, statuts). Image `native-20261201-r2`, 36 tests OK sur le serveur.
- Essai en conteneur jetable sur l’état réel : création d’un raid de 40 ; une liste sans `features` (client 0.7 et avant) ne le contient pas, une liste avec `["groupes"]` oui ; Grimoire 200.
- Bascule de `native-api` puis recréation de `native-gateway` : HTTPS 200.
- **Retour arrière** : `RELEASE=native-20261201-r1` dans `.env`, `docker compose up -d --no-deps native-api` puis `--force-recreate native-gateway`. Si une sortie de 10/20/40 (ou un « peut-être », un remplaçant) a été créée entre-temps, l’ancienne API refuse ce calendrier au démarrage : remettre aussi `runtime/state/admission.calendar.json` de la sauvegarde (il n’existait pas : le supprimer).

### Déploiement de la préparation de sortie (1er décembre 2026, accord de Brice)
- Sauvegarde `backups/avant-preparation-20261201T112352Z`. Envoyé : `src/group.rs` seul. Image `native-20261201-r3`, 37 tests OK sur le serveur.
- Premier essai en conteneur jetable : la fiche avec préparation refusée (400). Les quêtes étaient un dictionnaire indexé par numéro, que l’API (lecture via `serde_json::Value`) ne relit pas ; remplacées par deux listes (`done`, `active`) et un test qui passe par le même chemin. Le serveur en service n’avait pas été touché.
- Second essai : fiche avec préparation acceptée et gardée en entier, fiche d’ancien client acceptée, santé 200. Bascule de `native-api` puis `native-gateway` : HTTPS 200, Grimoire OK.
- Retour arrière : `RELEASE=native-20261201-r2`, même commandes ; l’ancienne API ignore le bloc `prep` (elle le retire des fiches qu’elle réécrit).

## Prochain sprint

**Contrainte** : rien ne peut être publié avant environ le 15 décembre 2026 (la clé de signature n'est pas sur
le portable). D'ici là, on travaille l'application et l'addon en local ; la publication de la 0.7 sera la
première tâche au retour de la clé.

Pistes et proposition de sprint : [PISTES-2026-12.md](PISTES-2026-12.md) (1er décembre 2026), puis
architecture cible : [ARCHITECTURE-CIBLE.md](ARCHITECTURE-CIBLE.md) (serveur qui fait foi, Codex en ligne,
comptes et appareils, client allégé). En attente des décisions de Brice. Constat clé : les 13 sections de l'addon 0.6 ne sont affichées nulle part.

### Publication 1.2.0 et serveur `native-20261216-r1` (16 décembre 2026, accord de Brice)
- Sauvegarde `backups/avant-lots-20261216T223335Z` (sources, état sans le cache musique, configuration).
- Envoyés : `server/api.rs`, `server/grimoire_api.rs`, `server/grimoire_guide.rs`, `src/adventures.rs`, `src/protocol.rs`.
  Le `Cargo.toml` du serveur n'a pas été touché (celui du VPS est en avance sur le dépôt : rusqlite, flate2) ;
  l'appel à Gemini a été réécrit sans `reqwest::blocking` pour cette raison. 41 tests OK sur le serveur.
- Essai en conteneur jetable sur une copie de l'état réel : `/ready` 200, talents 200 avec le code du groupe et
  401 sans, calendrier 200 pour un ancien et un nouveau client, Grimoire 401 sans clé et 200 avec.
- Neuf fichiers de talents posés dans `runtime/state/admission.codex/`. Bascule de `native-api` puis
  recréation de `native-gateway` : HTTPS 200.
- **Retour arrière du serveur** : `RELEASE=native-20261201-r3` dans `.env`, `docker compose up -d --no-deps native-api`
  puis `--force-recreate native-gateway`. Si un « Je ne viens pas » a été enregistré entre-temps, remettre aussi
  le calendrier de la sauvegarde (il n'existait pas : supprimer `admission.calendar.json`).
- Application 1.2.0 publiée : exe et zip vérifiés par empreinte après téléchargement, manifeste signé en dernier.
  **Retour arrière** : remettre `backups/native.json.1.1.2` (les clients déjà en 1.2.0 y restent ; publier 1.2.1).
- Non fait : aucun essai à la souris, au son ni à deux postes ; pas de clé Gemini sur le serveur (demande libre
  inactive) ; rien n'est enregistré dans git.
