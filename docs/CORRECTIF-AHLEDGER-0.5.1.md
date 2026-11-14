# Correctif AHledger — préparation de la 0.5.1

Date : 14 novembre 2026. État : **code modifié dans l'arbre de travail, version passée à 0.5.1 dans `Cargo.toml` et
`Cargo.lock`, construit et **publié sur le canal de mise à jour le 14 novembre 2026** (EXE
`5e7de9a5…71bd27`, 228 098 048 octets). Non commité dans git.** Diagnostic et conditions du fournisseur :
[AUDIT-COMPAGNON-2026-11-14.md](AUDIT-COMPAGNON-2026-11-14.md), section 3.

## Problème

En 0.5.0, la vue « AHledger · web » de l'Atelier se vidait quelques secondes après chaque chargement et
l'historique d'un objet échouait presque toujours. La durée de cache était calculée par `max-age − Age`, alors
que le CDN d'AHledger sert des réponses dont l'`Age` atteint ou dépasse `max-age`.

## Ce qui change

| Sujet | 0.5.0 | 0.5.1 |
|---|---|---|
| Durée de cache | `max-age − Age`, rejet si nulle | `max-age − Age` avec un plancher de 60 s, jamais plus que `max-age`, plafond d'une heure |
| Tableau des prix | retéléchargé en entier (251 Ko) | revalidé par `ETag` ; une réponse `304` prolonge le tableau affiché |
| Expiration | tout est effacé | vue ouverte : les prix restent affichés et sont redemandés ; vue fermée : effacés |
| Chargement | deux boutons à cliquer, dans l'ordre | automatique à l'ouverture de la vue |
| Marché choisi | perdu à chaque lancement | mémorisé dans `atelier.json` (`web_market`, `web_mode`) |
| Demande pendant un chargement | ignorée sans message | mise en attente ; la dernière demande est servie |
| Historique web | 7 ou 30 jours | 7 jours (30 jours exigera une clé à partir du 10 décembre 2026) |
| Crédit | « Prix fournis par AHledger » | « Prices from AHledger », formule demandée par le fournisseur |

Une ligne d'état indique : « Connecté à AHledger · marché · relevé du … · vérifié il y a N s ».
Le champ `notice` des réponses du fournisseur est affiché sous le graphique.

## Garde-fous conservés ou ajoutés

- Aucune réponse du fournisseur n'est écrite sur disque. Seul l'identifiant du marché choisi est mémorisé.
- Le marché web ne se déduit jamais du royaume local : on rappelle le dernier choix explicite, et seulement
  s'il figure encore dans la liste du fournisseur.
- Un prix expiré ne reste à l'écran que pendant que son actualisation est en cours : 120 s au plus.
- Après deux actualisations échouées, plus aucune requête automatique ; les prix sont retirés et un clic
  sur « Actualiser les prix » relance.
- L'actualisation automatique s'arrête après 10 minutes sans action dans la fenêtre, et dès que la vue
  n'est plus affichée. Aucune requête en arrière-plan quand l'Atelier est fermé.
- Les délais `Retry-After` (429, 503) et l'espacement de 2 s entre requêtes sont inchangés.
- `no-store` et `no-cache` restent refusés ; `s-maxage` reste ignoré.

Charge pour le fournisseur, vue ouverte : une requête conditionnelle par minute pour le tableau (réponse
`304` tant qu'aucun nouveau scan n'est publié), la liste des marchés toutes les 5 minutes environ, et
l'historique de l'objet affiché une fois par minute. C'est très en dessous de 30 requêtes par minute.

## Fichiers modifiés

- `src/market_web.rs` : durée de cache, `ETag` et `304`, champ `notice`, `Cached` (date de vérification,
  renouvellement), essai réel.
- `src/market.rs` : expiration, file d'attente, actualisation automatique, ligne d'état, 7 jours en mode web.
- `src/workshop.rs`, `src/workshop_ui.rs` : mémorisation du marché web (schéma additif, sans migration).
- `docs/ATELIER-AH-0.5.0.md` : renvoi vers cette note.

## Vérifications faites

- `cargo test --bin la-taverne-native` : 172 réussis, 0 échec, 5 ignorés.
- Nouveaux tests : durée de cache sur les en-têtes réellement observés, validateur `ETag`, champ `notice`,
  tableau expiré conservé puis retiré (délai dépassé, échecs répétés, vue fermée, fenêtre inactive),
  réponse `304`, file d'attente, marché mémorisé mal formé, ancien `atelier.json`.
- **Essai réel** contre `api.ahledger.com` (4 requêtes), absent de la 0.5.0 :
  `cargo test --bin la-taverne-native ahledger_live -- --ignored --nocapture` → 32 marchés, 5 898 objets,
  120 points d'historique, durée de cache d'au moins 30 s sur chaque réponse.

## Ce qui reste à faire

1. **Recette dans l'application**, non faite : ouvrir l'Atelier, onglet du marché, « AHledger · web » ;
   choisir le marché ; laisser 5 minutes et vérifier que la liste ne se vide pas ; couper le réseau et
   vérifier le message puis le retrait des prix ; relancer et vérifier que le marché est retrouvé.
2. Commit, construction (`Construire.ps1`) et publication sur le canal de mise à jour : sur décision de Brice.
3. Corriger la ligne sur le calcul du TTL dans `VALIDATION-ATELIER-0.5.0.md` ou rédiger la validation 0.5.1.
4. Hors de ce correctif : colonnes 5 à 9 du tableau (médianes 7 et 30 jours, ventes par jour), noms des
   objets inconnus par `/v1/tooltip`, clé personnelle pour 30 jours.
