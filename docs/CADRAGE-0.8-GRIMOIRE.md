# Cadrage 0.8 — « Le Grimoire » : relevé complet, archive, base de connaissances, guides Polestar perso

Date : 30/11/2026. Demandeur : Brice. Usage : **personnel d'abord** (un seul joueur : Groki, Paladin prot Horde,
royaume Schlingue / « PvE Horde »). Prototype de référence (Python, fonctionne) : `D:\COWORK\wow\generateur\`.
Palier de risque : 🟠 (nouvelle donnée personnelle archivée, nouvelle base sur le VPS, nouvel envoi client → serveur).

## 0. Objectif
Construire un outil qui sait **tout** de mon personnage et **tout** ce que les addons/sites WoW Forever savent,
pour produire des conseils et des **guides Polestar personnalisés** (et, plus tard, des fonctions dans La Taverne
et dans notre addon). Chaque donnée garde sa **source** et sa **date**.

Chaîne : **Addon LaTaverne (relevé)** → **Client La Taverne (archive locale + lecture des autres addons)** →
**API VPS (base SQL)** → **Générateurs (guides Polestar, plans)** → retour en jeu (chaîne d'import / addon pack).

---

## 1. Addon LaTaverne 0.6 — relevé complet et fiable
Base : `addon/LaTaverne/LaTaverne.lua` (actuellement 0.5.3).

### 1.1 Correctif obligatoire (bloquant)
Voir `docs/CORRECTIF-RELEVE-DECONNEXION.md` : le relevé de `PLAYER_LOGOUT` écrase équipement/sacs/métiers par du vide.
→ **fusion champ par champ** avec le relevé précédent, `fieldCapturedAt` par section, prix fusionnés par id,
recettes conservées, avertissement quand une section revient vide.

### 1.2 Nouvelles sections du relevé (toutes via l'API du jeu, client 1.15 / Interface 16001)
| Section | Contenu | API indicative |
|---|---|---|
| `money` | or (cuivre) | `GetMoney` |
| `xp` | xp, xpMax, repos | `UnitXP`, `UnitXPMax`, `GetXPExhaustion` |
| `position` | uiMapID, x, y, zone, sous-zone | `C_Map.GetBestMapForUnit`, `C_Map.GetPlayerMapPosition` |
| `equipment` | slot, itemID, lien complet (enchant, suffixe), durabilité | existant + `GetInventoryItemDurability` |
| `bags` / `bank` | contenu sacs + **banque** (relevée à l'ouverture de la banque, conservée) | `C_Container.*`, `BANKFRAME_OPENED` |
| `professions` | nom, rang, max — **repli Classic** `GetNumSkillLines`/`GetSkillLineInfo` (inclut aussi armes/défense) | |
| `recipes` | déjà présent (fenêtre de métier) : garder, ajouter difficulté (orange/jaune/vert/gris) | `GetTradeSkillInfo` |
| `reputations` | factionID, nom, standing, valeur barre (min/max/val) — **inclure Durotar Supply and Logistics** | `GetNumFactions`, `GetFactionInfo` |
| `questsCompleted` | liste d'IDs de quêtes terminées | `GetQuestsCompleted` (ou `C_QuestLog.IsQuestFlaggedCompleted`) |
| `questLog` | quêtes en cours : id, titre, niveau, objectifs/avancement | `C_QuestLog.*` / `GetQuestLogTitle` |
| `talents` | arbre, rang par talent | `GetTalentInfo` |
| `spells` | sorts connus (id) — utile pour rangs de sorts / formateur | `GetSpellBookItemInfo` |
| `currencies` | **Faveur marchande** et autres monnaies | API monnaies dispo sur 16001 (à vérifier) |
| `writs` | commissions en sac : id, nom, ouvert/accepté (champ dérivé des sacs) | |
| `stats` | armure, défense, endurance, blocage, esquive, parade | `UnitArmor`, `GetDodgeChance`… |

### 1.3 Relevé à la demande
- `/taverne releve` : relève tout, affiche un résumé (« 17 objets, 46 sacs, 5 métiers, 96 recettes, 12 réputations… »),
  puis propose `/reload` pour écrire le fichier.
- Les relevés automatiques existants (événements) restent, mais **ne vident jamais** une section.
- Taille : rester sous les limites actuelles (le journal des donjons est déjà « partiel ») ; découper si besoin.

### 1.4 Tests
`addon/tests/smoke.lua` : relevé complet → relevé de déconnexion (API mockées vides) → l'export garde tout.
Nouvelles sections : mocks + snapshot (`generated-snapshot.lua`).

---

## 2. Client La Taverne — archive et lecture des autres addons

### 2.1 Archive locale datée (le « fichier à nous »)
- Le client surveille `WTF\Account\<compte>\<royaume>\<perso>\SavedVariables\LaTaverne.lua` (il le lit déjà pour « Relevés WoW »).
- À chaque changement : copie **horodatée** + JSON propre dans un dossier choisi (par défaut
  `D:\COWORK\wow\base\releves\<perso>\AAAA-MM-JJ_HHMM.json`) et un `etat_actuel.json` **fusionné**.
- Jamais d'écriture dans `WTF` ni `AddOns` sans action explicite.

### 2.2 Lecture des SavedVariables d'autres addons (lecture seule)
| Addon | Fichier | À extraire | Remarque |
|---|---|---|---|
| Auctionator | `WTF\Account\<compte>\SavedVariables\Auctionator.lua` → `AUCTIONATOR_PRICE_DATABASE["PvE Horde"]` | prix min + historique jour par itemID | chaîne Lua **CBOR** (LibCBOR) ; clés `"<itemID>"` et variantes `"gr:<id>:<suffixe>"`. Décodeur de référence : `D:\COWORK\wow\generateur\auctionator.py` |
| Polestar | SavedVariables compte + perso | avancement des guides, imports | à explorer |
| GearQuest | `GearQuestForeverCharDB` | traques suivies | à explorer |

### 2.3 Envoi au VPS
- Bouton/option « Envoyer mes relevés au Grimoire » (perso, **privé**, distinct de la « mémoire du groupe »).
- Envoi de `etat_actuel.json` + des prix Auctionator (delta) à l'API.

---

## 3. VPS — API + base SQL « Grimoire »
Stack : celle de `server/` (Rust). SGBD : **PostgreSQL** conseillé (JSONB pour les relevés bruts), sinon SQLite.
Accès : clé personnelle (même mécanique d'autorisation que les personnages), données **privées** par défaut.

### 3.1 Tables (proposition)
**Personnel**
- `characters(id, guid, name, realm, faction, class, race)`
- `snapshots(id, character_id, captured_at, source, raw jsonb)` — chaque relevé archivé
- `char_state(character_id, section, data jsonb, captured_at)` — dernier état fusionné par section
- `ah_prices(item_id, realm_faction, day, min_copper, source, seen_at)` — historique Auctionator/LaTaverne

**Connaissances (référentiel)** — chaque ligne : `source`, `source_version`, `fetched_at`, `confidence`
- `items(id, name_en, name_fr, quality, ilvl, req_level, slot, armor_type, stats jsonb)`
- `quests(id, title_en, title_fr, level, min_level, faction, start_npc, end_npc, zone, pre jsonb, rewards jsonb)`
- `npcs(id, name_en, name_fr, faction, roles, spots jsonb)` (uiMapID + x,y)
- `recipes(spell_id, item_id, profession, skill_req, reagents jsonb, recipe_item_id, sources jsonb)` (formateur/vendeur/drop/réputation)
- `vendors(npc_id, item_id, price, currency, rep_faction, rep_standing)`
- `factions(id, name_en, name_fr)`
- `gear_picks(class, spec, faction, slot, item_id, min_level, max_level, rank, score)` (GearQuest)
- `writs(item_id, name_fr, tier, rep, item_requested, customer, zone, profession, skill)` (commissions)
- `facts(id, topic, statement, source_url, verified_at)` — faits web vérifiés (ex. « plans grand gardien = Amical/Honoré »)

### 3.2 Ingestion (outils `server/tools/` ou binaire dédié)
Depuis une installation d'addons fournie par le client (jamais redistribuée) :
- **Polestar** : `Polestar_QuestDB` (Quests/Npcs/Objects/Items), `Polestar_Codex` (Items, Recipes + vendeurs/prix, Npcs, Factions…),
  `Polestar_frFR/Names.lua` (noms FR officiels). Formats : lignes `id\t'champ;champ;…` (QuestDB) et chaînes `\n<id>\t…` (Codex).
