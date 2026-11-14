# La Taverne 0.6.0 — la mémoire du groupe

Date : 14 novembre 2026. État : **publiée sur le canal de mise à jour et serveur redéployé le 14 novembre
2026, à la demande de Brice** (voir « Publication et déploiement » plus bas). Les 0.5.3 et 0.5.4, jamais
publiées séparément, sont
contenues dans cette version ([NOUVEAUTES-0.5.3.md](NOUVEAUTES-0.5.3.md),
[NOUVEAUTES-0.5.4.md](NOUVEAUTES-0.5.4.md)). Cadrage : [CADRAGE-0.6.md](CADRAGE-0.6.md).

Palier de risque : 🔴 Structurant (donnée durable sur le serveur, nouveau contrat client-serveur).

## Ce qui change

1. **Publier un personnage au groupe.** Dans la fiche d'un personnage relevé par l'addon, une case « Publier
   ce personnage dans la mémoire du groupe ». Décochée par défaut, distincte du partage en direct dans le
   salon. Huit personnages au plus.
2. **Ce qui est publié** : identité (nom, royaume, niveau, race, classe, faction), métiers et rangs, recettes
   relevées (identifiant, nom, métier, objet produit, date). **Jamais** les sacs, l'équipement, la guilde, les
   prix ni les chemins de fichiers. Un test le vérifie sur la donnée réellement envoyée.
3. **Atelier : les recettes des amis.** Les recettes publiées par les autres membres apparaissent dans le
   catalogue avec leur propriétaire, sous la forme « Personnage (Joueur) · groupe », y compris quand l'ami est
   hors ligne. Elles sont filtrables par artisan et par métier. La liste des composants n'est pas publiée :
   ces entrées disent qui peut fabriquer, pas combien cela coûte.
4. **Réglages → Mémoire du groupe** : nombre de membres et de personnages publiés, état de la
   synchronisation, bouton « Tout retirer du serveur » (avec confirmation ; il décoche aussi tous les
   personnages).
5. **Clé de groupe.** « Copier ma clé de groupe » et un champ pour coller une clé venant d'un autre PC. C'est
   elle qui prouve que les inscriptions au calendrier et la fiche publiée sont les vôtres. L'ancienne clé est
   conservée dans le dossier de données sous un nom daté.
6. **Synchronisation discrète.** La fiche est publiée quand elle change, au plus une fois toutes les 70 s ;
   le groupe est relu toutes les cinq minutes et le serveur répond « inchangé » quand rien n'a bougé. Une
   copie locale (`group-cache.json`) permet d'afficher les recettes des amis dès le démarrage.

### Installation de l'addon (correctif du 14 novembre 2026, après signalement)

Constat sur le PC de Brice : l'addon installé dans WoW était encore la 0.3.0 du 12 novembre (quatre fichiers,
sans `Economy.lua`), alors que l'application embarquait la 0.4.0 puis la 0.5.3. Deux causes :
l'application se met à jour seule mais **pas l'addon** du dossier du jeu ; et l'installation est refusée tant
que WoW tourne, avec un simple message sous le bouton, d'où l'impression que « rien ne se passe ».

- **Mise à jour différée.** Si WoW est ouvert au moment du clic, la demande est gardée et l'addon est
  installé tout seul dès que le jeu est fermé (vérification toutes les cinq secondes). Le message le dit, et
  la demande peut être annulée. La règle « jamais pendant que le jeu tourne » est conservée.
- **Bandeau « Addon WoW »** en haut de la fenêtre quand la version installée dans le jeu est plus ancienne
  que celle de l'application, avec un bouton « Mettre à jour l'addon » et l'état de l'installation.
- **Versions affichées** près du bouton d'installation : version installée dans WoW et version de
  l'application.
- Le message de réussite indique la version installée et rappelle de relancer WoW.

Vérifié en lecture seule sur le dossier réel : « addon installé 0.3.0, inclus 0.5.3, à mettre à jour, jeu
ouvert ». L'installation elle-même n'a pas été lancée sur ce dossier.

### Serveur

