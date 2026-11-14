# Finitions de l’Atelier et de l’AH

La version 0.5.0 reçoit une finition visuelle avant sa première publication.
Elle conserve son interface native Rust/egui et son fonctionnement existant.

- Une navigation latérale avec pictogrammes vectoriels, indicateur de sélection
  doré et compteur de courses.
- Des en-têtes harmonisés, une palette vert profond et des surfaces contrastées
  pour distinguer les listes, les détails et les actions.
- Des recettes et objets avec alternance des lignes, survol visible et sélection
  plus nette ; les prix et quantités restent alignés.
- Une fiche de fabrication structurée et un bouton principal doré ; les informations
  budgétaires restent accessibles pendant le défilement des composants.
- Des graphiques encadrés avec légendes, graduation et points plus lisibles.
- Des états vides et cartes de provenance cohérents avec les autres pages.

Les pictogrammes sont dessinés par egui, sans téléchargement d’images ni nouvelle
dépendance. Les listes restent virtualisées. Les captures de contrôle sont
réalisées avec des données synthétiques dans des profils séparés.

Cette finition ne signe ni ne publie la mise à jour. Les vérifications réseau
restant à réaliser sont décrites dans `DEPLOIEMENT-ATELIER-0.5.0.md`.