- **GearQuest** : `GearQuestForever_<CLASSE>/Data.<Classe>.generated.lua` (`itemFacts` + `paladinPicksPacked`),
  `GearQuestForever/_generated/CraftSkills|CraftRecipes|HuntFacts`.
- **Web (curé, pas de scraping massif)** : conquestcapped.com (commissions, réputations DSL/ACA), wowhead Forever, method.gg,
  icy-veins Forever, warcraft.wiki.gg → table `facts`/`writs` avec URL + date.
- Licences : Polestar GPL-3.0 (données : voir `LICENSE-DATA.txt` de chaque dossier) ; GearQuest : licence non trouvée →
  **usage local/personnel uniquement**, rien de redistribué au groupe sans vérification.

### 3.3 API
- `POST /grimoire/snapshot`, `POST /grimoire/prices`
- `GET /grimoire/state/:character`
- `GET /grimoire/plan/:character?type=gear|rep|profession|daily`
- `GET /grimoire/polestar/:character?type=…` → **chaîne d'import Polestar** prête à coller

---

## 4. Générateur de guides Polestar (porté depuis le prototype)
Référence : `D:\COWORK\wow\generateur\generer_guide.py` (+ `LISEZMOI.md`).

### 4.1 Format d'import Polestar (vérifié dans `Polestar/Core/Import.lua`)
`!PS1!<Adler-32 du JSON, 8 hex>!<base64(zlib(JSON))>` ; JSON = `{format:11, license, guide}` ;
guide id `<auteur>/<slug>` en minuscules (`groki/equipement-40`), **≠ préfixe d'un addon pack installé** (ex. `brice`) ;
≤ 60 étapes, ≤ 50 000 caractères ; uniquement les clés du schéma `GUIDE/STEP/GOAL` d'`Import.lua`.
Verbes utiles : `accept`, `turnin` (quest,title + npc,npcName,map,x,y), `craft` (spell,spellName), `equip` (item,itemName),
`buy` (item,itemName + npc…), `skill` (skill,level), `goto` (map,x,y), `task`/`note` (text), `rep` (faction,factionName,standing).

