# Audit « compagnon WoW Forever » — La Taverne 0.5.0

Date : 14 novembre 2026. Périmètre : client `rust-native` (0.5.0), addon `addon/LaTaverne`, serveur `server/`.
Audit en lecture seule : aucun fichier source modifié, aucun commit, rien de publié.
Tout ce qui suit est une **proposition** ; rien n'est lancé sans validation de Brice.

> **Mise à jour du 14 novembre 2026 (après publication des 0.5.1 et 0.5.2).** La feuille de route (2.5), les
> décisions (4) et quelques lignes de la section 2 ont été révisées : la 0.5.2 a servi aux noms d'objets
> AHledger, et des recherches sur WoW Forever ont changé plusieurs hypothèses (nouvelle section 2.6).
> Les sections 1 et 3 sont laissées telles qu'écrites ; la section 3 est réalisée
> ([CORRECTIF-AHLEDGER-0.5.1.md](CORRECTIF-AHLEDGER-0.5.1.md), [CORRECTIF-AHLEDGER-0.5.2.md](CORRECTIF-AHLEDGER-0.5.2.md)).

Sommaire :

1. [Optimisations](#1-optimisations)
2. [Fonctions à ajouter et feuille de route](#2-fonctions-à-ajouter-pour-un-compagnon-de-groupe)
3. [AHledger dans l'Atelier : diagnostic et plan 0.5.1](#3-ahledger-dans-latelier--diagnostic-et-plan-051)
4. [Décisions attendues de Brice](#4-décisions-attendues-de-brice)

## 1. Optimisations

Constats tirés de la lecture du code. Aucune compilation ni mesure nouvelle n'a été faite ; les chiffres de
charge viennent de `server/runtime/measurements.json` (repos : 90,7 Mio, 2,3 % d'un cœur, 13 fils ; en vocal :
110 Mio, 18,5 % d'un cœur, 40 fils). Les points marqués « à vérifier » n'ont pas été confirmés à l'exécution.

### 1.1 Taille de l'EXE (228 Mo)

| Bloc | Taille | Où |
|---|---|---|
| `ffmpeg.exe.gz` | 86,3 Mo | [local_youtube.rs:42](../src/local_youtube.rs:42) |
| `node.exe.gz` | 32,4 Mo | [local_youtube.rs:36](../src/local_youtube.rs:36) |
| `yt-dlp.exe.gz` | 23,4 Mo | [local_youtube.rs:30](../src/local_youtube.rs:30) |
| 14 illustrations PNG d'environ 2,2 Mo chacune | environ 31 Mo | [main.rs:302-385](../src/main.rs:302) |
| Ambiance en WAV non compressé | 3,8 Mo | [music.rs:189](../src/music.rs:189) |
| Code (libwebrtc domine), polices, licences, assistant de mise à jour | environ 50 Mo | |

- Les outils du jukebox sont inclus par `include_bytes!`, puis décompressés au premier usage dans
  `%LOCALAPPDATA%\LaTaverneNative\music-tools\`, avec contrôle de taille et de SHA-256.
- Le `ffmpeg` embarqué est la version complète (227 Mo décompressée) alors qu'il ne sert qu'à extraire de
  l'audio en PCM ([local_youtube.rs:388](../src/local_youtube.rs:388)).
- Les PNG sont embarqués en pleine résolution puis réduits à 128 px au démarrage
  ([main.rs:386-405](../src/main.rs:386)).
- Chaque mise à jour retélécharge les 228 Mo.
- **Smart App Control** : `yt-dlp.exe` et `ffmpeg.exe` ne sont pas signés ; la signature SignPath de l'EXE ne
  couvre pas des fichiers extraits. Le jukebox YouTube restera bloqué chez les amis dont le contrôle est actif.

Trois options pour le jukebox :

- **A. Flux par le serveur — M.** Le code existe déjà : `MusicPlayer::start_remote`
  ([music.rs:59](../src/music.rs:59)) et la route `/v1/music/stream` du serveur. Le client ne l'appelle plus
  depuis la 0.2.8. Gain : 142 Mo en moins, plus aucun exécutable tiers sur les PC, Smart App Control réglé.
  Risque à vérifier avant tout : YouTube bloque souvent les adresses de centres de données, ce qui est
  probablement la raison du retour au local. Aucun coût, le VPS existe.
- **B. Téléchargement à la demande, vérifié par SHA-256 — S à M.** Allège l'EXE et les mises à jour,
  ne règle pas Smart App Control.
- **C. Outils réduits — M.** `ffmpeg` minimal (audio seul), ou décodage en Rust par `symphonia`, déjà présent
  par Rodio. Ne règle pas Smart App Control pour `yt-dlp`.

Recommandation : essayer A sur le VPS ; si YouTube refuse, B avec C, en affichant clairement que le jukebox
YouTube ne marche pas sous Smart App Control (la musique locale et les fichiers partagés restent disponibles).

Gains simples et indépendants : pré-réduire les 14 PNG dans le dépôt (30 Mo, démarrage plus léger, S) ;
ambiance en OGG (3 Mo, S).

### 1.2 Processeur et mémoire

1. **Rafraîchissement toutes les 16 ms pendant toute session vocale** —
   [main.rs:1917-1923](../src/main.rs:1917) redessine 60 fois par seconde dès qu'on est connecté, donc pendant
   que WoW tourne, et 10 fois par seconde le reste du temps. C'est la première cause probable des 18,5 %
   d'un cœur en vocal. Correctif : redessiner sur événement, garder 30 à 50 ms pour les seules vues à vumètre,
   250 ms ou plus fenêtre en arrière-plan. **S, gain le plus rentable de l'audit.**
   *Mise à jour : faux tel quel. Le son (micro, voix reçue, musique) est relayé par cette boucle ; il faut
   d'abord sortir la pompe audio sur un fil dédié. Effort M, reporté en 0.5.4
   ([CADRAGE-0.5.3.md](CADRAGE-0.5.3.md), lot C).*
2. **Sauvegarde toutes les 5 s sur le fil d'interface** — [main.rs:1169](../src/main.rs:1169) sérialise et
   synchronise `client.json` (jusqu'à environ 6 Mo) sans vérifier s'il a changé. Correctif : marqueur de
   modification, écriture sur un fil dédié. S.
3. **Allocations dans les fonctions de rappel audio** — [audio.rs:447](../src/audio.rs:447) et
   [audio.rs:524](../src/audio.rs:524) clonent les réglages (table et chaînes) une centaine de fois par seconde
   dans les fils temps réel. Risque de craquements quand WoW charge la machine. S.
4. **Fils et moteurs asynchrones** — environ 25 fils créés à la demande, une dizaine de moteurs tokio créés à
   la volée, un client HTTP construit par requête, des attentes actives de 10 à 25 ms. Un moteur partagé à deux
   fils et un client HTTP par domaine réduiraient fils et mémoire. M.
5. **Démarrage** — 20 images décodées en pleine résolution ; réglé par la pré-réduction.
6. **Caches** — 50 000 noms d'objets au plus avec double copie ([market.rs:21](../src/market.rs:21)) ;
   l'éviction des textures de `remote_images.rs` est à vérifier ; le WAV d'ambiance est recopié en mémoire à
   chaque lancement ([music.rs:197](../src/music.rs:197)).

La part incompressible : libwebrtc et ses 20 à 30 fils en vocal.

### 1.3 Robustesse audio, réseau et données

1. **Risque de perte de données** — si `client.json` est illisible, l'application démarre avec des données
   vides ([main.rs:268-272](../src/main.rs:268)) et la sauvegarde automatique écrase le fichier 5 s plus tard :
   compagnons, carnet et historique perdus. Correctif : mettre le fichier de côté sous un nom daté et bloquer
   la sauvegarde. **S, à faire tôt.**
2. **Pas de reconnexion automatique** — une déconnexion LiveKit plus longue que la reprise interne du SDK
   termine la session ([main.rs:897-900](../src/main.rs:897)) ; le champ `retry` est écrit mais jamais lu
   ([main.rs:246](../src/main.rs:246)). En jeu, le joueur ne s'en aperçoit pas. Correctif : nouvelles
   tentatives espacées (1, 2, 5, 10, 30 s) et son d'alerte. M.
3. **Fermeture de salon** — à l'arrêt, `room.close()` n'est probablement jamais attendu
   ([network.rs:47-52](../src/network.rs:47)), d'où un possible participant fantôme (à vérifier), et l'attente
   du fil réseau se fait sur le fil d'interface ([network.rs:131-144](../src/network.rs:131)), ce qui peut
   figer la fenêtre au changement de salon.
4. **Périphériques audio** — pas de repli sur le périphérique par défaut quand le périphérique nommé a
   disparu ([audio.rs:727-736](../src/audio.rs:727)) ; le changement de périphérique par défaut de Windows
   n'est pas suivi ; la récupération abandonne après 10 essais ([main.rs:1112-1158](../src/main.rs:1112)).
   Débrancher un casque USB laisse la voix muette. M.
5. **Délais HTTP hétérogènes** (8 à 300 s, parfois sans délai de connexion), aucune nouvelle tentative.

### 1.4 Simplification du code

- **`src/main.rs`** (2 624 lignes) : `App` porte environ 90 champs ; `tick` fait 594 lignes
  ([main.rs:627](../src/main.rs:627)), `update` 378, `draw_window` 365. Les fenêtres sont désignées par des
  chaînes ([main.rs:1990](../src/main.rs:1990)). Découpage proposé : sous-états `session`, `audio`, `jukebox`,
  `personnages`, `persistance`, `ressources`, et une énumération des fenêtres. L.
- **`src/market.rs`** (1 739 lignes) : `MarketPanel` a 37 champs mêlant disque, web, index et interface.
  Découpage proposé : dossier `src/market/` avec `index`, `chart`, `format` et une vue par fichier. M.
  À faire **après** la 0.5.1, pour ne pas mélanger correctif et réorganisation.
- **`src/model.rs`** (1 583 lignes) : fourre-tout. Découpage mécanique en `settings`, `roster`, `chat`,
  `extras_cache`, `craft`, `loot`. S à M.
- **Doublons** : `money` et `age` existent trois fois, `now_ms` deux fois, la construction du client HTTP
  une douzaine de fois.
- **Vestiges** : champ `retry`, chemin `start_remote` inutilisé, `assets/youtube-player.html` et deux images
  non référencées, copies datées de `src/` dans `server/runtime/` qui polluent les recherches.
- **Documentation fausse** : [README.md](../README.md) (lignes 87 et 93) et
  [DEPENDENCIES.md](DEPENDENCIES.md) (ligne 139) affirment qu'aucun outil d'extraction n'est livré.
  À corriger d'autant que le dépôt est public et sert au dossier SignPath.
- Aucun `TODO`, et les `unwrap` hors tests sont gardés : pas de dette de ce côté.

### 1.5 Temps de compilation

- Pas de `[profile.release]` : ajouter un profil de livraison (`lto = "thin"`, `strip`) — S. `panic = "abort"`
  est à valider avec libwebrtc.
- `.cargo/config.toml` impose `jobs = 2` à tout le graphe (619 paquets), pas seulement à `webrtc-sys`.
- Un seul paquet pour 10 binaires : `axum` et les fonctions serveur de `livekit-api` sont compilées avec le
  client, et l'assistant de mise à jour attend tout le graphe. Un espace de travail `protocol` / `client` /
  `server` / `update-helper` / `tools` réglerait cela. M à L.
- Le flux GitHub ne met en cache que le registre, pas `target/` : chaque construction recompile libwebrtc.
  Ajouter `Swatinem/rust-cache` (gratuit). S.

### 1.6 Les dix actions, par ordre de rendement

| # | Action | Gain | Effort |
|---|---|---|---|
| 1 | Rafraîchissement sur événement au lieu de 16 ms | Processeur en jeu | S |
| 2 | Protéger `client.json` et sauvegarder seulement après modification, hors fil d'interface | Pas de perte de données, fluidité | S |
| 3 | Sortir les outils jukebox de l'EXE (option A, sinon B et C) | 142 Mo en moins, Smart App Control | M |
| 4 | Reconnexion automatique et fermeture propre du salon | Fiabilité en partie | M |
| 5 | Supprimer les allocations des fonctions de rappel audio | Craquements | S |
| 6 | Pré-réduire les PNG, ambiance en OGG | 33 Mo en moins, démarrage | S |
| 7 | Périphériques : repli, suivi du défaut, essais non plafonnés | Fiabilité audio | M |
| 8 | Profil de livraison, `jobs`, cache de construction GitHub | Constructions plus rapides | S |
| 9 | Découper `main.rs`, puis `market/` et `model/` | Maintenabilité | L, M, S à M |
| 10 | Espace de travail, moteur et client HTTP partagés, ménage et documentation | Compilation, fils, clarté | M à L |

## 2. Fonctions à ajouter pour un compagnon de groupe

### 2.1 Ce qui existe déjà

- **Addon → application** : un seul canal, les SavedVariables par personnage ([addon.rs:308](../src/addon.rs:308)).
  L'addon capture en mémoire sur événements ([LaTaverne.lua:146-158](../addon/LaTaverne/LaTaverne.lua:146)),
  mais WoW n'écrit le fichier qu'au `/reload`, à la déconnexion ou à la sortie du jeu. L'application relit
  les fichiers toutes les 10 s ([ui_addon.rs:493-497](../src/ui_addon.rs:493)).
- **Contenu du relevé** : identité, niveau, race, classe, guilde, équipement, sacs, rangs de métiers, donjons
  et quêtes (si ForeverDungeonJournal est installé), recettes vues fenêtre de métier ouverte (500 au plus),
  prix de l'hôtel des ventes affichés ou venant d'Auctionator (400 au plus).
  Absents : or, durabilité, zone, verrous d'instance, temps de recharge des métiers, banque, courrier.
- **Partage entre amis** : uniquement par la fiche diffusée dans le salon vocal
  ([protocol.rs:176-189](../src/protocol.rs:176)), sur consentement, par personnage. Le serveur ne garde rien.
  Les recettes relevées par l'addon ne sont pas partagées ; un ami hors ligne et jamais croisé est invisible.
- **Calendrier** : carnet local et calendrier de groupe sur le serveur (`POST /v1/calendar`,
  [server/api.rs:418](../server/api.rs:418)). Rôles Tank, Soigneur, DPS, composition figée 1/1/3
  ([adventures.rs:93-96](../src/adventures.rs:93)), révision optimiste, actualisation manuelle, aucun rappel.
- **Vocal** : deux salons fixes, 10 personnes au plus, raccourci global par `RegisterHotKey`
  ([hotkey.rs:171-276](../src/hotkey.rs:171)). Le halo « qui parle » n'existe que dans la fenêtre de l'application.

### 2.2 Trous constatés

1. **Compatibilité de l'addon avec Forever non prouvée.** Le `.toc` déclare l'interface 16001, mais le code
   appelle des API de type moderne (`C_Container`, `C_TradeSkillUI`, `C_AuctionHouse`), protégées par `pcall`.
   Si Forever n'expose que les API classiques, sacs, recettes et prix remontent vides avec un simple
   avertissement. [ADDON-PROTOTYPE.md](ADDON-PROTOTYPE.md) reconnaît que la validation en jeu reste à faire.
   *Mise à jour : Forever utilise l'API moderne (voir 2.6) ; le risque est donc faible, mais la validation
   en jeu reste à faire.*
2. **Pas de temps réel côté jeu** (voir 2.3).
3. **Aucune mémoire de groupe sur le serveur** hors calendrier.
4. **Calendrier rigide** : 5 places seulement, pas de remplaçants ni de « peut-être », pas de modification,
   et deux inscriptions simultanées se rejettent à cause de la révision globale ([adventures.rs:152](../src/adventures.rs:152)).
   L'identité d'organisateur tient à un fichier local : une réinstallation la perd.
5. **Raccourci vocal** : `RegisterHotKey` consomme la touche (WoW ne la reçoit pas), pas de boutons de souris,
   lettres seulement avec Ctrl ou Alt, jamais essayé avec WoW au premier plan.
6. **Écarts** : addon en 0.4.0 quand l'application est en 0.5.0 ; ADDON-PROTOTYPE annonce 512 Kio, le code
   accepte 2 Mio ([addon.rs:5](../src/addon.rs:5)) ; WOW-EXPERIENCE titre encore 0.3.0.

### 2.3 Ce que « l'addon ne fait pas de réseau » implique

- **Jeu → PC** : seulement au `/reload` ou à la déconnexion. Le délai réel se compte en minutes ou en heures.
  L'interface doit toujours afficher l'âge du relevé, ce qu'elle fait déjà.
- **Jeu ↔ jeu** : les messages d'addon (`SendAddonMessage` en groupe, raid ou guilde, environ 255 octets,
  débit bridé) sont le seul vrai direct, mais il reste dans le jeu.
- **PC → jeu** : l'application peut écrire un fichier de données Lua que l'addon charge à la connexion ou au
  `/reload` (prochaine sortie, liste de préparation).
- **À proscrire** : pont par pixels et capture d'écran, lecture de mémoire, injection.
- **Conclusion** : l'application et le serveur portent le temps réel (vocal, canal de données, API) ;
  le jeu fournit des photos datées.

### 2.4 Idées, avec intérêt, effort, fichiers et dépendances

| # | Fonction | Intérêt pour le groupe | Effort | Fichiers | Dépendances |
|---|---|---|---|---|---|
| 0 | **Valider l'addon en jeu sur Forever** : commande `/taverne diag` (API présentes, addons chargés, essai de message d'addon en monde ouvert), un relevé réel, remplacement de `GetItemInfo` par `C_Item.GetItemInfo` | Tout le reste en dépend | S | `addon/LaTaverne/*.lua`, `addon/tests` | Une séance en jeu |
| 1 | Actualisation automatique du calendrier (à l'ouverture, puis par minute ou sur message « calendrier modifié ») | Chacun voit les inscriptions sans y penser | S | `ui_calendar.rs`, `protocol.rs`, `network.rs` | Serveur, facultatif |
| 2 | Inscriptions sans faux conflit : révision vérifiée seulement pour modifier ou annuler | Plus de « Actualisez… » à plusieurs | S | `adventures.rs:140-193` | Serveur |
| 3 | Rappels Windows 60 et 15 minutes avant une sortie (notification, son, barre des tâches) | Personne ne rate la sortie | S à M | nouveau `src/reminders.rs`, `main.rs`, `Cargo.toml` (`windows-sys`) | Application lancée |
| 4 | Annonces Discord par webhook (création, annulation, rappel), adresse rangée côté serveur | Joint ceux qui n'ont pas l'application ouverte | S | `server/api.rs` | Webhook Discord gratuit |
| 5 | Raccourci vocal robuste : touche non consommée, boutons de souris, touche seule | Indispensable en combat | M | `hotkey.rs`, `model.rs` (`MicShortcut`), `ui_voice.rs` | Essai réel WoW au premier plan |
| 6 | Relevé enrichi : or, durabilité, zone, verrous d'instance, temps de recharge des métiers | « Qui est verrouillé, qui doit réparer » | M | `LaTaverne.lua`, `addon.rs`, `addon_view.rs`, `shared_adventures.rs` | Idée 0 |
| 7 | Calendrier étendu : 5, 10, 20 ou 40 places, rôle Flexible, remplaçants, « peut-être », modification | Organiser vraiment les soirées et les raids | M | `adventures.rs`, `ui_calendar.rs`, `server/api.rs` | Serveur |
| 8 | **Répertoire des recettes du groupe** (« qui peut fabriquer X »), stocké sur le serveur, sur consentement | Cœur du compagnon ; marche ami hors ligne ; ne dépend plus de l'API Blizzard | M à L | `shared_adventures.rs`, nouvelle route dans `server/api.rs`, `workshop_cache.rs`, `ui_addon.rs` | Serveur, idée 0 |
| 9 | Demandes de fabrication partagées (ouverte, acceptée, faite), suite du brouillon actuel | Remplace le copier-coller | M | `ui_craft.rs`, `workshop.rs`, `server/api.rs` | Idée 8 |
| 10 | Préparation de sortie : verrous, durabilité et quêtes en commun des inscrits | Tout le monde arrive prêt | S à M | `ui_calendar.rs`, `ui_friend.rs:159`, `ui_addon.rs` | Idées 6 et 7 |
| 11 | Rappel et liste de préparation en jeu, par fichier de données écrit par l'application | Rappel même en plein jeu | M | `addon_install.rs`, `.toc`, `Interface.lua` | Pris en compte au `/reload` |
| 12 | **Marges de fabrication** dans l'Atelier, d'après `/v1/crafting` d'AHledger | « Que fabriquer ce soir » | M | `market_web.rs`, `ui_craft.rs` | Après la 0.5.1 ; conditions AHledger |
| 13 | Prix AHledger en jeu : l'addon lit `AHledgerAPI` si l'addon AHledger est présent | Prix dans les infobulles sans requête | S | `Economy.lua`, `.toc` (`OptionalDeps`) | Addon AHledger ; ne pas archiver ces prix dans le relevé |
| 14 | Surcouche « qui parle » : petite fenêtre toujours au premier plan (WoW en fenêtré plein écran) | Savoir qui parle sans quitter le jeu | M | `main.rs` (fenêtre secondaire), `ui_roster.rs` | Aucune |
| 15 | Suivi du groupe en direct dans le jeu, par messages d'addon : quêtes en commun, niveaux, zone. **Monde ouvert seulement** : Blizzard bloque les messages d'addon en donjon et en raid (2.6) | Utile pour le leveling à plusieurs, sans effet en instance | M à L | nouveau `addon/LaTaverne/Comm.lua`, `Interface.lua` | Idée 0 (essai de message d'addon) |
| 21 | Quêtes et leveling du groupe dans le relevé : journal de quêtes du jeu (`C_QuestLog`), niveau, expérience ; quêtes en commun et écart de niveaux affichés dans l'application | « Tu en es où », quel donjon faire ensemble | M | `LaTaverne.lua`, `addon.rs`, `addon_view.rs`, `ui_friend.rs` | Idée 0 ; mémoire serveur pour les amis hors ligne |
| 22 | Sources créditées : source portée par chaque donnée du relevé, page « Sources et remerciements » (application, README, addon), fonction qui s'efface si l'addon tiers manque | Règle demandée par Brice ; dépôt public | S | `LaTaverne.lua`, `addon_view.rs`, `README.md` | Aucune |
| 23 | Annonces vocales par la synthèse de Windows (sortie dans 15 minutes, arrivée d'un ami) et baisse du jukebox quand quelqu'un parle | Information sans quitter le jeu, y compris en raid | M | `music.rs`, `audio.rs`, nouveau `src/announce.rs` | Aucune |
| 16 | Salons vocaux par sortie ou par raid | Deux groupes en parallèle | M à L | `server/api.rs:20`, `network.rs`, `ui_room.rs` | Serveur, LiveKit |
| 17 | Notes de donjon et stratégies partagées | Mémoire du groupe | M | module du type d'`adventures.rs`, `addon_view.rs`, `server/api.rs` | Serveur |
| 18 | Liste de souhaits et attribution du butin par sortie | Moins de discussions sur le butin | M | `shared_adventures.rs`, `ui_calendar.rs`, `model.rs` (`parse_loot`) | Serveur |
| 19 | Banque partagée d'un personnage « banquier », en lecture seule | Savoir ce qui est disponible | M | `LaTaverne.lua`, `shared_adventures.rs`, `workshop.rs` | Idées 6 et 8 |
| 20 | Journal de session (présents, durée, butin, progression entre deux relevés) | Souvenirs et suivi | M | nouveau `src/session_log.rs`, `main.rs` | Local |

Le jukebox mérite une remarque à part : `yt-dlp` et `ffmpeg` ne sont pas signés par leurs éditeurs et resteront
bloqués par Smart App Control chez les amis concernés, même une fois l'EXE signé par SignPath. Voir 1.1.

### 2.5 Feuille de route proposée (révisée le 14 novembre 2026)

**Fait.** 0.5.1 — AHledger utilisable (section 3). 0.5.2 — noms des objets AHledger, recherche par nom,
heure locale. Les deux sont publiées sur le canal de mise à jour.

**0.5.3 — échéances et filet de sécurité.** Petite version, à publier avant le 10 décembre 2026.

1. AHledger : espacer les requêtes de 2,5 s au lieu de 2 s (2 s donne exactement le plafond de 30 par
   minute). Le retrait du 30 jours en mode web est déjà fait depuis la 0.5.1.
   Détail de la version : [CADRAGE-0.5.3.md](CADRAGE-0.5.3.md).
2. Action 2 du tableau 1.6 : protection de `client.json`. L'action 1 (rafraîchissement) est reportée en
   0.5.4 : elle exige de sortir d'abord la pompe audio de la boucle d'affichage.
3. Idée 0 : commande `/taverne diag`, correction de `GetItemInfo`, addon passé à la version de l'application.
4. Idée 22 : sources créditées.
5. Hors code : essai de `yt-dlp` sur le VPS avec trois ou quatre liens, pour décider du jukebox (1.1).

**0.5.4 — sorties et vocal.** Rien ici ne dépend de l'addon. *Codée le 14 novembre 2026, sauf la pompe
audio et le jukebox : voir [NOUVEAUTES-0.5.4.md](NOUVEAUTES-0.5.4.md). La 0.5.3, jamais publiée, y est incluse.*

1. Idées 1 et 2 : calendrier vivant et sans faux conflit.
2. Idées 3 et 4 : rappels Windows et annonces Discord.
3. Idée 5 : raccourci vocal robuste, avec essai réel WoW au premier plan.
4. Action 4 du tableau 1.6 : reconnexion automatique et fermeture propre du salon. Avec elle, l'action 1 :
   pompe audio sur un fil dédié, puis affichage ralenti. À valider à deux en vocal réel.
5. Jukebox selon le résultat de l'essai : flux par le VPS, sinon téléchargement à la demande.

**0.5.5 — pompe audio** (palier 🔴 : chemin de la voix). Sortir le relais du son de la boucle d'affichage
sur un fil dédié, puis ralentir l'affichage ; périphériques audio (action 7). À faire seule et à valider à
deux en vocal réel, après les essais de la 0.5.4.

**0.6 — la mémoire partagée du groupe** (palier 🔴 Structurant : schéma serveur). *Découpée en cinq tranches
dans [CADRAGE-0.6.md](CADRAGE-0.6.md) ; la 0.6.0 (répertoire des recettes) est codée le 14 novembre 2026,
voir [NOUVEAUTES-0.6.0.md](NOUVEAUTES-0.6.0.md).*

1. Idée 8, puis idée 9 : répertoire des recettes et demandes de fabrication. C'est la fonction qu'aucun
   addon existant ne couvre pour un groupe d'amis hors guilde commune (2.6).
2. Idée 21 : quêtes et leveling du groupe.
3. Idée 7 : calendrier étendu aux raids.
4. Idées 6 et 10 : relevé enrichi et préparation de sortie.
5. Idées 12 et 13 : marges et prix AHledger.

**0.7 — immersion et direct**

1. Idée 14 : surcouche « qui parle ». Idée 23 : annonces vocales. Ce sont les seuls directs possibles en raid.
2. Idée 15 : suivi de groupe par messages d'addon, en monde ouvert, si l'essai de l'idée 0 est concluant.
3. Idée 11 : rappel et liste de préparation en jeu.
4. Idées 16 à 20, selon l'envie du groupe.

Chaque ajout côté serveur reprend le modèle éprouvé de `calendar.json` (verrou, révision, validation bornée,
écriture atomique), et toute donnée publiée reste une projection volontaire.

### 2.6 Constats sur WoW Forever (recherches du 14 novembre 2026)

Sources : sites de guides tiers, Warcraft Wiki, dépôts GitHub et pages CurseForge des addons. Aucune
documentation Blizzard lue directement, rien vérifié en jeu.

- **Le jeu** : officiel Blizzard, sorti le 4 novembre 2026, niveau maximum 60, interface `16001`, addons dans
  `World of Warcraft\_forever_\Interface\AddOns\`.
- **API moderne** (base Midnight 12.1.5) : les familles `C_*` qu'appelle notre addon existent. Les anciens
  globaux (`GetItemInfo`, `GetSpellInfo`, `GetNumSkillLines`) sont signalés absents ; un seul nous concerne,
  [Economy.lua:15](../addon/LaTaverne/Economy.lua:15). Les addons Classic Era ne se chargent pas.
- **Messages d'addon bloqués en instance** (donjons, raids), et **données de combat masquées** (vie des
  unités, journal de combat). Pas d'aide de combat possible ; pas de direct jeu-à-jeu en raid.
- **Quêtes** : Questie 12.9.0 a une version Forever. Licence GPLv3, « tous droits réservés » en cas de doute :
  sa base ne doit jamais entrer dans notre dépôt MIT. Son API publique (`Questie.API`) ne donne que l'état
  « prêt », les mises à jour de quêtes et une icône d'objectif, pas de coordonnées. Guidelime (gratuit) et
  RestedXP (payant au-delà du niveau 20 environ) font le guidage.
- **Artisanat** : Guildhall (MIT), Guildon (GPLv3) et GuildCrafters répondent à « qui fabrique quoi », mais
  uniquement par le canal de guilde et entre joueurs connectés.
- **Raid** : Deadly Boss Mods et BigWigs existent ; WeakAuras n'a pas de version Forever ; le jeu a son propre
  compteur de dégâts.
- **Prix** : Auctionator a une version Forever ; l'addon AHledger est « tous droits réservés », on ne lit que
  `AHledgerAPI`.
- **Non trouvé** : la page et la licence de ForeverDungeonJournal sous ce nom ; le comportement exact de
  `SendAddonMessage` en instance (échec silencieux ou erreur).

Ligne de conduite qui en découle :

1. Notre addon reste le seul obligatoire et lit d'abord ce que le jeu donne lui-même.
2. Les addons tiers sont des sources facultatives : lus s'ils sont présents, jamais recopiés, toujours
   crédités (idée 22).
3. On ne refait pas le guidage de quête ; La Taverne apporte la couche de groupe.
4. En raid, tout passe par l'application et le vocal.

## 3. AHledger dans l'Atelier : diagnostic et plan 0.5.1

### 3.1 Diagnostic confirmé, mesures du 14/11/2026

Le diagnostic transmis est confirmé, par lecture du code et par quelques requêtes réelles
(7 au total, avec l'agent utilisateur de La Taverne, marché `forever.normal.horde.eu`).

| Appel | `Cache-Control` reçu | `Age` observé | Durée calculée par 0.5.0 | Effet |
|---|---|---|---|---|
| `/v1/markets` | `public, max-age=300` | 220 s | 80 s | la liste des marchés vit entre 0 et 300 s, au hasard |
| `/v1/pricetable/{marché}` (251 Ko, 5 898 objets) | `public, max-age=60, s-maxage=60` | 58 s | **2 s** | le tableau s'efface presque aussitôt, ou « a expiré pendant son chargement » |
| `/v1/prices/{marché}/{objet}?range=7d` | `public, max-age=60, s-maxage=300` | 0 à 300 s | **nulle dès que `Age` ≥ 60**, soit environ 4 fois sur 5 pour un objet déjà demandé | rejet : « ne fournit pas de durée de cache exploitable » |
| `…?range=30d` | `private, max-age=60` | aucun | 60 s | fonctionne, mais voir 3.3 |

Les causes, dans le code :

1. **Durée de cache** — [market_web.rs:274-292](../src/market_web.rs:274) calcule `max-age − Age` et rejette toute
   durée nulle ([market_web.rs:231](../src/market_web.rs:231)). Le CDN d'AHledger (Cloudflare) garde l'historique
   300 s alors que `max-age` vaut 60 : une réponse servie par le CDN est donc le plus souvent « périmée à
   l'arrivée » selon ce calcul. Le test [market_web.rs:522-536](../src/market_web.rs:522) fige ce comportement
   (`max-age=60` avec `Age: 60` doit être refusé).
2. **Effacement à l'expiration** — [market.rs:317-338](../src/market.rs:317) supprime marchés, tableau, lignes et
   historique dès que la durée est écoulée, y compris les lignes affichées.
3. **Liste de marchés exigée « encore valide »** — [market.rs:463-472](../src/market.rs:463) refuse toute requête
   de prix si la liste des marchés a expiré : il faut recliquer « Charger les marchés ».
4. **Rien d'automatique, rien de mémorisé** — le commentaire [market.rs:492](../src/market.rs:492) l'assume
   (« No automatic requests ») ; `selected_web_market` et `web_mode` ne sont enregistrés nulle part
   (seul `saved.market`, le marché local, l'est dans [workshop.rs:28](../src/workshop.rs:28)).
5. **Clic perdu** — [market.rs:460](../src/market.rs:460) ignore sans message toute demande faite pendant
   qu'une autre est en cours : cliquer un objet pendant le chargement du tableau ne charge pas son historique.
6. **Jamais essayé en vrai** — [VALIDATION-ATELIER-0.5.0.md:85](VALIDATION-ATELIER-0.5.0.md:85) indique que les
   essais HTTPS ont échoué sur le DNS et que le service en direct n'a pas été validé. Les réponses synthétiques
   des tests n'avaient pas d'en-tête `Age` venant d'un CDN.

Ce que voit Brice : il charge les marchés, choisit, charge les prix, et tout disparaît en quelques secondes ;
l'historique d'un objet échoue presque toujours. D'où l'impression de ne jamais être « connecté ».

### 3.2 Ce que permettent les conditions d'AHledger

La page <https://ahledger.com/developers> a été lue le 14/11/2026 dans le navigateur intégré (les accès
automatiques par `curl` reçoivent un 429 de la protection Vercel, ce qui explique l'échec précédent).

- **Usage** : gratuit pour l'usage personnel et les outils communautaires distribués gratuitement, avec crédit.
  La Taverne entre dans ce cadre. Aucune dépense.
- **Cache** : chaque réponse porte un `Cache-Control`, à respecter. À partir du **10 décembre 2026**, il est
  interdit de garder une réponse au-delà de sa durée de cache : on la conserve le temps permis, puis on
  redemande. Constituer une archive exige une licence payante. Le choix « mémoire seule, jamais sur disque »
  de la 0.5.0 est donc le bon et doit rester.
- **Débit** : 300 requêtes par minute aujourd'hui ; **30 par minute sans clé à partir du 10 décembre 2026**.
- **Tableau des prix** : reste ouvert sans clé, envoie un `ETag`. À partir du 10 décembre, 60 téléchargements
  complets par heure et par marché ; une réponse `304` à une requête `If-None-Match` ne compte pas.
  Vérifié : l'`ETag` est bien présent et la requête conditionnelle renvoie `304` avec un nouveau `Cache-Control`.
- **Historique** : sans clé, 24 h et 7 jours ; **30 jours exigera une clé gratuite à partir du 10 décembre**
  (réponse `403`). La réponse 30 jours actuelle porte déjà un champ `notice` qui l'annonce.
  Une clé se crée sur un compte AHledger et s'envoie en `Authorization: Bearer ahlk_…`.
- **Crédit** : les mots « Prices from AHledger » liés à la page de l'objet (bloc `attribution` de la réponse)
  ou à ahledger.com pour une liste. Le client affiche « Prix fournis par AHledger » avec le bon lien
  ([market.rs:982](../src/market.rs:982), [market.rs:1002](../src/market.rs:1002)) : conforme dans l'esprit ;
  reprendre la formule anglaise exacte lèverait tout doute.
- **Fraîcheur réelle** : les prix viennent de scans de joueurs, synchronisés environ toutes les 30 minutes.
  Le tableau reçu à 11 h 12 UTC datait de 10 h 39. Redemander chaque minute renvoie donc presque toujours `304`.

Autres points utiles relevés sur la page :

- Le tableau contient, par objet : médiane, minimum, quantité, **médiane 7 jours, médiane 30 jours, plus bas
  et plus haut sur 30 jours, ventes estimées par jour**. Le client ne lit que les trois premiers champs
  ([market_web.rs:369-378](../src/market_web.rs:369)).
- `/v1/tooltip/{marché}?items=…` : jusqu'à 100 objets par appel, avec leur nom.
- `/v1/crafting/{marché}?profession=…` : marge de chaque recette (coût des composants, valeur nette après la
  taxe de l'hôtel des ventes, ventes par jour).
- L'addon AHledger (≥ 0.9.8) expose en jeu `AHledgerAPI.GetPrice(objet)` aux autres addons, sans réseau.

### 3.3 Plan de correction 0.5.1

Palier de risque proposé : 🟡 Standard (réseau tiers, conditions d'usage à respecter). Effort total : **M**
(une à deux séances). Deux fichiers touchés pour l'essentiel : `src/market_web.rs` et `src/market.rs`.

#### Étape 1 — Durée de cache compatible avec le CDN (`market_web.rs`) — S

- Remplacer le calcul de [market_web.rs:286-291](../src/market_web.rs:286) par :
  `durée = clamp(max-age − Age, plancher, max-age)` avec `plancher = min(max-age, 60 s)`,
  toujours plafonnée à 3 600 s. `no-store` et `no-cache` restent refusés. `s-maxage` reste ignoré.
- Résultat sur les en-têtes observés : tableau 60 s, historique 60 s, marchés 80 à 300 s.
- Justification : le compteur part de la réception par La Taverne et ne dépasse jamais le `max-age` annoncé.
  C'est la lecture directe de « gardez la réponse aussi longtemps que son `Cache-Control` le permet, puis
  redemandez ». L'`Age` mesure le séjour dans le CDN du fournisseur, qu'il règle lui-même plus long que `max-age`.
- Mettre à jour le test [market_web.rs:522-536](../src/market_web.rs:522) avec les cas réels :
  (`max-age=60, s-maxage=300`, `Age: 148` et `252`) → 60 s ; (`max-age=300`, `Age: 220`) → 80 s ;
  (`max-age=60`, `Age: 58`) → 60 s ; `private, max-age=60` → 60 s ; `no-store` → refus ; absence d'en-tête → refus.

#### Étape 2 — Revalidation par `ETag` du tableau (`market_web.rs`) — S/M

- Le fil de travail garde en mémoire `(marché, ETag)` du dernier tableau reçu et envoie `If-None-Match`.
- Nouvelle variante de réponse « inchangé » : sur `304`, `market.rs` prolonge la validité du tableau déjà
  affiché avec la durée du nouveau `Cache-Control`, sans rien retélécharger (251 Ko économisés par minute).
- Indispensable avant le 10 décembre : sans cela, une actualisation par minute atteint exactement le plafond
  de 60 téléchargements complets par heure.

#### Étape 3 — Ne plus vider l'écran : état « à actualiser » puis actualisation automatique (`market.rs`) — M

- Dans [market.rs:317-338](../src/market.rs:317), séparer deux cas :
  - **Vue AHledger visible** : à l'expiration, les lignes restent affichées, marquées
    « relevé de 11 h 39 · actualisation… », et une requête de revalidation part automatiquement
    (tableau avec `ETag` ; historique de l'objet ouvert). C'est le « puis redemandez » des conditions.
  - **Atelier fermé ou autre onglet** : purge à l'expiration comme aujourd'hui, sans aucune requête en
    arrière-plan. Les données sont rechargées à la réouverture (étape 4).
- Si la revalidation échoue (réseau coupé, 429, 503) : respecter `Retry-After` (déjà géré,
  [market_web.rs:199-214](../src/market_web.rs:199)), réessayer une fois, puis purger avec un message clair.
  On ne garde pas indéfiniment un prix que le fournisseur ne permet plus de garder.
- Par égard pour le fournisseur : suspendre l'actualisation automatique après 10 minutes sans interaction
  dans la fenêtre, et la reprendre au premier clic.
- Ligne d'état unique et lisible, par exemple :
  « Connecté à AHledger · Normal Horde EU · relevé de 11 h 39 · vérifié il y a 20 s ».

#### Étape 4 — Chargement automatique et marché mémorisé (`market.rs`, `workshop.rs`) — S/M

- À l'entrée dans « AHledger · web » ([market.rs:551](../src/market.rs:551)) : si la liste des marchés est
  absente, la demander ; à sa réception, si le marché mémorisé y figure, demander son tableau.
- Une petite file d'attente (deux requêtes au plus) remplace l'abandon silencieux de
  [market.rs:460](../src/market.rs:460) : la dernière demande de l'utilisateur est servie dès que la
  précédente se termine. Cela corrige aussi le clic perdu sur un objet.
- [market.rs:463-472](../src/market.rs:463) : exiger que le marché figure dans la **dernière liste reçue
  pendant la session**, et non dans une liste encore valide. La liste est rafraîchie en tâche de fond
  quand elle expire et que la vue est visible.
- Mémoriser `web_market` et `web_mode` dans `Saved` ([workshop.rs:28](../src/workshop.rs:28)), à côté du marché
  local. C'est une préférence de l'utilisateur, pas une donnée du fournisseur. Le principe « le marché web ne
  se déduit jamais du royaume local » est conservé : on rappelle seulement le dernier choix explicite.
  Le test [market.rs:1664](../src/market.rs:1664) (marché vide par défaut) reste vrai.
- Les boutons « Charger les marchés » et « Actualiser les prix » restent, comme commandes manuelles.

#### Étape 5 — Historique 30 jours et clé (`market.rs`, `market_web.rs`) — S

- Lire le champ `notice` des réponses et l'afficher.
- À partir du 10 décembre, « 30 jours » en mode web renverra `403` sans clé. Proposition pour la 0.5.1 :
  en mode web, n'offrir que 7 jours (les médianes 30 jours du tableau restent disponibles, étape 6).
  La prise en charge d'une clé personnelle, rangée dans le gestionnaire d'identifiants Windows
  (`src/credentials.rs`), peut attendre : elle suppose que chaque ami crée un compte AHledger.
  Une clé ne doit en aucun cas être embarquée dans l'EXE ni dans le dépôt public.

#### Étape 6 — Petits gains sans requête supplémentaire (facultatif, 0.5.1 ou 0.5.2) — S

- Lire les colonnes 5 à 9 du tableau : médianes 7 et 30 jours, extrêmes 30 jours, ventes par jour.
  La liste peut alors signaler « sous sa médiane 30 jours » sans aucun appel d'historique.
- Reprendre la formule « Prices from AHledger » pour le crédit.
- Noms des objets inconnus du catalogue local (« Objet #123 ») : `/v1/tooltip` par lots de 100, en mémoire.

#### Validation de la 0.5.1

- Tests unitaires : durée de cache (cas réels ci-dessus), `304`, expiration visible / non visible, file
  d'attente, marché mémorisé absent de la liste, `notice`.
- **Un essai réel**, absent de la 0.5.0 : un test marqué `#[ignore]`, lancé à la main, qui appelle une fois
  les trois points d'accès et vérifie qu'ils produisent des données valides pendant au moins 30 s.
- Recette manuelle : ouvrir l'Atelier, constater le chargement automatique, laisser 5 minutes, vérifier que
  l'écran ne se vide pas et que le journal ne montre que des `304` ; couper le réseau, vérifier le message
  et la purge ; relancer l'application, vérifier que le marché est retrouvé.
- Documentation : corriger [ATELIER-AH-0.5.0.md](ATELIER-AH-0.5.0.md) (lignes 41 à 59) et la ligne 73 de
  [VALIDATION-ATELIER-0.5.0.md](VALIDATION-ATELIER-0.5.0.md).
- Fiche de piège à créer dans la référence maison : « `max-age − Age` derrière un CDN dont `s-maxage`
  dépasse `max-age` » et « toujours un essai réel d'une API tierce avant publication ».

## 4. Décisions attendues de Brice

**État au 14 novembre 2026, après les 0.5.1 et 0.5.2.** Les décisions 1 et 2 ci-dessous sont soldées (0.5.1
publiée). Restent ouvertes :

- **A. Contenu de la 0.5.3** tel que proposé en 2.5 ?
- **B. Historique 30 jours** (ancienne décision 3) : soldée, il est déjà retiré du mode web depuis la 0.5.1.
- **C. Jukebox** (ancienne décision 4) : faire l'essai de `yt-dlp` sur le VPS ?
- **D. Séance en jeu** (ancienne décision 5) : quand lancer `/taverne diag` et faire un relevé réel ?
- **E. Ordre des 0.6 et 0.7** : artisanat et quêtes d'abord (proposé), ou vocal et surcouche d'abord ?
- **F. Sources créditées** : la ligne de conduite de 2.6 convient-elle telle quelle ?

Liste d'origine, pour mémoire :

1. **Feu vert pour la 0.5.1 AHledger** (étapes 1 à 5 ; l'étape 6 en option) ?
2. **Durée de cache** : plancher de 60 s compté à la réception, borné par `max-age` (recommandé), ou lecture
   stricte de l'en-tête `Age` avec simple conservation à l'écran ? En cas de doute, une question au
   fournisseur par son formulaire de contact lèverait l'ambiguïté.
3. **Historique 30 jours** : le retirer du mode web sans clé (recommandé), ou prévoir une clé gratuite par
   joueur, ce qui suppose un compte AHledger pour chacun ?
4. **Jukebox** : essayer le flux par le VPS (option A) ?
5. **Séance en jeu** pour valider l'addon sur Forever : quand ? Elle conditionne la 0.5.2 et la 0.6.
6. **Ordre après la 0.5.1** : les actions 1, 2, 5 et 6 du tableau 1.6 tiennent en une petite version de
   fiabilité ; les joindre à la 0.5.2 ou les publier à part ?

## Méthode et limites de l'audit

- Lecture du code, des documents et de l'addon ; aucune compilation, aucun test lancé, aucune mesure nouvelle.
- AHledger : 7 requêtes à l'API publique et une lecture de la page des conditions, le 14/11/2026.
- Non vérifié à l'exécution : répartition exacte des 90 Mio, taille réelle de `client.json` chez les amis,
  comportement du SDK LiveKit à la fermeture, compatibilité des API de l'addon avec Forever, comportement de
  YouTube depuis le VPS.
