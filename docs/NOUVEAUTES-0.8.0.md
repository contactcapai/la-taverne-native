# La Taverne 0.8.0 — « Le Grimoire »

Cadrage : [CADRAGE-0.8-GRIMOIRE.md](CADRAGE-0.8-GRIMOIRE.md). Réalisation étape par étape, chacune validée
par Brice avant la suivante.

## En bref (30 novembre 2026)

Tout ce que La Taverne sait de mon personnage, et ce que savent les addons installés, réuni dans une base
privée sur le serveur du groupe, pour produire des guides Polestar personnels.

| Étape | Quoi | État |
|---|---|---|
| 1 | Addon LaTaverne **0.6.0** : relevé complet (argent, xp, position, banque, réputations, quêtes, talents, sorts, monnaies, commissions, caractéristiques), plus rien d'effacé à la déconnexion, `/taverne releve` ; **0.6.1** : réputations et sorts par les API modernes de Forever ; **0.6.2** : argent et quêtes gardés à la déconnexion | 0.6.1 essayée en jeu, 0.6.2 testée hors jeu |
| 2 | Client : archive datée + `etat_actuel.json`, prix Auctionator (7 099 objets « PvE Horde ») | testé sur les vrais fichiers |
| 3 | Serveur : base SQLite, API `/v1/grimoire`, outil `grimoire` d'ingestion Polestar/GearQuest | **déployé** |
| 4 | Générateur de guides Polestar, identique au prototype, chaîne acceptée par Polestar | **déployé** (`native-20261130-r2`) |
| 5 | Client : envoi automatique au Grimoire, bouton « Générer mon guide Polestar » | testé contre le VPS |

**Pour s'en servir** : Aventures → Connexion à WoW → Grimoire : choisir le dossier d'archive, cocher « Envoyer
aussi au Grimoire » ; jouer avec l'addon 0.6 puis se déconnecter ; dans la fiche du personnage, « Générer mon
guide Polestar » ; en jeu `/polestar import`, coller, Importer.

**Pas encore fait** : essai en jeu de l'addon 0.6.2 et de l'import Polestar ; talents par l'arbre de traits
(`C_Traits`) sur Forever ; plans réputation / métier /
programme du jour (seul `type=gear` existe) ; tables `writs` et `facts` (sources web) ; addon pack Polestar ;
version de l'application non changée (0.7.0 pas encore publiée) ; commité sur la branche locale
`feature/0.8.0-grimoire`, rien n'est poussé ni publié.

## Étape 1 — Addon LaTaverne 0.6.0 : relevé complet et fiable (30 novembre 2026)

État : **codée et testée hors jeu. Pas encore essayée en jeu, rien n'est commité.**

### Correctif de déconnexion (1.1)
Déjà livré en 0.5.4 (voir [NOUVEAUTES-0.7.0.md](NOUVEAUTES-0.7.0.md)) et étendu à toutes les nouvelles
sections : une section vide ne remplace jamais une section remplie, d'une session de jeu à l'autre aussi.
Les sections gardées sont listées dans **un seul** avertissement (« Vide à ce relevé, dernier relevé
conservé : équipement, sacs, … ») au lieu d'un par section : l'application en accepte 10 au plus.

### Nouvelles sections (1.2)
Nouveau fichier `addon/LaTaverne/Sections.lua`, lectures seules : l'addon ne déplie, ne replie et ne filtre
rien dans l'interface du joueur.