### 4.2 Plans à générer
1. **Équipement** : pour chaque emplacement, objet GearQuest mieux classé que l'objet porté, **hors donjon**, faction OK
   (QuestDB `faction` : 1 Alliance, 2 Horde, vide = les deux), niveau de quête ≤ niv+6 ; forge seulement si recette **connue**
   (relevé) et rang suffisant ; sinon « plan à acheter » (Codex : vendeur, prix, réputation requise).
2. **Réputation DSL** : commissions dont l'objet est fabricable, triées par prix de la commission (Auctionator) puis
   composants non minables ; Faux reçu (15 Faveur → 50 rép.) dès Amical ; objectifs Amical/Honoré selon les plans visés.
3. **Métier** : chemin de montée le moins cher (recettes orange/jaune, prix des composants, minerai minable).
4. **Programme du jour** : commandes non encore livrées aujourd'hui, groupées par zone, + quêtes de l'équipement.
Chaque étape : coordonnées pour la flèche Polestar, note en **français** (noms FR via `Polestar_frFR`).

### 4.3 Retour en jeu
- Bouton dans **Mon personnage** : « Générer mon guide Polestar » → copie la chaîne dans le presse-papiers.
- Option avancée : écrire un **addon pack** (`Polestar_<Perso>`) dans AddOns (nécessite relance du jeu).
- Plus tard : petit addon « pont » qui ajuste le guide en direct via `Polestar.API.ReplaceSteps` (hors périmètre 0.8).

---

## 5. Hors périmètre 0.8
Partage au groupe, multi-joueurs, IA embarquée dans l'appli, scraping automatisé de sites, addon pont temps réel.

## 6. Ordre de réalisation et critères d'acceptation
1. **Addon 0.6** (correctif + sections + `/taverne releve`) — ✅ quand un relevé après déconnexion contient équipement,
   sacs, métiers, recettes, réputations (dont DSL), quêtes terminées, monnaies ; tests verts.
2. **Client : archive + Auctionator** — ✅ quand chaque déconnexion crée un fichier daté + `etat_actuel.json`, et que les
   prix Auctionator de « PvE Horde » (~7 000 objets) sont lus.
3. **VPS : base + ingestion + API** — ✅ quand `GET /grimoire/state/groki` renvoie l'état, et que les tables
   items/quests/npcs/recipes/gear_picks sont remplies depuis les addons installés (comptes affichés).
4. **Générateur** — ✅ quand `GET /grimoire/polestar/groki?type=gear` renvoie une chaîne **importée sans erreur** par Polestar
   et identique fonctionnellement au prototype Python.
5. **Bouton client** + doc `NOUVEAUTES-0.8.0.md`.

## 7. Points à vérifier en jeu (je testerai)
API dispo sur 16001 : `GetQuestsCompleted`, monnaies (Faveur), `GetFactionInfo` pour DSL ; taille max raisonnable du relevé.
