# Lot 5 — Jeux et trophées

Suite du tri du 16 décembre 2026 (`PISTES-2026-12.md` §6). Travail sur place, sans commit, sans publication.

## Fait : trophées, score par joueur, mur des trophées

- [src/trophies.rs](../src/trophies.rs) : sept trophées à paliers, calculés à partir des personnages que chaque
  joueur partage dans la mémoire du groupe. Rien n'est stocké ni envoyé : le mur se recalcule à chaque
  affichage. **Le serveur n'est pas touché.**
  - Aventurier (meilleur niveau : 10, 20, 30, 40, 50, 60)
  - Maître artisan (meilleur métier : 75, 150, 225, 300)
  - Touche-à-tout (métiers à 150 ou plus : 1, 2, 4)
  - Grand livre de recettes (recettes connues, sans doublon : 25, 75, 150, 300)
  - Écurie de héros (personnages niveau 10 ou plus : 2, 3, 5)
  - Coureur de donjons (quêtes de donjon terminées : 5, 15, 30, 60)
  - Tombeur de boss (boss de raid tués dans la semaine : 1, 4, 8)
- Points par palier : 10, 20, 30, 50, 80, 120. Le score d'un joueur est la somme de ses paliers.
- Fenêtre « Mur des trophées », ouverte par un bouton sur l'écran Compagnons : classement des joueurs à
  gauche, étagère du joueur choisi à droite (médaille bronze, argent, or ; un point par palier ; avancement
  vers le palier suivant ; détail au survol).
- Un joueur qui ne partage aucun personnage dans la mémoire du groupe n'apparaît pas.

## Limites

- Les paliers et les points sont un premier jet, à régler avec Brice.
- Le classement entre amis revient sur la règle du 1er décembre ; Brice l'a voulu le 16 décembre.
- Les médailles sont dessinées en code avec l'étoile de la planche d'icônes ; des images de trophées de Brice
  les remplaceraient.
- Les points d'héritage et le score d'équipement ne sont pas dans la mémoire du groupe : ils demandent le
  relevé de l'addon (lot 4) puis une évolution du serveur.

## Reste dans le lot

- Mur accroché dans le décor du salon (images de Brice).
- Quiz des lieux : captures du jeu par Brice, carte, score à la distance.
- Défis de la semaine, paris de comptoir, trophées décernés à la main ou par vote (serveur).

## Mise à jour du 16 décembre (soir) : les images de Brice

- Les sept emblèmes, le mur aux trois étagères et le panneau du classement (ChatGPT) habillent la fenêtre :
  les trophées sont posés sur les étagères, le classement est écrit sur l'ardoise suspendue.
- Vu sur captures en 940 × 640 ; 1250 et 1920 générées. Aucun vrai clic.
- Six objets de décor rangés dans `assets/decor/` pour l'accueil, pas encore utilisés.
