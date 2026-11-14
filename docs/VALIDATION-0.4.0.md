# Vérification de La Taverne 0.4.0

Date : 13 novembre 2026. Vérifications sur Windows x64, à partir des sources locales. Aucun accès à un salon de production, aucune capture de microphone réel, aucune modification du WoW installé.

## Résultats automatisés

- **108 tests Rust réussis, 0 échec** dans la sélection locale ; 4 tests déjà marqués ignorés et 24 tests exclus de cette exécution. La sélection inclut les calculs de l’Atelier, les bornes d’import, la compatibilité des anciens relevés, la séparation des données privées, les files audio, le limiteur stéréo, le ducking, les transitions PTT, le réglage de gain fixe, la calibration, le catalogue et la validation des mises à jour signées.
- Trois scénarios Lua exécutés avec LuaJIT : interface, Dungeon Journal et économie. Tous réussis. Ils couvrent également le scénario de base : UTF-8, métiers avec cases vides, blocage en combat, sauvegarde préservée lors d’une erreur, sacs vides, API absentes et rechargement explicite.
- Économie Lua : seules les recettes apprises sont observées, les composants à alternatives restent incomplets, aucun appel AH hors hôtel des ventes, les prix nuls et âges inconnus sont exclus, une ancienne donnée Auctionator ne remplace pas un prix frais, et le résultat traverse le lecteur JSON Rust.
- Installateur PowerShell : installation, mise à jour, sauvegardes, intégrité, conservation des licences et données de personnages, refus lorsque le jeu tourne et restauration après échec. Réussite sur des dossiers synthétiques.

Commande de sélection locale reproductible :

```powershell
cargo test --release --offline --locked --bin la-taverne-native -- --test-threads=1 --skip music::tests:: --skip api_local_fixture_roundtrip --skip cancelling_stalled_admission_releases_worker --skip loopback_batch_skips_missing_character_and_keeps_next_profile --skip windows_worker_toggles_without_ui_and_preserves_binding_on_conflict
```

Les 20 tests du module de lecteur musical ont été exclus de cette sélection après l’échec d’un scénario de flux HTTP local et l’attente d’autres fixtures. Ils ne sont pas déclarés validés. Les traitements du mixeur audio sont couverts séparément dans les 108 tests. Trois autres tests HTTP locaux et le test d’enregistrement réel d’un raccourci Windows ont échoué dans l’environnement restreint ; ils restent à rejouer sur le poste de publication. Les tests en échec n’ont pas été supprimés ni transformés en réussites dans le code.

## Vérifications complémentaires

La version installée de Dungeon Journal 2.0.4 a été inspectée en lecture seule : les points d’entrée de la passerelle existante restent présents. Cela ne vaut pas un essai dans le jeu.

L’interface prévoit des états explicites pour l’absence de relevé, l’absence de prix, les données de plus de 24 heures, les recettes partielles, l’échec de sauvegarde, les erreurs de micro et la reconnexion. Les rendus de contrôle utilisent uniquement des données fictives et un profil isolé.

Compilation optimisée Windows réussie. Deux passes de rendu ont produit chacune 32 vues de l’application (940 × 640 puis 1250 × 820) ; les trois nouveaux onglets de l’Atelier et le vocal ont été inspectés visuellement. Le dernier exécutable corrige aussi la mémorisation de taille de la fenêtre Atelier. Ces captures ne constituent pas un parcours interactif complet.

Le manifeste 0.4.0 a été signé localement puis vérifié avec la clé publique du canal existant. Version, cible Windows x64, taille, SHA-256 et adresses de production incorporées ont été contrôlées.

## Essai réel avant diffusion générale

1. Vérifier l’addon après ouverture d’un métier et quelques recherches AH, puis `/taverne capture`. Comparer une quantité et un prix avec le jeu ; vérifier le royaume et la faction.
2. Ajouter deux recettes qui utilisent le même composant et comparer la liste de courses avec les sacs relevés.
3. À deux personnes au casque, vérifier le volume fixe, la baisse du jukebox et le raccourci maintenu/relâché avec WoW au premier plan.
4. Couper/rétablir brièvement la connexion puis débrancher/rebrancher le périphérique choisi ; confirmer l’état affiché et la reprise.

Le paquet est préparé pour le canal de production existant. La présence des fichiers de publication ne signifie pas qu’ils ont été envoyés au serveur.
