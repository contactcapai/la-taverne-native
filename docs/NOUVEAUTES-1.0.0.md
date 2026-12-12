# La Taverne 1.0.0 — « Le Feu de camp »

Refonte de l'interface d'après la maquette B choisie par Brice le 12 décembre 2026
(`livrables/maquettes-2026-12-12/`). Réalisée en cinq lots, chacun validé sur captures avant le suivant.
Aucune fonction retirée, aucun changement côté serveur ni dans l'addon.

## En bref

| Lot | Quoi |
|---|---|
| Fil | Fil du salon compact : une ligne par message, heure à gauche, événements discrets (fait avant la refonte) |
| 1 | Tons bois et braise, police Alegreya Sans, onglets en haut, barre d'action en bas avec le gros bouton micro |
| 2 | Scène du salon : image du lieu, compagnons en médaillons ronds ; fil en colonne à droite ; écran partagé dans la scène |
| 3 | Jukebox et réglages dans la scène au lieu de fenêtres flottantes ; le fil reste visible |
| 4 | Carnet et Compagnons en pages ; personnages et compagnons en cartes ; calendrier en agenda avec le détail de la sortie choisie |
| 5 | Atelier : onglets en haut au lieu de la colonne de gauche ; pages centrées en très grande fenêtre |

Réglé pour 940 × 640, 1250 × 820 et 1920 × 1080 (second écran).

## État

- Compile, 227 tests au vert, 35 vues capturées aux trois tailles sur le banc hors ligne
  (`livrables/maquette-B-lot5-2026-12-12/`).
- **Pas essayé à la souris avant publication** : le banc ne clique pas. Onglets, menu de la pastille,
  médaillons, inscription à une sortie et cartes sont à essayer en vrai.
- Le banc de captures a désormais deux personnages et trois sorties de démonstration (jamais enregistrés).

## Pas fait

- Idées de la maquette laissées de côté : places libres par rôle au Donjon, choix des périphériques audio
  depuis la barre, envoi de la liste de courses dans le fil, tableau de fraîcheur des relevés.
- « Ma voix » : les libellés chevauchent les jauges du micro.
- L'outil annexe `atelier-check` ne compile pas (import `group_sync`), déjà le cas avant cette version.
- Pas de réglage de taille de l'interface.

## Sources tierces

- Police **Alegreya Sans** (Huerta Tipográfica, licence SIL OFL 1.1), prise sur le dépôt Google Fonts ;
  licence dans `docs/licenses/fonts/alegreyasans/OFL.txt`. Lato reste embarquée en secours.
