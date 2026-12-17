# Lot 2 — Clarté : icônes et cartes

Suite du tri du 16 décembre 2026 (`PISTES-2026-12.md` §6) et de la décision de Brice : de petites icônes qui
ouvrent un menu ou une fenêtre. Travail sur place, sans commit, sans publication. Rien ne touche le serveur.

## Fait le 16 décembre 2026 (nuit)

| Tâche | Ce qui change | Fichiers |
|---|---|---|
| Calendrier près du feu | Bouton rond en haut à droite de la scène du salon, avec la prochaine sortie à côté quand la fenêtre est assez large. Un clic ouvre le mois en fenêtre : survol d'un jour = sorties, inscrits et ma réponse ; clic = page de la sortie, déjà sélectionnée. | `src/ui_shortcuts.rs` (nouveau), `src/ui_calendar.rs`, `src/addon_view.rs`, `src/main.rs` |
| Cartes de personnages | Barre et nom de classe à la couleur de la classe, deux meilleurs métiers, état de partage sur la carte. Le clic ouvrait déjà la fiche. | `src/addon_view.rs` |
| Partage rangé | Les quatre cases à cocher et leurs explications sont derrière un seul bouton « Partage : … » qui résume l'état et ouvre un petit panneau. | `src/addon_view.rs` |
| Onglets du carnet | Une icône par onglet ; « Calendrier des sorties » et « Connexion et réglages » raccourcis en « Calendrier » et « Réglages » pour tenir sur une ligne en 940 × 640. | `src/addon_view.rs` |
| Atelier | « Artisans » a son onglet ; icônes sur les onglets quand la fenêtre dépasse 1000 px ; l'Hôtel des ventes ne montre plus que les prix, « Données » garde « Sources » et « Mes relevés » (ce dernier y était inatteignable). | `src/workshop_ui.rs`, `src/workshop.rs`, `src/market.rs` |

Les icônes sont celles de Brice (générées avec ChatGPT le 16 décembre, détourées et rangées dans
`assets/icons/`, crédit dans `assets/ARTWORK.md`) : dix servent sur les onglets du carnet, de l'Atelier et le
bouton de partage ; le médaillon « calendrier » est le bouton de la scène. Les douze gestes et le cadre sont
rangés mais pas encore utilisés (lot 3).

## Vérifié

- 237 tests de l'application au vert.
- Captures hors ligne aux trois tailles (940 × 640, 1250 × 820, 1920 × 1080), 37 vues, nouvelle vue
  `room-calendar`. La vue `room-switch` montre de nouveau le salon derrière elle.

## Pas vérifié

- Aucun clic réel : ouverture du mois, survol, clic sur un jour, panneau de partage, onglet Artisans.
- Le panneau de partage ouvert n'apparaît sur aucune capture.
- Le bouton calendrier quand un écran partagé occupe la scène.

## Reste dans le lot

- Avertissements de l'Atelier à ranger derrière une icône d'information.
- Icônes d'objets dans les listes de l'Atelier (dépend des données ForeverDB, lot 4).
- Écran Compagnons à rapprocher des cartes de personnages.
- Bouton « ← Données et sources » de l'écran Artisans, devenu inutile.
- Utiliser le cadre de Brice (boutons ou cartes) : à décider avec lui, il change beaucoup l'aspect.
- L'outil annexe `atelier-check`, déjà cassé avant, a une erreur de plus (`ui_shortcuts`).
