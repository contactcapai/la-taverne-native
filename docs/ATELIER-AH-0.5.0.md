# Atelier et hôtel des ventes — 0.5.0

L’Atelier utilise l’espace principal de La Taverne, avec un menu à gauche et les
commandes vocales accessibles en bas. Le bouton « Retour au salon » et Échap
ramènent à la conversation. L’interface est native, en Rust et egui.

## Parcours

- **Artisanat** : catalogue des recettes relevées ou apprises, recherche par nom,
  métier, artisan et composant connu, favoris et fiche détaillée à droite.
- **Marché AH** : objets, derniers prix, historique et relevés. Les observations
  locales et le marché web restent deux sources distinctes.
- **Mes courses** : plusieurs fabrications, composants regroupés avant de
  soustraire les sacs, budget connu et prix manquants visibles.
- **Favoris** : accès aux recettes habituelles et aux objets suivis.
- **Données** : origine des informations, relevés des personnages et chargement
  volontaire des métiers des compagnons.

Les anciennes données `atelier.json` sont reprises. Un fichier illisible est
conservé : il n’est pas remplacé silencieusement par un panier vide.

## Prix et stocks

Les prix sont calculés en cuivre entier ; les totaux distinguent la valeur des
matières utilisées du montant des achats manquants. Les sacs d’un même
personnage ne sont comptés qu’une fois. Sans relevé exploitable, le stock reste
inconnu. Banque et courrier ne sont pas inclus dans le relevé des sacs.

La valeur d’une recette ne prouve ni sa rentabilité ni une vente réalisable.
La quantité proposée à l’AH, lorsqu’une source la fournit, n’est pas une quantité
vendue. Une absence de prix ne devient pas un prix nul et une interruption de
collecte ne devient pas un historique inventé.

Les observations de l’addon et les saisies manuelles alimentent désormais un
historique local, y compris lorsque l’Atelier est fermé. L’ancien cache fournit
uniquement ses dernières observations datées : il ne permet pas de reconstituer
des semaines de cours passés.

## Source web

> Mise à jour 0.5.1 : la durée de cache, l’actualisation automatique et la
> mémorisation du marché ont changé. Voir
> [CORRECTIF-AHLEDGER-0.5.1.md](CORRECTIF-AHLEDGER-0.5.1.md).

Le connecteur AHledger utilise les marchés proposés par le fournisseur. Le choix
du marché est explicite ; aucun rapprochement automatique avec un texte local
« royaume / faction » n’est effectué. Le client ne transmet pas les sacs ni les
chemins des sauvegardes WoW au fournisseur.

Les réponses web restent en mémoire pendant leur durée de cache autorisée.
Elles ne sont jamais ajoutées à l’historique local permanent. L’attribution du
fournisseur reste affichée. Une erreur réseau ou un accès refusé laisse une
explication visible, sans remplacer les cours manquants par des exemples.

Les essais HTTPS depuis l’environnement de développement du 13 novembre 2026
ont échoué sur la résolution DNS d’`api.ahledger.com`. Les parseurs et les règles
de cache sont vérifiés sur des réponses synthétiques conformes à la
documentation ; cela ne constitue pas une validation du service en direct.
Une connexion réelle reste à vérifier depuis le PC d’utilisation.

La documentation AHledger annonce, à compter du 10 décembre 2026, sept jours
d’historique sans clé et trente avec une clé gratuite. Cette version ne configure
pas de compte ni de clé fournisseur. Une période refusée est signalée.

Les routes d’enchères Blizzard Forever identifiées pendant la recherche restent
une piste pour un connecteur serveur ultérieur. La correspondance entre les
maisons d’enchères doit être validée avant de rapprocher les sources.

## Mémoire et stockage

Les listes utilisent des lignes virtualisées. Catalogue, recherche et
valorisation sont réutilisés tant que leurs données n’ont pas changé ; les
révisions des relevés et des définitions invalident les caches. Les changements
de présence vocale ne déclenchent pas une reconstruction du catalogue.

Le réseau et l’historique s’exécutent sur des workers avec des files bornées.
L’historique local utilise un fichier JSON atomique, limité à trente jours,
100 000 observations et 20 Mio. Ce premier stockage borné évite d’ajouter une
dépendance non disponible dans l’environnement de construction ; une base
indexée sur disque pourra remplacer ce format si les volumes réels le demandent.
Ces limites ne constituent pas une promesse de consommation RAM précise.

## Références de la recherche

- [AHledger — API, marchés, cache et attribution](https://ahledger.com/developers)
- [Blizzard — retours de développeurs sur les routes Forever](https://us.forums.blizzard.com/en/blizzard/t/wow-forever-api-what-works-so-far-plus-a-ts-client/60334)
- [TradeSkillMaster — données publiques documentées](https://tradeskillmaster.com/public-data)
- [egui 0.33.3 — listes virtualisées](https://docs.rs/egui/0.33.3/egui/containers/scroll_area/struct.ScrollArea.html)
