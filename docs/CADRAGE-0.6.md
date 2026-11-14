# Cadrage de la 0.6 — la mémoire partagée du groupe

Date : 14 novembre 2026. État : **tranche 0.6.0 codée et testée, non déployée** — voir
[NOUVEAUTES-0.6.0.md](NOUVEAUTES-0.6.0.md). Les tranches suivantes restent des propositions. Fait suite à la feuille de route de
[AUDIT-COMPAGNON-2026-11-14.md](AUDIT-COMPAGNON-2026-11-14.md) (section 2.5) et aux constats sur Forever
(section 2.6).

Palier de risque : 🔴 Structurant. La version crée une donnée durable sur le serveur, change le contrat entre
client et serveur, et publie des informations de personnages hors du salon vocal.

## Le besoin

Aujourd'hui, un ami n'est visible que s'il est dans le salon vocal en même temps que toi : sa fiche voyage
dans le canal du salon et le serveur ne garde rien ([shared_adventures.rs](../src/shared_adventures.rs),
22 Ko par joueur). Ses recettes relevées par l'addon ne sont pas partagées du tout.

La 0.6 donne au groupe une mémoire : « qui peut fabriquer X », « où en est chacun », « quelles quêtes avons-nous
en commun », y compris quand l'ami est hors ligne. C'est le trou que les addons de guilde (Guildhall, Guildon,
GuildCrafters) ne couvrent pas : ils ne partagent qu'entre membres d'une même guilde connectés en jeu.

## Principes

1. **Rien n'est publié sans geste du joueur.** Publication par personnage, désactivée par défaut, distincte du
   partage en direct dans le salon. Un bouton « Tout retirer du serveur » efface sa fiche.
2. **Projection, jamais le relevé complet.** Comme aujourd'hui : pas de sacs, pas de chemins, pas de nom de
   compte. L'or n'est publié que si une case dédiée est cochée.
3. **Chaque joueur n'écrit que sa propre fiche.** Il n'y a donc pas de conflit d'écriture entre amis, et pas
   de révision optimiste à gérer pour les fiches.
4. **Le serveur reprend le modèle du calendrier** : un verrou, une validation bornée, une écriture atomique,
   un fichier JSON à côté de `calendar.json`.
5. **Les sources sont nommées.** Chaque bloc publié garde sa source et sa date de relevé.
6. **Le client d'abord, le serveur ensuite.** Un client qui tolère le nouveau contrat est publié avant que le
   serveur ne l'exige, pour ne casser personne pendant la transition.

## Modèle de données sur le serveur

Fichier `group.json`, à côté de `calendar.json`.

| Élément | Contenu | Bornes |
|---|---|---|
| Membre | identifiant (empreinte du jeton de calendrier), nom affiché, date de dernière publication, révision | 30 membres au plus |
| Personnage publié | la projection actuelle (identité, niveau, classe, métiers, quêtes de donjon), plus les blocs ci-dessous | 8 par membre |
| Recettes | identifiant, nom, métier, objet produit, date de relevé | 500 par personnage |
| Progression (tranche 2) | expérience, zone, quêtes du journal (identifiant, nom, avancement), verrous d'instance | 25 quêtes, 20 verrous |
| Or (facultatif) | montant | case dédiée |
| Demande de fabrication (tranche 3) | objet, demandeur, artisan visé ou « n'importe qui », état, note | 100 ouvertes |