| Section | Contenu | Gardée si vide |
|---|---|---|
| `money` | cuivre (`GetMoney`) | oui (valeur absente) |
| `xp` | `current`, `max`, `rested` | oui (si `max` = 0) |
| `position` | `uiMapID`, `x`, `y` (0–100, comme Polestar), `zone`, `subZone` | oui |
| `equipment`, `bags` | + `itemString` (enchantement, suffixe) ; équipement + `durability`/`durabilityMax` | oui |
| `bank` | lue à l'ouverture de la banque (conteneur -1 et sacs de banque), datée à ce moment | oui, sans avertissement |
| `skills` | toutes les lignes de compétences (métiers, armes, défense…) avec leur catégorie | oui |
| `reputations` | `id`, `name`, `category`, `standing`, `standingLabel`, `min`, `max`, `value`, `capturedAt` | fusion par faction |
| `questsCompleted` | identifiants triés (`C_QuestLog.GetAllCompletedQuestIDs` ou `GetQuestsCompleted`) | oui |
| `questLog` | `id`, `title`, `level`, `zone`, `complete`, `failed`, `objectives` (texte, fait) | oui |
| `talents` | par arbre : `name`, `points`, talents de rang > 0 | oui (si 0 point partout) |
| `spells` | sorts appris : `id`, `name`, `rank`, `tab` | oui |
| `currencies` | `id`, `name`, `quantity`, `max` | oui |
| `writs` | objets des sacs nommés « Commission » ou « Writ », `inQuestLog` si une quête porte ce nom | dérivé des sacs |
| `stats` | armure, défense, esquive, parade, blocage, valeur de blocage, 5 caractéristiques, vie max | oui |
| recettes | + `difficulty` : `optimal` (orange), `medium` (jaune), `easy` (vert), `trivial` (gris), `unknown` | — |

`professions` reste tel quel (le prototype Python et l'application le lisent) ; les armes et la défense vont
dans `skills`, pour ne pas mélanger les métiers avec les compétences d'armes.

**Réputations repliées** : une catégorie repliée cache ses factions et l'addon ne la déplie pas à votre place.
Les factions cachées gardent leur dernière valeur (chaque faction a sa date) et le relevé le signale
(« Relevé partiel : réputations repliées non relues »). Dépliez une fois toutes les catégories pour tout relever.

**API absentes** : un seul avertissement les nomme (« API absentes sur ce client : monnaies… »). Une API qui
plante ne coûte que sa section (« … illisibles »). Les valeurs non numériques (NaN) sont écartées.

**Taille** : relevé de test complet ≈ 11 Ko hors journal des donjons. Au-delà de la limite, l'addon retire dans
l'ordre : journal des donjons, sorts, quêtes terminées, atelier — jamais le cœur du personnage.

### `/taverne releve` (1.3)
Relève tout, affiche le résumé dans la discussion (« 17 objets portés, 46 en sacs, 23 en banque, 5 métiers,
96 recettes, … 12 po 34 pa 56 pc ») puis les avertissements, et **propose** de recharger l'interface (fenêtre
« Recharger / Plus tard ») pour écrire le fichier. `/taverne relevé` marche aussi. Relevés automatiques en plus
sur : argent, réputation, points de talent, nouveau sort, changement de zone, quête rendue, monnaies, banque.