7. Nouvelle route `POST /v1/group` (actions `publish`, `list`, `forget`), authentifiée comme le calendrier.
   Fichier `…​.group.json` à côté de celui du calendrier, écrit de façon atomique sous verrou.
8. Bornes : 30 membres, 8 personnages par membre, 500 recettes par personnage, 480 Ko par membre, 16 Mo en
   tout, une publication par minute et par membre, retrait après 90 jours sans mise à jour.
9. La route du groupe accepte des requêtes jusqu'à 512 Ko ; toutes les autres restent à 4 096 octets.
10. Un fichier de groupe illisible au démarrage est mis de côté sous un nom daté et le serveur démarre avec
    un groupe vide : le vocal ne dépend pas de ce fichier.

## Écarts par rapport au cadrage

- **Tailles.** Les tests ont montré qu'une fiche complète (8 personnages, 500 recettes chacun) pèse environ
  380 Ko, et non moins de 200 Ko : limites relevées à 480 Ko par membre, 512 Ko par requête, 16 Mo en tout.
  En usage réaliste (dix amis, trois personnages, 150 recettes), le fichier pèse autour de 450 Ko.
- **L'or** n'est pas publié du tout : l'addon ne le relève pas encore. La case dédiée viendra avec la 0.6.1.
- **Équipement et quêtes de donjon** ne sont pas dans la fiche publiée de cette tranche ; ils restent
  partagés en direct dans le salon comme avant.

## Ordre de mise en service

1. Publier le client 0.6.0 : face à un serveur ancien, il affiche « Le serveur doit être mis à jour pour
   activer la mémoire du groupe » et réessaie toutes les trente minutes. Rien d'autre n'est affecté.
2. Redéployer le serveur (copie datée avant). Les clients plus anciens ignorent la nouvelle route.

## Fichiers modifiés (en plus de ceux des 0.5.3 et 0.5.4)

- `src/group.rs` (nouveau, partagé par le client et le serveur), `src/group_sync.rs` (nouveau).
- `server/api.rs`, `src/bin/taverne-api.rs`.
- `src/ui_addon.rs`, `src/addon_view.rs`, `src/ui_calendar.rs`, `src/workshop.rs`, `src/workshop_cache.rs`,
  `src/main.rs`.

## Vérifications faites

- Client : `cargo test --bin la-taverne-native` — 198 réussis, 0 échec, 6 ignorés.
- Serveur : `cargo test --bin taverne-api` — 27 réussis, 0 échec, 3 ignorés.
- **Essai de bout en bout sur le serveur** (test `group_route_end_to_end_with_its_own_body_limit`, vrai port
  local) : mauvais code refusé ; fiche de plus de 100 Ko acceptée ; deux publications simultanées de deux
  membres ; réponse « inchangé » ; publication trop rapprochée, fiche invalide et requête trop grosse
  refusées ; les autres routes toujours limitées à 4 096 octets ; oubli ; fichier sur disque conforme.
- **Essai réel client contre binaire serveur** (`group_live_local`, serveur lancé en local sur le port
  18791) : publication, lecture par un ami, « inchangé », refus de republication, mauvais code, oubli.
- Règles : un membre ne modifie ni n'efface la fiche d'un autre ; bornes ; plafond de 30 membres ; expiration
  à 90 jours ; un refus ne change rien ; fichier illisible mis de côté.
- Client : projection sans donnée privée ; personnage importé deux fois compté une fois et resté principal
  (défaut trouvé par le test, corrigé) ; recettes du groupe dans le catalogue de l'Atelier.

## Publication et déploiement du 14 novembre 2026

**Client, canal de mise à jour.**

- `la-taverne-native-0.6.0.exe` : 224 223 232 octets, SHA-256 `2ab6393e…2b07d4`. Non signé Authenticode
  (comme les versions précédentes publiées depuis ce poste).
- Contrôles avant envoi : clé publique et adresse du canal présentes une fois chacune dans l'EXE ; version
  0.6.0 dans l'EXE ; archive valide (1 413 fichiers) contenant ce même EXE et l'addon 0.5.3.
