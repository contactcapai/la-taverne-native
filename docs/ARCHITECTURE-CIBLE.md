# La Taverne — architecture cible

Réflexion du 1er décembre 2026, faite pour Brice. Elle suit [PISTES-2026-12.md](PISTES-2026-12.md) et s'appuie sur
huit recherches : nos données, les addons installés, l'écosystème WoW Forever, les applications comparables,
le poids de l'application, le stockage et les identités, les sources en ligne, le tri des addons.

Le parti pris : **on accepte de reprogrammer beaucoup**, mais par étapes, sans jamais casser le groupe en
service.

---

## 1. Où on en est (mesuré)

### Le poids
| Où | Mesure | Ce qui pèse |
|---|---|---|
| Application, au repos | **125 Mo de RAM**, 4,7 % d'un cœur | interface (40 à 60 Mo), illustrations, données (quelques Mo seulement) |
| Application, en vocal | ≈ 110 à 120 Mo, **18 % d'un cœur** | WebRTC, et l'écran redessiné 60 fois par seconde |
| Fichier `.exe` | **217 Mo** (limite de mise à jour : 256 Mo) | outils YouTube 136 Mo (63 %), illustrations 30 Mo en 1254 px affichées en 128 px |
| Disque du PC | 540 Mo installée | outils YouTube présents deux fois (dans l'exe et extraits, 321 Mo) |
| **Le jeu** | WoW : **7,9 Go** de mémoire privée ; addons : 1,1 Go sur disque | OpenMap 600 Mo de textures, flèche Polestar 65 Mo de Lua, ≈ 45 Mo de Lua chargés à la connexion |
| Serveur (VPS partagé, 2 cœurs, 8 Go) | API **24 Mo**, base Grimoire 59 Mo (+30 Mo de journal non vidé), 66 Go libres | rien d'inquiétant |

**Conclusion** : nos données ne pèsent rien. Ce qui pèse, ce sont les binaires embarqués, les images
surdimensionnées, l'interface redessinée sans arrêt, et surtout **les addons dans le jeu**. Pour alléger le
PC du joueur, il faut d'abord alléger WoW.

### Les données et les identités
- **Cinq identités sans lien entre elles** : code de groupe, clé de groupe (`calendar-identity.txt`),
  `player_id`, clé Grimoire (un seul propriétaire), identité vocale. Pas de compte.
- **Ce qui est irremplaçable vit sur le PC, sans sauvegarde** : discussion, Atelier (plans, favoris, prix
  manuels), historique des prix sur 30 jours, carnet local, archive Grimoire.
- **Changer de PC** : seuls le calendrier et les personnages publiés reviennent, et encore, à condition
  d'avoir copié la clé de groupe à la main. `addon-local.json` est indexé par chemins absolus : le copier
  casse les coches.
- **Deux PC en parallèle** : le dernier qui écrit gagne, les retraits ne se propagent pas.
- **Serveur** : pas de sauvegarde automatique, calendrier bloqué à 200 sorties cumulées (rien n'est purgé),
  limite de débit commune à tous (20 mauvais codes bloquent le groupe une minute).

### Les données de référence
Aujourd'hui, le serveur apprend tout en lisant les fichiers des addons installés sur **le PC de Brice**
(Polestar, GearQuest). Résultat : un seul joueur, une seule classe, une licence absente (GearQuest), et une
dépendance aux addons qu'on voudrait justement retirer du jeu.

---

## 2. Les principes

1. **Le serveur fait foi.** Tout ce qui ne peut pas se recréer vit sur le serveur, sauvegardé. Le PC n'a que
   des caches qu'on peut effacer sans rien perdre.
2. **Le PC reste léger.** L'application lit, affiche, parle. Les calculs lourds (guides, plans, classements)
   se font sur le serveur. Rien de gros dans l'exe.
3. **Le jeu reste léger.** Notre addon ne fait que relever. On recommande un pack d'addons minimal et on
   rend hors du jeu les services d'addons lourds.
4. **Une seule identité par joueur**, plusieurs appareils.
5. **Chaque joueur choisit ce qu'il partage, par catégorie**, et peut tout retirer.
6. **La connaissance du jeu vient de sources en ligne**, plus des addons du PC.

---

## 3. Les trois étages

### Étage 1 — Le jeu

**Addon LaTaverne** : relevé uniquement, il reste à ≈ 0,1 Mo. À ajouter :
- jeton de classe (`classFile`), spécialisation active et double spé (niveau 40), talents ;
- verrous d'instance (`GetSavedInstanceInfo`) et entrées d'instance (plafond 5 par heure).

**Retour vers le jeu** (l'application écrit seulement quand WoW est fermé) :
- les guides générés, sous forme d'**addon pack Polestar** du joueur (`Polestar_<Perso>`), au lieu du
  presse-papiers ;
- plus tard, un fichier de données lu par notre addon au chargement (rappel de sortie, liste de préparation,
  réservations de butin). C'est le modèle de TSM et Raider.IO, conforme aux règles de Blizzard.

**Pack d'addons recommandé au groupe**

| Statut | Addons |
|---|---|
| Tout le monde | LaTaverne, Polestar (sans Nav si on ne suit pas la flèche, sans Arcade, avec le seul pack frFR), ForeverDungeonJournal, Auctionator |
| Selon le rôle | Gargul (maître du butin), ForeverDungeonRoutes et un addon de menace (tank) |
| Au choix | GearQuest pendant la montée de niveau seulement, OpenMap, ArcHUD3, DBM (à revoir au 9 décembre) |
| À retirer | OneForAll (doublon de quatre autres), Polestar_Arcade, packs de langue inutiles |

**Ce que La Taverne fait à la place d'un addon, hors du jeu, sans coût de RAM** : historique des sorties,
inventaire de tous les alts, aide aux métiers et listes de courses, classement de l'équipement,
réservations de butin (export pour Gargul), verrous du groupe.

**Ce qui doit rester en jeu** : la flèche, les itinéraires, la menace, la distribution du butin. L'application
ne voit les SavedVariables qu'après une déconnexion ou un `/reload`.

### Étage 2 — Le PC (application La Taverne)

**Ce qu'elle fait**
- Interface, vocal, partage d'écran, jukebox.
- **Lecteurs de SavedVariables**, un module par addon, tous en lecture seule et optionnels. Chacun lit une
  section, filtre les noms de tiers, et envoie le résultat au serveur :

| Lecteur | Ce qu'il lit |
|---|---|
| LaTaverne | relevé complet (existe déjà) |
| Auctionator | prix (existe déjà) |
| ForeverDungeonJournal | historique des sorties (`runLog`), quêtes de donjon (pont existant) |
| Polestar | alts du compte, avancement des guides |
| Gargul | historique du butin |

- Sauvegarde datée des SavedVariables du jeu, avant chaque écriture et sur demande.

**Ce qu'elle garde** (tout est recréable)
- Un cache local de ce que le serveur lui a envoyé, pour s'ouvrir hors ligne.
- Les réglages propres au PC : micro, dossier WoW, volumes, taille de la fenêtre.
- Le jeton de l'appareil, dans le gestionnaire d'identifiants Windows.

**Ce qui part de l'exe**
- **Outils YouTube** : téléchargés et signés au premier usage du jukebox, ou supprimés si le serveur
  fournit le flux audio (il a déjà `/v1/music/stream`). Gain : −136 Mo sur l'exe, −321 Mo sur le disque.
- **Illustrations** ramenées à leur taille d'affichage. Gain : −29 Mo, et un démarrage plus léger.
- **Icônes d'objets** téléchargées à la demande (CDN Blizzard), puis mises en cache.

**Ce qu'on corrige dans le fonctionnement**
- Redessiner seulement quand quelque chose change (20 à 30 images par seconde pour les vumètres).
- Un seul moteur réseau (tokio) et un seul client HTTP.
- Un profil de compilation optimisé ; le code du serveur sorti du paquet client.

**Cible** : un exe de 50 à 80 Mo, 80 à 100 Mo de RAM au repos, quelques pour cent d'un cœur en vocal.

### Étage 3 — Le serveur (VPS)

**Une seule base SQLite** au lieu de trois fichiers JSON et d'une base. Elle est sauvegardée chaque nuit
(`.backup`), avec une copie hors du VPS. Quatre familles de données :

| Famille | Contenu | Qui la voit |
|---|---|---|
| **Comptes** | joueur, appareils (un jeton par PC), groupe, réglages qui suivent le joueur | le joueur |
| **Personnel** | relevés de chaque personnage (historique daté, états fusionnés), plans de l'Atelier, carnet, guides générés, prix vus par l'addon, historique des sorties | le joueur ; le groupe seulement pour les catégories qu'il partage |
| **Groupe** | calendrier (purge des sorties passées après archivage), fiches partagées, réservations de butin, fil d'actualité, discussion | les membres du groupe |
| **Codex** (référentiel) | objets, sorts, talents, recettes, quêtes, PNJ, butin, prix de l'hôtel des ventes — chaque ligne avec sa source et sa date | tout le monde, en lecture |

**Les moteurs, tous sur le serveur**
- Générateur de guides Polestar, **séparé du cas Groki** : il lit la classe, la spé, la faction et les métiers
  dans le relevé, puis applique des règles. Les plans DSL et Forge ne sont qu'une règle parmi d'autres.
- Classement d'équipement **calculé par nous** : statistiques du Codex et poids par spécialisation.
- Plans métier, programme du jour, préparation de sortie, besoins du groupe par boss.

**Ce qu'on corrige**
- Une limite de débit par appareil et par adresse, et non plus commune à tous.
- Les manifestes et la configuration nginx versionnés dans le dépôt.

---

## 4. Le Codex : d'où vient la connaissance du jeu

| Donnée | Source principale | Complément | Statut juridique |
|---|---|---|---|
| Objets, stats, ensembles, noms FR | **wago.tools**, produit `wowf` (tables du client, CSV par build, `locale=frFR`) | ForeverDB.net pour les objets pas encore dans le client | toléré (données Blizzard, aucune condition publiée) |
| Sorts, talents, spécialisations, races | wago.tools | — | toléré |
| Recettes (composants, rang) | wago.tools | ForeverDB.net (où on les apprend) | toléré / GPL |
| Quêtes (titres, chaînes, donneurs) | **ForeverDB.net** (API, données GPLv3, crédit) | QuestieDB pour le contenu Classic | sûr |
| PNJ, marchands, coordonnées | ForeverDB.net | Everloot (CC BY-SA), QuestieDB | sûr |
| Butin des donjons et raids | ForeverDB.net, Everloot (taux observés) | — | sûr |
| Prix de l'hôtel des ventes | **API Blizzard** `dynamic-forever` (environ chaque heure) | Auctionator de chaque joueur, AHledger avec crédit | autorisé (données gardées 30 jours max, Blizzard cité) |
| Classement d'équipement | **calculé par nous** (stats + poids par spé) | aucun site sous licence | — |
| Texte, contexte | warcraft.wiki.gg | — | CC BY-SA |
| Icônes | on stocke le nom ; image prise sur le CDN Blizzard, en cache sur le PC | — | toléré |

**À ne pas faire** : extraire Wowhead (ils le refusent), ni les sites de guides et de boost (aucune licence).

**Volume** : 10 à 20 Mo de base, rafraîchie par une tâche nocturne à chaque nouveau build (tous les 3 à 7 jours).
Les PC n'en reçoivent que ce qu'ils affichent.

**Ce que ça débloque** : le générateur et le classement marchent pour **toutes les classes, toutes les spés,
les deux factions**, sans dépendre des addons installés chez qui que ce soit.

---

## 5. Identité et passage d'un PC à l'autre

**Aujourd'hui** : cinq secrets, des copies à la main, des données perdues.

**Demain**
- **Un compte par joueur**, créé à la première ouverture.
- Le code de groupe ne sert plus qu'**à rejoindre** le groupe (invitation), pas à chaque requête.
- **Chaque PC est un appareil** du compte, avec son propre jeton rangé dans le gestionnaire d'identifiants
  Windows. Chaque appareil est révocable.
- **Ajouter un PC** : sur l'ancien PC, « Ajouter un appareil » affiche un code court valable 10 minutes, à
  taper sur le nouveau. Sans l'ancien PC : une **clé de récupération** donnée à la création du compte (à
  ranger dans Bitwarden). Plus tard, en option : connexion par Discord, que le groupe utilise déjà.
- **Sur le nouveau PC**, tout revient du serveur : fiches, historique, Atelier, guides, carnet, réglages
  du joueur. Il ne reste qu'à choisir le dossier WoW (avec détection automatique des emplacements
  habituels) et le micro.
- **Deux PC en parallèle** : chaque PC envoie ses relevés au serveur, qui fusionne par section et par date.
  C'est déjà la règle du Grimoire, on la généralise. Un retrait fait sur un PC vaut pour tous.
- **Partage par catégorie**, réglé une fois sur le compte et non plus par PC : identité et métiers,
  équipement, sacs et banque, quêtes, or, historique des sorties. Le Grimoire n'est plus « l'outil de Brice »,
  c'est **la partie privée du compte de chacun**.

**Migration du groupe actuel**
- La clé de groupe existante devient l'identifiant du compte à la première connexion : personne ne perd ses
  sorties ni ses fiches.
- La clé Grimoire de Brice est rattachée à son compte.

---

## 6. Comment on y va

Les dates tiennent compte de la contrainte : rien n'est publié avant environ le 15 décembre. Le serveur, lui,
peut être déployé depuis le portable, avec l'accord de Brice à chaque fois.

| Étape | Contenu | Qui en profite | Publication |
|---|---|---|---|
| **0. Décisions** (maintenant) | les choix de la section 7 | — | — |
| **1. Codex** (sans risque, côté serveur) | tâche d'ingestion wago.tools + ForeverDB.net + prix Blizzard ; générateur et classement toutes classes, testés sur les relevés existants | prouvé d'abord sur Groki, puis sur un autre perso | serveur seul |
| **2. Allègement du client** | outils YouTube hors de l'exe, images, rafraîchissement sur événement, profil de compilation | tout le monde | avec la 0.8 |
| **3. Comptes et appareils** | base unique, comptes, appareils, partage par catégorie, sauvegarde nocturne, migration des clés actuelles | tout le monde | 0.9 (le plus gros chantier, à faire après la publication de la 0.7/0.8, pour ne pas tout empiler) |
| **4. Fonctions** | fiche complète, page Guides et addon pack Polestar, mes alts, historique des sorties, préparation de raid, réservations pour Gargul | tout le monde | au fil des versions |
| **5. Addon** | classe, spé, talents, verrous | tout le monde | avec la 0.8 (essai en jeu par Brice avant) |

On peut faire en parallèle, dès maintenant et sans rien publier : les étapes 1, 2 et 5, en local, et le Codex
déployé sur le serveur.

---

## 7. Décisions pour Brice

1. **Clé ForeverDB.net** : elle se demande avec ton compte Battle.net (accord manuel de leur part). C'est la
   meilleure source pour les quêtes, les PNJ et le butin. Toi seul peux la demander.
2. **wago.tools** (tables du client, toléré mais sans licence) : acceptes-tu cette source pour un outil
   privé de dix personnes ?
3. **Comptes** : clé de récupération + code d'appairage (proposé), ou connexion par Discord dès le départ ?
4. **Jukebox** : outils téléchargés au premier usage, ou tout passer par le serveur (flux audio déjà en
   place) pour ne plus rien installer sur les PC ?
5. **Ordre** : le Codex (toutes classes) d'abord, ou l'allègement du client d'abord ?