### Application
- `src/addon_install.rs` : `Sections.lua` ajouté aux fichiers installés dans le jeu (sinon l'addon installé
  par l'application aurait été incomplet). Aussi dans `scripts/Prepare-PackageManifest.ps1` et
  `scripts/Test-Installer.ps1`.
- L'application ignore pour l'instant les nouvelles sections (elles seront archivées à l'étape 2).

### Tests (1.4)
- `addon/tests/smoke.lua` : client complet (toutes les sections, banque, commission) → déconnexion où tout répond
  vide → tout est gardé, l'argent encore lisible prend la nouvelle valeur ; rechargement entre sessions ;
  réputations repliées ; `/taverne relevé` (résumé, fenêtre proposée, rechargement seulement au clic) ; NaN ;
  API qui plante ; API absentes. `economy.lua` : difficulté des recettes.
- Vérifié le 30/11/2026 : les cinq fichiers de `addon/tests` passent (Lua 5.4.5 ; `interface.lua` avec
  `-e "math.atan2=math.atan"`), snapshots régénérés, `cargo test --bin la-taverne-native addon` : 23 OK.

### À vérifier en jeu (Groki)
1. `/taverne releve` : le résumé donne-t-il des nombres plausibles pour chaque section ?
2. **Durotar Supply and Logistics** apparaît-elle dans les réputations (catégories dépliées) ?
3. **Faveur marchande** : dans `currencies` ? Sinon c'est peut-être un objet des sacs — dites-moi son nom.
4. **Commissions** : le nom commence-t-il bien par « Commission » ? Comment le jeu distingue « ouverte » et
   « acceptée » (quête dans le journal ?) — `inQuestLog` est une supposition.
5. Le repli Classic des métiers et la difficulté des recettes (couleur) sur ce client.
6. Après une déconnexion, le fichier `LaTaverne.lua` contient-il toujours équipement, sacs, métiers, recettes,
   réputations, quêtes terminées, monnaies ? (critère d'acceptation de l'étape 1)

### Addon 0.6.1 — réputations et sorts sur WoW Forever (1er décembre 2026)
Premier essai en jeu de la 0.6.0 (Groki, relevé du 30/11 à 22 h 24) : « API absentes sur ce client :
compétences, réputations, talents, sorts », réputations et sorts vides. Le client Forever (interface 16001)
n'a ni `GetFactionInfo` ni les onglets du grimoire (`GetNumSpellTabs`) : il a les tables modernes.

- **Réputations** : lues par `C_Reputation.GetNumFactions` / `GetFactionDataByIndex` quand elles existent
  (champs `reaction`, `currentReactionThreshold`, `nextReactionThreshold`, `currentStanding`,
  `isHeaderWithRep`), sinon comme avant. Mêmes appels et mêmes champs que GearQuestForever et
  ForeverDungeonJournal, qui tournent sur ce client. Un nombre de factions illisible est signalé au lieu de
  donner une liste vide. Une catégorie qui a sa propre réputation (« Forever ») est relevée **et** donne son
  nom aux factions en dessous (Durotar Supply and Logistics → catégorie « Forever »).
- **Sorts** : lus par `C_SpellBook` (lignes du grimoire, `Enum.SpellBookItemType.Spell` seulement ; les sorts
  futurs sont écartés) quand les onglets classiques manquent.
- **Toujours absents sur Forever** : les compétences (pas de liste, comme le note ForeverDungeonJournal) et les
  talents (arbre de traits `C_Traits`, pas `GetTalentTabInfo`) — l'avertissement continuera de les nommer.
- **Action bloquée par Blizzard** (signalée en jeu le 1er décembre) : la 0.6.0 réécrivait la variable globale
  `StaticPopupDialogs` et ouvrait la fenêtre de confirmation de Blizzard pour proposer le rechargement après
  `/taverne releve`. Une variable écrite par un addon est « contaminée » (*taint*) : les fenêtres de
  confirmation de Blizzard qui mènent ensuite à une action protégée (détruire un objet, lier un objet,
  quitter un groupe…) étaient bloquées au nom de La Taverne. La 0.6.1 n'y touche plus : `/taverne releve`
  ouvre la fenêtre de l'addon, dont le bouton « Actualiser pour La Taverne » enregistre et recharge.
  `smoke.lua` échoue désormais si un fichier de l'addon écrit une variable globale qui n'est pas la sienne.
- **`/taverne diag`** liste aussi les API de réputation, de grimoire, de talents (`C_ClassTalents`,
  `C_Traits`) et de compétences du client.
- Tests : `smoke.lua` simule un client sans les API classiques (`C_Reputation`, `C_SpellBook`, `Enum`) ;
  les cinq fichiers de `addon/tests` passent, snapshots régénérés, `cargo test --bin la-taverne-native addon` :
  23 OK. Nouveau test ignoré `real_export` (`TAVERNE_EXPORT=<…/LaTaverne.lua> cargo test -- --ignored
  real_export --nocapture`) : le vrai relevé de Groki est accepté (niveau 40, 5 métiers, 146 recettes).
- Paquet : `dist/Addon-LaTaverne-0.6.1/` (identique aux sources). L'application remplace la 0.6.0 installée.

**À vérifier en jeu** : après `/taverne releve`, l'avertissement ne nomme plus que compétences et talents ;
réputations (dont Durotar Supply and Logistics) et sorts sont remplis ; `/taverne diag` pour les talents.

### Addon 0.6.2 — la déconnexion n'abîme plus l'argent ni le journal de quêtes (1er décembre 2026)
Essai en jeu de la 0.6.1 (Groki, `/taverne releve` à 7 h 55 puis déconnexion à 7 h 56) : plus de message de
Blizzard ; 15 réputations dont « Transports logistiques Durotar » (nom français de Durotar Supply and
Logistics, id 2587, Amical 3175), 88 sorts, 55 objets en banque, 469 quêtes terminées, 3 commissions,
Faveur marchande 20. L'avertissement ne nomme plus que « compétences, talents ».

Mais à la déconnexion, le client Forever répond **0 pour l'argent** (23 po 25 pa 87 pc à 7 h 55, 0 à 7 h 56) et
des quêtes **sans niveau, sans objectif ni état « terminée »** (52 objectifs → 0). Le relevé de déconnexion
écrasait les bonnes valeurs. Désormais, à `PLAYER_LOGOUT`, l'argent et le journal de quêtes gardent le dernier
relevé de la session (tenu à jour par `PLAYER_MONEY` et `QUEST_LOG_UPDATE`), avec sa date, sans avertissement.
`smoke.lua` simule exactement cette déconnexion.

## Étape 2 — Client : archive locale et prix Auctionator (30 novembre 2026)

État : **codée et testée, y compris sur les vrais fichiers de Groki (lecture seule). Écran pas encore vu dans
l'application lancée, rien n'est commité.**

### Archive « Grimoire » (2.1)
- **Aventures → Connexion à WoW → « Grimoire : archive de mes relevés »**. Désactivée tant qu'aucun dossier
  n'est choisi (cocher la case ouvre le choix du dossier). Proposé : `D:\COWORK\wow\base\releves`.
- Toutes les 10 s quand elle est active, dans un fil séparé : chaque nouveau relevé de LaTaverne devient
  `<dossier>\<Perso-Royaume>\AAAA-MM-JJ_HHMM.json` (JSON complet, **toutes** les sections, y compris celles que
  l'application ne modélise pas) ; un relevé déjà archivé ne l'est pas deux fois ; deux relevés dans la même
  minute → le second prend les secondes.
- `etat_actuel.json` : fusion champ par champ (même règle que l'addon, en second filet) ; factions fusionnées
  par id, recettes par id, prix par marché + id (le plus récent gagne) ; un relevé plus ancien arrivé en retard
  ne remplace jamais l'état plus récent ; un autre personnage n'est jamais fusionné.
- Rien n'est écrit dans `WTF` ni `AddOns`. Écritures atomiques (fichier temporaire puis renommage).

### Prix Auctionator (2.2)
- `src/auctionator.rs` : lit `WTF\Account\<compte>\SavedVariables\Auctionator.lua` → `AUCTIONATOR_PRICE_DATABASE`,
  chaque royaume étant du CBOR (LibCBOR) dans une chaîne Lua. Décodeur CBOR maison, borné (profondeur,
  longueurs, nombre d'éléments) : aucune dépendance ajoutée, aucun code Lua exécuté.
- Relu seulement quand le fichier change. Écrit `<dossier>\auctionator\PvE_Horde.json` :
  `{ itemID: { min, day, history: { jour: prix } } }` + `variants` (`gr:<id>:<suffixe>`) ; jours comptés depuis
  le 1er janvier 2020 (jour zéro d'Auctionator, `dayZero`).
- **Vrai fichier de Groki** (1,1 Mo) : « PvE Horde » → **7 099 objets** (tous avec historique), 20 336
  variantes, lu en 0,13 s. Exemple : barre de cuivre (2840) 179 pc le jour 2524 (28/11/2026).
- Essai complet sur les vrais fichiers vers un dossier temporaire : relevé de 15 h 25 archivé (426 Ko) +
  `etat_actuel.json` + `PvE_Horde.json` (1,3 Mo), aucune erreur.

### Pas dans cette étape
- **Envoi au VPS (2.3)** : il attend l'API de l'étape 3 ; le bouton viendra avec elle.
- **Polestar et GearQuest (2.2, « à explorer »)** : non lus ici ; leurs données de référence relèvent de
  l'ingestion de l'étape 3.

### Fichiers
- Nouveaux : `src/grimoire.rs` (archive, fusion, fil de fond), `src/auctionator.rs` (lecture + CBOR).
- Modifiés : `src/addon.rs` (décodeur de chaîne Lua réutilisable, `read_export` = relevé complet),
  `src/ui_addon.rs`, `src/addon_view.rs` (réglage et état), `src/file_picker.rs`, `src/main.rs`.

### Tests
- `cargo test --bin la-taverne-native` : **211 OK**, 10 ignorés (dont deux nouveaux essais sur vrais fichiers,
  lancés à la main : `TAVERNE_AUCTIONATOR=… cargo test -- --ignored real_auctionator --nocapture` et
  `TAVERNE_WOW=… TAVERNE_ARCHIVE=… cargo test -- --ignored real_grimoire --nocapture`).
- Nouveaux tests : archivage unique + fusion (sections vides, factions, recettes, prix, relevé en retard),
  autre personnage, noms de dossier, relevé simulé archivé avec toutes ses sections ; CBOR (clés texte et
  octets, longueurs indéfinies, demi-flottants, entrées hostiles), fichiers trouvés par compte seulement.

### À vérifier
1. Dans l'application : cocher « Archiver… », choisir `D:\COWORK\wow\base\releves`, puis se déconnecter du jeu
   → un fichier daté et `etat_actuel.json` apparaissent (critère d'acceptation de l'étape 2).
2. La ligne « Prix Auctionator lus : PvE Horde : 7099 objets » s'affiche.

## Étape 3 — VPS : base SQLite, ingestion des addons, API (30 novembre 2026)

Choix validés par Brice : **SQLite** (un fichier à côté de l'état de l'API, rien à administrer en plus),
**ingestion depuis le PC** (les addons ne quittent pas le PC, seules les lignes extraites vont dans la base
privée), **déploiement dans l'étape**.

### Base (`server/grimoire_db.rs`)
- Fichier `<TAVERNE_STATE_FILE>.grimoire.sqlite` (sur le VPS : `/data/admission.grimoire.sqlite`), WAL.
- Tables du cadrage : `characters`, `snapshots` (chaque relevé, une fois), `char_state` (dernier état par
  section, avec sa date : une section vide ou plus ancienne ne remplace rien), `ah_prices` (un prix par objet,
  marché, jour, source) ; référentiel `items`, `quests`, `npcs`, `recipes`, `vendors`, `factions`,
  `gear_picks`, `writs`, `facts`. Chaque ligne du référentiel garde `source`, `source_version`, `fetched_at`,
  `confidence`. Colonnes JSON en texte (SQLite `json_extract`).

### API (`server/grimoire_api.rs`), sous `/v1/grimoire`
Les chemins sont sous `/v1/` comme le reste de l'API (le cadrage écrivait `/grimoire/…`).
- `POST /v1/grimoire/snapshot` (relevé ou `etat_actuel.json`), `POST /v1/grimoire/prices` (fichier
  Auctionator archivé), `POST /v1/grimoire/knowledge` (lots de 5 000 lignes au plus, `reset` par source),
  `GET /v1/grimoire/state/{personnage}` (`groki` ou `groki-schlingue`), `GET /v1/grimoire/counts`.
- **Clé personnelle** `TAVERNE_GRIMOIRE_KEY` (≥ 32 caractères, `Authorization: Bearer`), distincte du code
  du groupe ; sans elle les routes répondent 503 et aucune base n'est créée. 10 échecs par minute au plus.
- Envois jusqu'à 8 Mio (le reste de l'API garde 4 Kio).

### Ingestion depuis le PC (`src/grimoire_ingest.rs`, outil `grimoire`)
- `grimoire ingerer [--classes PALADIN] [--essai]` lit `Polestar_QuestDB` (quêtes, points des PNJ),
  `Polestar_Codex` (objets, sources dont vendeurs et réputations, PNJ et rôles, factions, sorts, recettes),
  `Polestar_ItemDB` (emplacement, niveau d'objet, caractéristiques ; la table Forever l'emporte),
  `Polestar_frFR/Names.lua` (noms français), GearQuest (`CraftSkills` : composants, `CraftRecipes` : objet
  de recette, `Data.<Classe>.generated.lua` : classements par spé, faction, emplacement et niveau).
  Une recette = une ligne, fusion Polestar (où l'apprendre) + GearQuest (composants).
- `grimoire envoyer --archive <dossier>` envoie les `etat_actuel.json` et les prix archivés (étape 2).
- `grimoire etat groki`, `grimoire comptes`.
- Clé lue dans `TAVERNE_GRIMOIRE_KEY` ou `%LOCALAPPDATA%\LaTaverneNative\grimoire.key` (jamais sur la
  ligne de commande) ; HTTPS obligatoire hors de ce PC.
- **Vrais addons de Brice** (lecture 2,4 s) : 25 371 objets, 6 193 quêtes, 11 094 PNJ, 2 355 recettes,
  18 560 offres de vendeurs, 75 factions, 1 214 206 classements GearQuest (toutes classes).
- `writs` et `facts` restent vides : aucune source dans les addons (sources web curées, plus tard).

### Essai local complet (portable, 30/11/2026)
API lancée en local avec une clé jetable : ingestion de tout en 19 s (comptes identiques à la lecture),
envoi de l'archive de l'étape 2 (relevé de 15 h 25 + 7 282 prix « PvE Horde »), `grimoire etat groki` →
identité, donjons (35), atelier. Mauvaise clé → 401. Base locale toutes classes : 213 Mo, d'où
`--classes PALADIN` sur le VPS.

### Déploiement sur le VPS (30/11/2026, accord de Brice pour cette étape)
- Sauvegarde : `/home/deploy/la-taverne-native/backups/avant-grimoire-20261130T162102Z` (sources, Dockerfile,
  nginx.conf, compose.yaml, .env, api.env, état).
- Sources serveur vérifiées identiques au dépôt (aux fins de ligne près) avant ajout de `server/api.rs`,
  `server/grimoire_api.rs`, `server/grimoire_db.rs`, `src/bin/taverne-api.rs` ; `server/api/Cargo.toml` +
  `Cargo.lock` : rusqlite 0.37 (7 paquets ajoutés, rien d'autre modifié).
- Hors dépôt, sur le serveur : `config/Dockerfile` (deux fichiers ajoutés au `COPY`), `config/nginx.conf`
  (`location /v1/grimoire/`, 8 Mio, 120 s ; `nginx -t` OK), `runtime/api.env` (`TAVERNE_GRIMOIRE_KEY`
  générée sur place, copiée dans `%LOCALAPPDATA%\LaTaverneNative\grimoire.key` sur le portable, jamais affichée).
- Image `la-taverne-native-api:native-20261130-r1` construite sur le serveur, **33 tests OK** (dont 5 du
  Grimoire). Essai en conteneur jetable (copie de l'état, sans réseau) : santé 200, base créée, mauvaise clé
  401, mémoire du groupe toujours protégée.
- Bascule de `native-api` et `native-gateway` seulement (`native-media` intact), API saine en quelques
  secondes, 25 Mio de mémoire.
- Vérifié en HTTPS depuis le portable : `/health` 200, mauvaise clé 401 ; `grimoire ingerer --classes PALADIN`
  en 42 s → factions 75, gear_picks 176 795, items 25 371, npcs 11 094, quests 6 193, recipes 2 355,
  vendors 18 560 ; `grimoire envoyer` → état de Groki + 7 282 prix ; **`grimoire etat groki` répond depuis le
  VPS** (critère d'acceptation). Base : 54 Mo.
- Retour arrière : `RELEASE=native-20261129-r1` dans `.env`, restaurer `config/nginx.conf` depuis la
  sauvegarde, `docker compose up -d --no-deps native-api native-gateway` (la base SQLite est simplement ignorée).

### Pas encore fait
- Relevé complet de Groki avec l'addon 0.6 : l'état n'a pour l'instant que l'identité, les donjons et l'atelier
  (seul relevé disponible : celui de l'addon 0.5.3 qui vidait tout à la déconnexion).
- Envoi automatique depuis l'application (aujourd'hui : `grimoire envoyer`) : à brancher avec le bouton de
  l'étape 5.
- `writs` / `facts` vides (sources web curées).

## Étape 4 — Générateur de guides Polestar (30 novembre 2026)

État : **codé, vérifié en local, déployé sur le VPS (`native-20261130-r2`, accord de Brice). Rien n'est commité.**

### Générateur (`server/grimoire_guide.rs`)
Port de `D:\COWORK\wow\generateur\generer_guide.py` (version du 30/11 à 16 h 58), mêmes choix, mêmes textes,
même ordre, données lues dans la base du Grimoire :
1. **Équipement** : pour chaque emplacement, objets GearQuest de la spé mieux classés que l'objet porté,
   hors donjon ; forge seulement si la recette est connue et le rang suffisant ; récompenses de quête de la
   bonne faction, niveau de quête entre niv−6 et niv+3, hors instance, avec la quête pré-requise, les PNJ et
   leurs coordonnées (flèche Polestar), quête de groupe signalée (« élite, en groupe ») ; forge d'abord, puis
   quêtes par zone (Rives claires, Kalimdor, Strangleronce) et par niveau.
2. **Grand gardien** (réputation DSL Amical / Honoré) : plans chez Gor'mak, montée de forge si besoin,
   fabrication, équipement.
3. **Commissions rentables** : les 6 moins chères par point de réputation (prix Auctionator de la commission,
   coût des composants).
4. Chaîne d'import `!PS1!<Adler-32>!<base64(zlib(JSON))>`, format 11, ≤ 60 étapes.
Données reprises telles quelles du prototype (choix de Brice, conquestcapped.com) : quêtes exclues, liste des
instances, ordre des zones, pièces du grand gardien et Gor'mak, table des commissions.
Date du « Généré le » en UTC, comme la sortie du prototype.

### API et outil
- `GET /v1/grimoire/polestar/{personnage}?type=gear&spec=protection` → `{import, steps, guide}` (autres
  `type` : refusés pour l'instant, rep/métier/programme du jour à venir).
- `grimoire guide groki [--spec protection] [--sortie fichier] [--json fichier]` écrit la chaîne dans un
  fichier à coller dans `/polestar import`.
- Base : table `gear_facts` (fiches GearQuest : source, quête, zone), colonnes `quests.elite` (quêtes de
  groupe des guides Polestar) et `gear_picks.ord` (ordre GearQuest, départage des rangs égaux), ajoutées
  automatiquement à une base existante ; le prix courant d'Auctionator est gardé à son jour ; les noms
  français de tous les objets (`Names.lua`) ; GearQuest prioritaire sur Polestar pour le niveau de
  compétence d'une recette, comme le prototype.

### Vérifications (portable, 30/11/2026)
- **Identique au prototype** : API locale, mêmes entrées que son dernier calcul (`memoire_perso.json`, prix
  Auctionator, addons) → mêmes 18 étapes, comparaison champ par champ du guide : identique (hors `version`).
- **Acceptée par Polestar** : `scripts/verifier-import-polestar.lua` charge les vrais `Core/Guides.lua` et
  `Core/Import.lua` de Polestar (lecture seule) et appelle `Import.Decode` : « ACCEPTÉ, groki/equipement-40,
  18 étapes ». Contrôles négatifs refusés avec les messages de Polestar : chaîne abîmée, champ inconnu, id sans
  auteur, 61 étapes. Chaîne : 3 418 caractères (max 50 000), charge 10,7 Ko (max 256 Ko).
  `lua scripts/verifier-import-polestar.lua "<…>\AddOns\Polestar" guide.txt charge.json`
- Tests : application 211, API 35 (dont 7 du Grimoire), outil `grimoire` 12, Lua de l'addon : OK.

### Déploiement sur le VPS (30/11/2026, accord de Brice)
- Sauvegarde : `backups/avant-guides-20261130T170707Z`.
- Envoyés : `server/grimoire_api.rs`, `server/grimoire_db.rs`, `server/grimoire_guide.rs`,
  `src/bin/taverne-api.rs` ; `config/Dockerfile` (+ `grimoire_guide.rs`) ; `server/api/Cargo.toml`
  (+ `flate2 = "=1.1.11"`, déjà dans le verrou : aucune version changée).
- Image `native-20261130-r2`, **35 tests OK** sur le serveur. Essai en conteneur jetable sur une copie de l'état
  réel : migration de la base existante (table `gear_facts`, colonnes ajoutées), guide 200, `type=rep` refusé.
- Bascule de `native-api` et `native-gateway` (`native-media` intact).
- Depuis le portable : réingestion `--classes PALADIN` (gear_facts 5 971), puis
  `grimoire guide groki` **depuis le VPS** → 13 étapes, chaîne **acceptée par le code d'import de Polestar**
  (critère d'acceptation). Différent du guide de 18 étapes, comme attendu : le VPS n'a de Groki que le relevé
  de 15 h 25 (addon 0.5.3), sans équipement, recettes ni forge ; un relevé de l'addon 0.6 envoyé avec
  `grimoire envoyer` donnera le guide complet.
- Particularité reprise du prototype : sans aucune étape « forger », l'étape « Grand gardien (Honoré) »
  passe avant « (Amical) ».
- Retour arrière : `RELEASE=native-20261130-r1` dans `.env`, `docker compose up -d --no-deps native-api
  native-gateway` (les colonnes ajoutées sont ignorées par r1).

## Étape 5 — Client : envoi au Grimoire et bouton du guide (30 novembre 2026)

État : **codée, testée, essayée contre le VPS ; écran pas encore vu dans l'application lancée. Rien n'est
commité.**

- **Envoi automatique (2.3 du cadrage)** : Aventures → Connexion à WoW → Grimoire, case « Envoyer aussi au
  Grimoire (serveur du groupe, données privées) ». Après chaque nouveau relevé archivé, son `etat_actuel.json`
  part au serveur ; après chaque nouvelle lecture d'Auctionator, ses prix aussi. Bouton « Envoyer maintenant »
  pour tout renvoyer (états et prix déjà archivés). Ligne « Envoyé au Grimoire à HH:MM : … ».
- **Bouton « Générer mon guide Polestar »** dans la fiche du personnage : demande le plan d'équipement
  (`spec=protection`) au serveur en arrière-plan et **copie la chaîne d'import dans le presse-papiers** ;
  message « Guide de N étapes copié. En jeu : /polestar import, coller (Ctrl+V), Importer. »
- Clé : le fichier `grimoire.key` du dossier de données de La Taverne (`%LOCALAPPDATA%\LaTaverneNative`, déjà
  là sur le portable), le même que pour l'outil `grimoire`. Sans clé, la case et le bouton n'apparaissent pas
  (message « Clé du Grimoire absente »). HTTPS obligatoire hors de ce PC. Adresse : celle du serveur du groupe.
- Tests : envoi contre un petit serveur HTTP local (clé `Bearer`, routes snapshot puis prices, contenu, rien
  renvoyé sans « Envoyer maintenant », refus du HTTP en clair vers un autre hôte) ; application 212 tests OK.
- Essai réel (`real_grimoire_guide`, ignoré par défaut) : le chemin du bouton contre le VPS → « Guide de
  13 étapes copié », chaîne `!PS1!` de 3 190 caractères.
- Fichiers : `src/grimoire.rs`, `src/addon_view.rs`, `src/ui_addon.rs`.

## Corrections après la revue de la PR #2 (30 novembre 2026)

Les cinq points importants de la revue sont corrigés et testés ; **déployés sur le VPS en `native-20261130-r3`**
(sauvegarde `backups/avant-revue-*`, 35 tests sur le serveur, essai en conteneur jetable : guide trouvé par GUID,
nom-royaume et nom ; bascule de l'API et de la passerelle ; depuis le portable, guide demandé par GUID →
« Guide de Groki (13 étapes) copié », chaîne acceptée par Polestar). Avant ce déploiement, **les points 1 et 3 touchaient le serveur et
n'agiront qu'après un nouveau déploiement** (le bouton du guide, qui demande désormais par GUID, en a besoin).
1. **Réingestion d'une classe** : la remise à zéro d'une table GearQuest ne vise plus que la classe envoyée
   (`class` dans l'envoi, refus d'un lot mélangé) ; l'outil `grimoire` envoie `gear_picks` / `gear_facts`
   classe par classe. Ajouter `--classes WARRIOR` ne supprime plus les classements du paladin.
2. **Envois ratés** : l'archive garde les fichiers non envoyés (serveur injoignable, 5xx, 429) et les renvoie
   aux passages suivants (« N envoi(s) en attente ») ; un `etat_actuel.json` manquant ou en retard est
   reconstruit puis renvoyé.
3. **Recherche du personnage** : clé « nom-royaume » mise en minuscules par Rust (accents), GUID comparé tel
   quel, nom porté par plusieurs personnages refusé avec la forme à utiliser ; base existante complétée à
   l'ouverture (colonne `characters.name_realm`).
4. **Copie du guide** : faite par la boucle principale de l'application dès la réception, quelle que soit la
   page affichée ; le message nomme le personnage ; la demande se fait par GUID.
5. **Commissions** : reconnues au début du nom (« Commission… », « Writ … ») ou par « Craftsman's Writ » ;
   « Writhing … » n'en est plus une.
Tests : application 213, API 35, outil `grimoire` 12, Lua de l'addon : OK.
