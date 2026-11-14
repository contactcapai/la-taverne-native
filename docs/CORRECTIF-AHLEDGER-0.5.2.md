# AHledger — préparation de la 0.5.2

Date : 14 novembre 2026. État : **code modifié dans l'arbre de travail, version passée à 0.5.2 dans
`Cargo.toml` et `Cargo.lock`, construit et publié sur le canal de mise à jour le 14 novembre 2026
(EXE `8c5c931c…bcea8b`, 228 185 088 octets). Rien de commité.**
Fait suite à [CORRECTIF-AHLEDGER-0.5.1.md](CORRECTIF-AHLEDGER-0.5.1.md), publiée et validée à l'écran
le même jour.

## Ce qui change

1. **Noms des objets dans la liste « AHledger · web ».** Le tableau des prix d'AHledger ne contient que des
   numéros : en 0.5.1, tout objet inconnu de l'addon s'affichait « Objet #10002 ». La 0.5.2 demande les noms
   des objets visibles à l'écran (et d'une petite marge autour) par `/v1/tooltip/{marché}?items=…`, par lots
   de 100 au plus.
2. **Recherche par nom.** Un objet dont le nom est chargé devient trouvable par la recherche. Un objet jamais
   affiché dans la session reste trouvable par son numéro seulement.
3. **Heure locale.** Les dates de l'hôtel des ventes et l'axe des graphiques passent de l'UTC à l'heure du PC.

## Règles suivies

- Un nom venant de l'addon du joueur (souvent en français) reste prioritaire ; il n'est jamais demandé.
- Les noms d'AHledger sont en anglais : le fournisseur ne les propose pas en français.
- Les noms restent en mémoire pendant la durée de cache de leur réponse (`max-age=300` observé), puis sont
  retirés ; ils sont redemandés si l'objet est encore à l'écran. Rien n'est écrit sur disque.
- En mode web, la liste est triée par numéro d'objet. Un nom qui arrive ne déplace donc aucune ligne, ce qui
  évite que le chargement se propage de lui-même à toute la liste.
- Un objet déjà demandé n'est pas redemandé pendant la session, même si le fournisseur n'a pas de nom.
- Après un échec, les noms attendent une minute. Ils passent après le tableau des prix et l'historique de
  l'objet ouvert, sans message de chargement.

Charge pour le fournisseur : une requête par arrêt de défilement, espacée d'au moins 2 s comme toutes les
autres. Parcourir toute la liste (environ 6 000 objets) coûterait une soixantaine de requêtes sur plus de
deux minutes, sous la limite de 30 par minute annoncée pour le 10 décembre 2026.

## Fichiers modifiés

- `src/market_web.rs` : requête et lecture des noms (`Request::Names`, `parse_names`), essai réel étendu.
- `src/market.rs` : noms en mémoire avec expiration, repérage des lignes visibles, tri par numéro en mode
  web, dates en heure locale.
- `README.md`, `Cargo.toml`, `Cargo.lock`.

## Vérifications faites

- `cargo test --bin la-taverne-native` : 174 réussis, 0 échec, 5 ignorés.
- Nouveaux tests : lecture des noms (marché différent refusé, objets non demandés ignorés), remplissage des
  lignes sans déplacement, priorité au nom de l'addon, recherche par nom, non-répétition des demandes,
  retrait après expiration.
- Essai réel (5 requêtes) : `cargo test --bin la-taverne-native ahledger_live -- --ignored --nocapture`
  → 32 marchés, 5 978 objets, 121 points d'historique, noms reçus (« Bent Staff », « Worn Mace », « Worn Axe »).

## Ce qui reste à faire

1. Recette à l'écran : les « Objet #… » visibles deviennent des noms en une à deux secondes ; la liste ne
   saute pas ; la recherche trouve un nom chargé ; les heures correspondent à la montre.
2. Commit des versions 0.5.1 et 0.5.2 : le dépôt public est encore en 0.5.0.
