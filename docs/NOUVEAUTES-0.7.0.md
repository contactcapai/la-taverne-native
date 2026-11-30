# La Taverne 0.7.0 — partage d’écran et personnages retrouvés

Date : 28 novembre 2026. État : **codée ; voir « Vérifications faites » pour ce qui est éprouvé et ce
qui ne l’est pas.**

Palier de risque : 🔴 Structurant (nouvelle piste vidéo dans le salon, nouvelle autorisation du serveur,
changement de la règle de publication dans la mémoire du groupe).

## Ce qui change

### 1. Partage d’écran dans le salon

- Bouton **Partager mon écran** dans la barre du salon. Une fenêtre propose les écrans puis les fenêtres
  ouvertes, avec deux qualités : **Fluide** (720p, 24 images par seconde, pour un combat) et **Net**
  (1080p, 12 images par seconde, pour lire une interface ou une carte).
- Pendant le partage : mention « ● EN DIRECT — Vous partagez : … » et bouton **Arrêter le partage**.
  Fermer la fenêtre partagée arrête le partage et le dit.
- Chez les compagnons : **rien ne s’ouvre tout seul.** Un badge « ● VOIR L’ÉCRAN » apparaît sur la
  vignette de celui qui partage, et une ligne « X partage son écran » avec **Regarder / Masquer** au-dessus.
  Un clic ouvre la visionneuse ; **Fenêtre séparée** la détache pour un second écran. Quand le partage
  s’arrête, la visionneuse se ferme. (Premier essai réel, 29 novembre : l’ouverture automatique surprenait.)
- Le son accompagne l’image si la case « Partager aussi le son » est cochée (voir plus bas). Le curseur est visible.
- Tant que personne ne regarde, le client demande au serveur de ne pas lui envoyer les images : un
  partage ne coûte du débit qu’à ceux qui le regardent.
- La voix n’emprunte pas le même chemin : les images ne passent pas par la file des messages du salon.

### 2. Personnages et métiers retrouvés sur un autre PC

Défaut corrigé : sur un second PC, après avoir collé sa clé de groupe, l’application ne trouvait aucun
personnage local et **retirait la fiche du serveur**. Les personnages publiés depuis le premier PC
disparaissaient pour tout le groupe.

- Un personnage publié le reste tant qu’il n’est pas retiré **explicitement** (case décochée, bouton
  « Retirer de la mémoire du groupe », ou « Tout retirer du serveur »). L’absence de relevé sur un PC
  n’est plus une raison de le retirer.
- L’application ne publie plus rien avant d’avoir reçu la réponse du serveur : elle sait donc toujours
  ce qu’elle remplace.
- **Mon personnage → Tous mes personnages** affiche « Retrouvés dans la mémoire du groupe » : les
  personnages publiés depuis un autre PC, avec classe, niveau, métiers, rangs et nombre de recettes.
- **Atelier** : leurs recettes apparaissent sous « Personnage (vous · autre PC) · groupe ».
- Même personnage relevé sur deux PC : le relevé le plus récent l’emporte, dans les deux sens.
- L’équipement et les sacs ne sont pas dans la mémoire du groupe : ils restent sur le PC d’origine.

### Serveur

- Le jeton d’admission autorise désormais la source `screen_share` en plus du micro et de la musique.
  **Sans redéploiement du serveur, le partage est refusé** et le client l’explique (« Le serveur du
  groupe n’autorise pas encore le partage d’écran »). Rien d’autre n’est affecté.
- La mémoire du groupe ne change pas côté serveur.

## Ordre de mise en service

1. Redéployer le serveur (copie datée avant). Les clients 0.6.0 ignorent la nouvelle autorisation.
2. Publier le client 0.7.0. Un client 0.6.0 présent dans le salon n’affiche pas le partage et n’en est
   pas gêné : il ne reçoit que de l’audio.

## Fichiers

- Nouveaux : `src/screen.rs`, `src/ui_screen.rs`.
- Modifiés : `server/livekit_client.rs`, `server/api.rs`, `src/group_sync.rs`, `src/ui_addon.rs`,
  `src/addon_view.rs`, `src/network.rs` (essai), `src/main.rs`.

## Limites connues