- Envoi sous noms provisoires, empreintes vérifiées sur le serveur, manifeste remplacé en dernier. Manifeste
  précédent conservé (`backups/native.json.0.5.2`). Les versions antérieures restent en ligne.
- Vérifié de l'extérieur : le manifeste annonce 0.6.0, sa signature est valide avec la clé publique des
  clients, l'EXE retéléchargé a la bonne empreinte.

**Serveur.**

- Image `la-taverne-native-api:native-20261114-r1`, construite sur le serveur depuis les sources de ce dépôt
  (`server/api.rs`, `server/announce.rs`, `src/group.rs`, `src/adventures.rs`, `src/protocol.rs`,
  `src/bin/taverne-api.rs`). Les 27 tests passent pendant la construction, sous Linux.
- Avant bascule : sauvegarde `backups/avant-groupe-20261114T164858Z.tgz` (sources, configuration, état) ;
  essai de la nouvelle image dans un conteneur jetable sans réseau (santé, mauvais code refusé, publication
  et lecture du groupe, calendrier).
- Bascule : API recréée, passerelle recréée, bonne santé en quelques secondes. Le serveur média n'a pas été
  touché ; les quatre places réservées dans le salon ont été conservées.
- Vérifié de l'extérieur : `/ready` et `/health` à 200 ; `/v1/group` répond 401 à un mauvais code (404
  auparavant) ; `/v1/calendar` inchangé.
- Annonces Discord : inactives, aucun webhook n'est renseigné.
- Retour arrière (dix secondes, sans toucher au vocal) : remettre `RELEASE=native-20261112-r1` dans `.env`,
  puis recréer `native-api` et `native-gateway`. L'ancienne API ignore le fichier du groupe.

**Non vérifié.** Aucun client réel n'a encore publié de fiche sur le serveur en service, et la mise à jour
automatique 0.5.2 → 0.6.0 n'a pas été observée sur un poste.

## Construction du 14 novembre 2026

- Construction finale : voir la publication ci-dessus. Une construction intermédiaire
  (`0b7190d3…d0f868`), antérieure au correctif d'installation de l'addon, a servi au mode de capture.
- Mode de capture (35 vues, dossier de données vide) sur la construction précédant la dernière retouche
  d'étiquette : aucune régression visible, l'Atelier s'affiche normalement. Les recettes d'amis n'y figurent
  pas, le mode de capture restant hors ligne.

## Limites connues

- **Un test ancien est instable** : `ui_craft::tests::loopback_batch_skips_missing_character_and_keeps_next_profile`
  échoue de temps en temps quand toute la suite tourne en parallèle (délai de lecture d'une seconde sur un
  faux serveur local). Il passe seul et sans mes changements ; il est à durcir, à part.
- **Lecture** : toute personne ayant le code du groupe lit les fiches publiées.
- **Recette à l'écran** : la case de publication et la section « Mémoire du groupe » n'ont pas été vues en
  usage réel, seulement par le mode de capture.

## À essayer

1. Cocher « Publier » sur un personnage dont une fenêtre de métier a été ouverte en jeu, puis vérifier dans
   Réglages → Mémoire du groupe (après redéploiement du serveur).
2. Depuis un second PC ou avec un ami : voir les recettes dans l'Atelier, l'autre étant hors ligne.
3. « Tout retirer du serveur », puis vérifier que l'ami ne voit plus rien au bout de cinq minutes.
4. Copier la clé de groupe, la coller sur un autre PC, vérifier que la fiche reste modifiable.

## Pièges consultés (référence maison)

Ceux du cadrage, avec ce qu'ils ont donné : `plafond-plateforme-silencieux.md` (la limite de taille est
éprouvée sur un vrai port, et le test a corrigé mes bornes) ; `concurrence-lock.md` (deux publications
concurrentes) ; `filet-non-eprouve.md` (fichier illisible mis de côté, testé) ; `integration-tierce.md`
(essai réel client-serveur avant tout déploiement) ; `arret-processus-global.md` — **manqué une fois** : j'ai
arrêté le serveur d'essai par son nom de processus au lieu de son identifiant. Un seul processus portait ce
nom, sans conséquence, mais c'est exactement le geste à ne pas refaire.
