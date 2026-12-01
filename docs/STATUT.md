# La Taverne — statut du sprint

Ce fichier est la seule vue d'ensemble. Il est mis à jour à chaque commit qui change l'état d'une brique.
Les `NOUVEAUTES-x.md` gardent le détail de chaque version.

Dernière mise à jour : 1er décembre 2026.

## Échelle d'état

`idée` → `cadré` → `codé` → `testé hors jeu` → `essayé en jeu` → `déployé` (serveur) → `publié` (les amis l'ont)

**Pour qui** : `moi` (Brice / Groki uniquement), `groupe` (tous les joueurs de la bande).

## Où en sont les versions

| Version | Contenu | Branche / PR | Serveur | Client chez les amis |
|---|---|---|---|---|
| 0.6.0 | mémoire du groupe | `main` | déployé | **publiée** (dernière version distribuée) |
| 0.7.0 | partage d'écran, présence dans les salons | PR contactcapai/la-taverne-native#1, ouverte | déployé (`native-20261129-r1`) | **pas publiée** : la clé de signature n'est pas sur le portable |
| 0.8.0 | Grimoire (empilé sur la 0.7) | PR contactcapai/la-taverne-native#2, ouverte | déployé (`native-20261130-r3`, puis Codex `native-20261201-r1`) | pas publiée ; numéro de version de l'appli encore 0.7.0 |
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
| Calendrier du groupe, rappels, annonces Discord | publié | groupe | — |
| Carnet d'aventures (fiches perso, sacs, équipement, quêtes Dungeon Journal) | publié | groupe | chacun ne voit que ses propres persos en détail |
| Atelier (artisanat, AHledger web, prix) | publié | groupe | — |
| Mémoire du groupe (« qui fabrique quoi ») | publié | groupe | — |
| Partage d'écran (+ son) | déployé | groupe | client non publié |
| Voir qui est dans les salons sans entrer | déployé | groupe | client non publié |

### Personnel (le Grimoire)
| Brique | État | Pour qui | Limite connue |
|---|---|---|---|
| Addon : relevé complet (argent, rép., quêtes, sorts, banque…) | essayé en jeu (0.6.1) | toutes classes | talents (`C_Traits`) et compétences absents sur Forever |
| Archive locale datée + `etat_actuel.json` | testé hors jeu | moi | dossier proposé = `D:\COWORK\wow\base\releves` |
| Prix Auctionator | testé hors jeu | moi | royaume « PvE Horde » |
| Base Grimoire sur le serveur (SQLite) | déployé | **moi seul** | une seule clé (`TAVERNE_GRIMOIRE_KEY`) = un seul joueur |
| Référentiel GearQuest | déployé | **paladin seul** | ingéré avec `--classes PALADIN` (toutes classes : 213 Mo) ; licence GearQuest inconnue → pas redistribuable |
| Guide Polestar « équipement » | déployé + bouton client | **paladin prot seul** | spécialisation `protection` écrite en dur dans le client |
| **Fiche personnage complète** : or, monnaies (Faveur), position, xp et repos, durabilité, caractéristiques ; onglets Banque, Réputations, Quêtes (journal, terminées, commissions) | **vu et validé par Brice** (1/12) | groupe | à voir dans l'application lancée ; rien de ces sections n'est partagé (salon ni groupe) |
| **Onglet Guides** : chaque guide généré est gardé sur le PC (20 derniers par perso, `%LOCALAPPDATA%\LaTaverneNative\guides\<guid>\`), étapes lisibles, « Copier pour Polestar » | **vu et validé par Brice** (1/12) | groupe | génération encore paladin prot seul (serveur) ; la clé Grimoire doit être posée par Brice lui-même (un fichier posé par Claude dans %LOCALAPPDATA% est invisible pour son appli) |
| Guides réputation / métier / programme du jour | cadré | — | seul `type=gear` existe |
| **Codex** : objets et factions du client Forever (wago.tools), `grimoire codex` | **déployé** (`native-20261201-r1`, 1/12) | groupe | 19 403 objets EN/FR, faction et classes autorisées ; stats des objets : viendront de ForeverDB.net. Voir [CODEX.md](CODEX.md) |
| **Codex** : ForeverDB.net (meilleur équipement par spé et niveau, quêtes, métiers, butin) | demande d'accès envoyée (1/12) | groupe | clé côté serveur seulement, jamais dans l'appli ; crédit « Data from ForeverDB.net » visible partout où la donnée s'affiche |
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

## Prochain sprint

**Contrainte** : rien ne peut être publié avant environ le 15 décembre 2026 (la clé de signature n'est pas sur
le portable). D'ici là, on travaille l'application et l'addon en local ; la publication de la 0.7 sera la
première tâche au retour de la clé.

Pistes et proposition de sprint : [PISTES-2026-12.md](PISTES-2026-12.md) (1er décembre 2026), puis
architecture cible : [ARCHITECTURE-CIBLE.md](ARCHITECTURE-CIBLE.md) (serveur qui fait foi, Codex en ligne,
comptes et appareils, client allégé). En attente des décisions de Brice. Constat clé : les 13 sections de l'addon 0.6 ne sont affichées nulle part.