- Pas de son du PC dans le partage.
- Un seul écran regardé à la fois ; si deux compagnons partagent, « Regarder » choisit lequel.
- Un jeu en plein écran exclusif peut donner une image noire : utiliser le mode fenêtré plein écran.
- Retirer un personnage sur un PC alors qu’il reste coché sur un autre PC allumé : cet autre PC le
  republie. Il faut le décocher là où il est coché.

## Vérifications faites (28 novembre 2026, sur le portable)

- Client : `cargo test --release --bin la-taverne-native` — 202 réussis, 0 échec, 7 ignorés.
- Serveur : `cargo test --release --bin taverne-api` — 27 réussis, 0 échec, 3 ignorés (le test du
  calendrier exige que le dossier `server/runtime/addon-check` existe ; il manque sur un dépôt neuf).
- **Essai réel du partage d’écran** (`network::tests::livekit_loopback_screen_share`, serveur média
  LiveKit 1.13.11 et API d’admission lancés en local) : capture d’un vrai écran, piste vidéo publiée,
  20 images 1280 × 720 reçues en 1,8 s par l’autre participant, arrêt du partage constaté chez lui.
- Non-régression en réel sur le même serveur local : voix, chat et jukebox
  (`livekit_loopback_chat_voice_and_jukebox`), mémoire du groupe (`group_live_local`).
- Mode de capture (35 vues) : visionneuse du partage et cartes « Retrouvés dans la mémoire du groupe »
  affichées avec des données d’exemple.

**Non vérifié.** Le partage d’écran entre deux PC par Internet (débit réel, pare-feu), le partage d’une
fenêtre de WoW en jeu, la fenêtre séparée sur un second écran, et le retour des personnages avec une
vraie clé de groupe contre le serveur en service. Le serveur du groupe n’est pas redéployé et le client
0.7.0 n’est pas publié.

## Ergonomie (ajout du 28 novembre 2026)

- **Atelier → Artisans** : nouvelle section « Mémoire du groupe » listant chaque personnage publié
  (ceux des compagnons, et les vôtres venant d’un autre PC) avec classe, niveau, âge du relevé, et
  pour chaque métier le rang, une jauge et le nombre de recettes relevées.
- Même page : accords corrigés (« 1 métier · 1 recette apprise ») et date lisible (« fiche reçue il y
  a 20 j ») au lieu de l’horodatage brut.
- **Mon personnage**, sans personnage sélectionné : un encadré explique quoi faire et mène à la vue
  d’ensemble, au lieu d’une ligne isolée.

Vérifié par les 202 tests du client (dont le comptage des recettes par métier) et par le mode de
capture avec des données d’exemple.

## Voir qui est là sans entrer (ajout du 28 novembre 2026)

- **Serveur** : nouvelle route `POST /v1/presence`, protégée par le code du groupe. Elle renvoie pour
  chaque salon le nom, la race et la classe des présents, et rien d’autre. Les textes sont bornés et
  nettoyés : un participant peut réécrire ses propres métadonnées.
- **Client** : tant que l’on n’est pas entré, le panneau « Autour du feu » affiche qui est déjà là, et
  une ligne pour l’autre salon. Actualisé toutes les trente secondes ; rien n’est demandé une fois dans
  le salon. Face à un serveur ancien (404), le client reste silencieux et réessaie toutes les trente
  minutes.
- C’est la tranche « Web 0 » du cadrage de la Taverne web (branche `docs/cadrage-taverne-web`) : la
  même route servira à la page.

Vérifié : 204 tests du client, 28 tests du serveur ; essai réel sur les serveurs locaux (salons vides,
mauvais code refusé en 401, deux participants listés avec race et classe) ; capture de l’écran d’accueil
avec des données d’exemple. Non vérifié sur le serveur en service, qui n’est pas redéployé.

## Déploiement du serveur — 29 novembre 2026

Fait depuis le portable, compte `deploy` du serveur de l’association, à la demande de Brice.

- Sauvegarde avant bascule : `backups/avant-0.7.0-20261129T105027Z.tgz` (sources, configuration,
  réglages, état), sur le serveur.
- Seul `server/api.rs` change (les sources du serveur étaient identiques à `main`). Image
  `la-taverne-native-api:native-20261129-r1`, construite sur le serveur ; les 28 tests passent pendant
  la construction, sous Linux.
