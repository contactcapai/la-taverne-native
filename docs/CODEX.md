# Le Codex — la connaissance du jeu sur le serveur

Cadre : [ARCHITECTURE-CIBLE.md](ARCHITECTURE-CIBLE.md) §4. Le Codex remplace peu à peu les données lues dans les
addons du PC de Brice (Polestar, GearQuest) par des sources en ligne, pour toutes les classes et les deux
factions. Chaque ligne garde sa source, sa version et sa date.

| Source | Ce qu'elle donne | État |
|---|---|---|
| wago.tools (tables du client Forever, produit `wowf`) | objets EN/FR, type, classes autorisées, faction, liaison, prix de vente, icône ; réputations EN/FR | **en service** (1/12/2026) |
| ForeverDB.net (API, GPLv3, crédit obligatoire) | meilleur équipement par spé, niveau et faction ; stats des objets ; quêtes ; métiers et où apprendre ; butin | **accès accordé** (message transmis par Brice le 16/12/2026) ; clé à créer par Brice |
| API Blizzard `dynamic-forever` | prix de l'hôtel des ventes (30 jours max) | plus tard |

## Étape 1 — wago.tools (1er décembre 2026)

- `grimoire codex [--build 1.60.1.71139] [--essai]` : prend le dernier build `wowf` connu de wago.tools, télécharge
  `ItemSparse` (EN et frFR), `Item`, `ChrRaces`, `Faction` (EN et frFR), les garde en cache par build dans
  `%LOCALAPPDATA%\LaTaverneNative\codex-cache\<build>\`, et envoie au Grimoire (`/v1/grimoire/knowledge`,
  source `wago.tools`). Lecture en 2 à 3 s.
- Code : [src/codex_wago.rs](../src/codex_wago.rs) (CSV, build le plus récent, faction d'un masque de races),
  [src/bin/grimoire.rs](../src/bin/grimoire.rs) (commande `codex`).
- Serveur : nouvelles colonnes des objets dans [server/grimoire_db.rs](../server/grimoire_db.rs) : `item_class`,
  `subclass`, `class_mask` (null = toutes), `side` (1 Alliance, 2 Horde, null = les deux), `bonding`,
  `sell_price`, `icon`. Créées sur la base existante à l'ouverture.
- Le masque de races du client est coupé en deux moitiés signées de 32 bits (`AllowableRace_0` bas,
  `AllowableRace_1` haut) ; Skyborne est au-delà du bit 31.
- Résultat : **19 403 objets** (tous nommés en français), 49 réservés à l'Alliance, 51 à la Horde, 2 803 réservés
  à des classes ; **75 réputations** (« Transports logistiques Durotar »). La base compte 26 688 objets : les
  7 285 objets que seul Polestar connaissait restent, les autres sont remplacés par la version du client.
- Pas encore : les stats des objets (le client les calcule à partir d'un budget par niveau d'objet ; ForeverDB.net
  les donne), les talents et les recettes.

### Tests
- Outil : 4 nouveaux tests (`codex_*` : CSV avec guillemets et sauts de ligne, build le plus récent, faction
  des masques), `cargo test --bin grimoire codex`.
- Serveur : `grimoire_prices_and_reference_rows` vérifie les nouvelles colonnes ; 35 tests de l'API OK sur le
  serveur.

### Déploiement sur le VPS (1er décembre 2026, accord de Brice)
- Sauvegarde : `backups/avant-codex-20261201T080142Z` (Dockerfile, nginx.conf, compose.yaml, .env, api.env,
  sources, état avec la base Grimoire).
- Sources du serveur vérifiées identiques au dépôt avant envoi ; seul `server/grimoire_db.rs` change (aucun
  fichier ajouté, Dockerfile inchangé).
- Image `native-20261201-r1`, **35 tests OK** sur le serveur (`backups/build-native-20261201-r1.log`).
- Essai en conteneur jetable sur une copie de l'état réel, sans réseau : santé 200, mauvaise clé 401, base
  ouverte avec les colonnes ajoutées (comptes inchangés), ligne avec les nouvelles colonnes acceptée, guide 200.
- Bascule de `native-api`, puis **`native-gateway` à recréer aussi** : sans cela, nginx garde l'ancienne adresse
  de l'API et répond 502 (environ 30 s de coupure le 1/12). `native-media` intact.
- Après bascule : HTTPS 200 ; `grimoire codex` → items 19 403 et factions 75 envoyés ; `grimoire guide groki`
  → 18 étapes, chaîne **acceptée par le code d'import de Polestar** (`scripts/verifier-import-polestar.lua`).
- Retour arrière : `RELEASE=native-20261130-r3` dans `.env`, puis
  `docker compose up -d --no-deps native-api` et `docker compose up -d --no-deps --force-recreate native-gateway`
  (les colonnes ajoutées sont ignorées par r3).