Bornes globales : 480 Ko par membre, 16 Mo pour le fichier (valeurs relevées après mesure : une fiche
complète pèse environ 380 Ko, pas 200 Ko comme estimé d'abord). Une fiche non mise à jour depuis 90 jours est
retirée.

## Contrat avec le client

Une route `POST /v1/group`, authentifiée comme le calendrier (code du groupe et jeton personnel).

| Action | Effet |
|---|---|
| `publish` | Remplace ma fiche. Au plus une fois par minute et par membre. |
| `list` | Renvoie les fiches du groupe. Avec la révision déjà connue du client, la réponse est « inchangé » et ne pèse presque rien. |
| `forget` | Efface ma fiche et mes demandes. |
| `request_*` (tranche 3) | Créer, accepter, terminer ou annuler une demande de fabrication. |

Deux contraintes du serveur actuel à traiter explicitement :

- **Taille des requêtes** : le serveur refuse aujourd'hui tout corps de plus de 4 096 octets
  ([api.rs:422](../server/api.rs:422)). La route du groupe a sa propre limite (512 Ko), les autres restent
  à 4 096.
- **Débit** : toutes les requêtes authentifiées partagent un plafond de 60 par minute pour l'ensemble du
  groupe ([api.rs:123](../server/api.rs:123)). Avec dix clients, le calendrier de la 0.5.4 en consomme déjà
  dix. Le client de la 0.6 interrogera le groupe toutes les cinq minutes, pas plus, et à l'ouverture de
  l'Atelier ou des Compagnons.

## Découpage en tranches

Chaque tranche est publiable seule. L'ordre proposé met en tête ce qui ne dépend pas de la séance en jeu.

| Tranche | Contenu | Dépend de | Effort |
|---|---|---|---|
| **0.6.0** | Mémoire du groupe sur le serveur (`publish`, `list`, `forget`) ; publication des personnages et de leurs recettes ; Atelier → Artisans : « qui peut fabriquer X », ami hors ligne compris, avec source et âge | Redéploiement du serveur | M à L |
| **0.6.1** | Quêtes et leveling du groupe : journal de quêtes, expérience, zone lus par l'addon ; vues « quêtes en commun » et « écart de niveaux » ; relevé enrichi (durabilité, verrous) | **Résultat de `/taverne diag`** | M |
| **0.6.2** | Demandes de fabrication partagées, avec annonce Discord facultative | 0.6.0 | M |
| **0.6.3** | Calendrier étendu (5, 10, 20, 40 places, rôle Flexible, remplaçants, « peut-être », modification) et préparation de sortie | 0.6.1 pour la préparation | M |
| **0.6.4** | Marges de fabrication AHledger et prix en jeu par `AHledgerAPI` | Conditions AHledger | M |

La 0.6.0 peut se coder sans attendre tes essais : les recettes sont déjà relevées par l'addon actuel quand tu
ouvres une fenêtre de métier. La 0.6.1 attend le diagnostic, qui dira quelles API de quêtes existent vraiment.

## Points de vigilance

- **Identité.** L'identité d'un membre est aujourd'hui un fichier local (`calendar-identity.txt`). Une
  réinstallation la perd : le joueur ne pourrait plus modifier ni effacer son ancienne fiche, qui resterait
  jusqu'à l'expiration des 90 jours. Proposition : un bouton « Copier ma clé de groupe » et un champ pour la
  recoller sur un autre PC. Sans compte ni mot de passe.
- **Lecture.** Toute personne qui a le code du groupe lit toutes les fiches publiées, comme pour le
  calendrier. Il n'y a pas de cloisonnement entre amis.
- **Calendrier étendu et anciens clients.** Un client antérieur rejette tout le calendrier s'il contient une
  sortie de plus de cinq inscrits. La 0.6.3 exige donc que tous aient mis à jour avant la première sortie de
  raid ; le serveur refusera de créer une sortie étendue tant que ce n'est pas activé par un réglage.
- **Addon.** La limite de 500 recettes par relevé existe déjà ; un personnage à plusieurs métiers hauts peut
  l'atteindre. À mesurer sur un relevé réel avant de figer les bornes.
- **Déploiement du serveur.** Chaque tranche qui touche le serveur se déploie sur le VPS, avec copie datée
  avant. Je ne le fais pas sans ton accord.

## Vérifications prévues pour la 0.6.0

- Tests du serveur : publication, liste, oubli ; bornes dépassées refusées ; deux publications concurrentes
  de deux membres ; un membre ne peut ni modifier ni effacer la fiche d'un autre ; expiration à 90 jours ;
  fichier illisible au démarrage mis de côté et non écrasé.
- Tests du client : projection (aucun sac, aucun chemin, or absent sans la case) ; fusion des artisans locaux,
  en direct et du groupe sans doublon ; réponse « inchangé » ; serveur ancien qui répond 404.
- Un essai réel de bout en bout contre un serveur local (`server/Start-Local.ps1`), avant tout déploiement.
- Recette à deux, après déploiement : l'un publie, l'autre le voit hors ligne dans Artisans.

## Pièges consultés (référence maison)

- `plafond-plateforme-silencieux.md` — la limite de 4 096 octets du serveur ferait échouer la publication
  sans erreur lisible côté client : limite propre à la route et message explicite.
- `concurrence-lock.md` — un verrou par fichier et un test à deux écritures concurrentes, comme le calendrier.
- `integration-tierce.md` — la tranche 0.6.1 ne se conçoit pas avant le diagnostic réel de Forever.
- `filet-non-eprouve.md` — le cas « fichier du groupe illisible au démarrage » est testé, pas supposé.
- `dette-differee-sans-porte.md` — la récupération d'identité est traitée dans la 0.6.0, pas renvoyée à plus
  tard, puisque c'est elle qui rend l'effacement possible.

## Décisions attendues

1. **Périmètre de lecture** : toute personne ayant le code du groupe lit les fiches publiées (recommandé,
   comme le calendrier) ?
2. **Publication** : désactivée par défaut, par personnage, or sur case séparée (recommandé) ?
3. **Durée de conservation** : 90 jours sans mise à jour, puis retrait ?
4. **Identité** : ajouter « Copier ma clé de groupe » dans la 0.6.0 (recommandé) ?
5. **Ordre des tranches** : celui du tableau, ou le calendrier étendu aux raids avant les demandes de
   fabrication ?
6. **Feu vert pour coder la 0.6.0** (client et serveur, sans déploiement) ?