- Essai de l’image dans un conteneur jetable sans réseau avant bascule : santé, mauvais code refusé sur
  présence, calendrier et groupe.
- Bascule : API et passerelle recréées, bonne santé en quelques secondes. **Le serveur média n’a pas été
  redémarré.**
- Vérifié de l’extérieur : `/ready` et `/health` à 200 ; `/v1/presence` répond 401 à un mauvais code (404
  auparavant) ; calendrier et admission inchangés ; canal de mise à jour inchangé (0.6.0).

**Défaut trouvé et corrigé en service : la mémoire du groupe refusait les vraies fiches.** La passerelle
nginx placée devant l’API limitait toutes les requêtes à 4 Ko, alors que la route du groupe en accepte
512 Ko. Une fiche avec quelques dizaines de recettes était rejetée (413) avant d’atteindre l’API. La
configuration de la passerelle (`deploy/config/nginx.conf`, hors dépôt) a désormais une règle propre à
`/v1/group` : 512 Ko ; les autres routes restent à 4 Ko. Vérifié de l’extérieur : 10 Ko acceptés sur le
groupe, toujours refusés sur le calendrier ; 600 Ko refusés sur le groupe.

Retour arrière : remettre `RELEASE=native-20261114-r1` dans `.env`, restaurer `config/nginx.conf` depuis
la sauvegarde, puis `docker compose up -d --no-deps native-api native-gateway`.

**Non vérifié.** Aucun client 0.7.0 n’a encore partagé son écran ni lu la présence sur le serveur en
service. Le client 0.7.0 n’est pas publié sur le canal de mise à jour.

### Serveur vocal : la vidéo n’était pas autorisée (29 novembre 2026, après essai de Brice)

Premier essai réel du partage d’écran : la piste était publiée sans erreur côté client, mais l’autre
participant ne recevait rien. Journal du serveur média : « no negotiated codecs for track, track will be
ignored ». Sa configuration (`deploy/runtime/livekit.json`, hors dépôt) limitait `room.enabled_codecs` à
`audio/opus`, réglage d’origine d’un serveur purement vocal.

- Ajouté : `video/vp8`, `video/h264`, `video/rtx`. Copie de l’ancienne configuration :
  `backups/livekit.json.avant-video-20261129T123518Z`. Serveur média redémarré (coupure du salon de
  quelques secondes, retour automatique des clients).
- **Leçon :** le serveur d’essai local (`server/livekit-isolated.example.yaml`) n’a pas cette restriction,
  d’où un essai local réussi et un échec en service. Avant de dire « prêt », comparer la configuration
  d’essai à celle du serveur en service.
- **Défaut du client à corriger :** il affiche « EN DIRECT » dès que l’envoi est accepté, même si le
  serveur ignore la piste.

### Panne du salon après redémarrage du serveur vocal (29 novembre 2026) — rétablie

Après le redémarrage du serveur média, plus personne ne pouvait entrer : « Délai de connexion média
dépassé » au bout de 15 s, admission acceptée, aucune erreur dans les journaux. Remettre l’ancienne
configuration n’a rien changé : la cause était le redémarrage, pas l’ajout de la vidéo.

- **Cause probable (cohérente avec les observations, non prouvée par une capture réseau).** Le conteneur
  média est branché sur deux réseaux Docker (`backend`, par où arrive la voix publiée sur l’hôte, et le
  réseau du proxy). Au redémarrage, l’ordre des interfaces s’était inversé (`eth0` = réseau du proxy).
  LiveKit associe son adresse publique (`node_ip`) à la première interface : il annonçait donc la mauvaise.
- **Correctif.** `rtc.ips.includes: ["172.16.2.0/24"]` dans `runtime/livekit.json` : le média n’écoute
  plus que sur le réseau `backend`. Les formats vidéo sont remis dans le même redémarrage.
- **Vérifié.** Essai d’entrée réel (`network::tests::service_join_smoke`, code du groupe lu dans le coffre
  Windows, jamais affiché) : échec avant, « ENTRÉ » en 0,6 s après.
- **Réserve.** Au redémarrage qui a réussi, l’ordre des interfaces était aussi revenu « à l’endroit ». Le
  réglage n’a donc pas encore été éprouvé avec l’ordre inversé. Si le sous-réseau `backend` change (réseau
  Docker recréé), cette ligne est à adapter.
- **Leçon.** « Le média n’est pas touché » était une précaution fondée : tout redémarrage de ce conteneur
  pouvait déclencher la panne. Après un redémarrage du média, lancer `service_join_smoke` avant de conclure.

## Son du partage d’écran (29 novembre 2026, demande de Brice)

- Celui qui partage coche « Partager aussi le son » (coché par défaut). Une fenêtre partagée
  envoie le son de cette application seulement ; un écran entier envoie tout le son du PC,
  sauf celui de La Taverne : les voix des compagnons ne leur reviennent donc pas en écho.
- Celui qui regarde règle ce son dans la visionneuse : bouton « Couper le son » et curseur de
  0 à 150 %. Ce réglage ne touche ni les voix ni le jukebox, et ne vaut que chez lui.
- Le son n’est demandé au serveur que pendant qu’on regarde l’écran, comme l’image.
- Technique : capture Windows par application (`src/screen_audio.rs`, Windows 10 version 2004
  ou plus récent), piste « taverne-ecran-son » à 128 kb/s. Si la capture échoue, l’image part
  seule et un message le dit. Partager la fenêtre de La Taverne n’envoie jamais de son.
- Aucun changement côté serveur : la source audio était déjà autorisée.
- Un client 0.6.0 ignore cette piste (il ne joue que celle de l’hôte du jukebox).
- Vérifié : 205 tests ; essai réel en local, deux sessions, image et son du PC reçus.
  Non vérifié : l’écoute à l’oreille et le décalage entre l’image et le son.
- Limite pour l’essai à deux fenêtres sur le même PC : partager un écran entier capte aussi
  le son de l’autre fenêtre de La Taverne (boucle). Partager une fenêtre pour cet essai.

## Addon 0.5.4 : le relevé de déconnexion n'efface plus rien (30 novembre 2026)

Constat et cause : [CORRECTIF-RELEVE-DECONNEXION.md](CORRECTIF-RELEVE-DECONNEXION.md). À la déconnexion,
le jeu répond vide pour l'équipement, les sacs et les métiers, et le relevé reconstruit de zéro écrasait le
bon relevé fait en jeu (17 / 46 / 5 devenus 0 / 0 / 0).

- **Fusion champ par champ** avec le relevé précédent du même personnage, y compris d'une session de jeu à
  l'autre (l'addon relit sa propre chaîne `LaTaverneExport`). Une section vide ne remplace jamais une
  section remplie ; un avertissement « Sacs vide à ce relevé : dernier relevé conservé. » (idem équipement,
  métiers) le signale dans la fiche.
- **Date par section** : nouveau champ `fieldCapturedAt` (`equipment`, `bags`, `professions`, `recipes`,
  `prices`). L'application l'ignore pour l'instant ; elle lit toujours `capturedAt`.
- **Prix** fusionnés par marché et par objet, l'observation la plus récente gagne ; 400 au plus, les plus
  récents gardés.
- **Recettes** conservées tant qu'une nouvelle lecture de la fenêtre de métier ne les remplace pas (par
  identifiant) ; 500 au plus.
- **Métiers sur Classic 1.15** : si `GetProfessions` ne donne rien, repli sur `GetNumSkillLines` /
  `GetSkillLineInfo` (lignes « abandonnables », non localisées). À vérifier en jeu.
- Pas d'avertissement quand recettes ou prix manquent : c'est le cas normal d'une session sans fenêtre de
  métier ni hôtel des ventes.
- Tests : `addon/tests/smoke.lua` (relevé complet puis déconnexion API vides → 17 / 46 / 5 gardés, y compris
  après rechargement ; union des prix ; recettes gardées puis relues ; autre personnage ignoré ; chaîne
  corrompue ignorée ; repli Classic).
- Vérifié le 30 novembre 2026 sur le PC principal (Lua 5.4.5 installé par winget) : les cinq fichiers de
  `addon/tests` passent (`interface.lua` avec `-e "math.atan2=math.atan"`, absent de Lua 5.4) ; snapshots
  régénérés ; `cargo test --bin la-taverne-native addon` : 23 tests OK. Pas encore essayé en jeu.
