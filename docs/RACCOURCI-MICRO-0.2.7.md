# La Taverne 0.2.7 — raccourci du microphone

Ctrl + Maj + M coupe le micro ; un second appui le réactive. Le raccourci est global sous Windows : il ne dépend pas du focus de La Taverne ni de ses rafraîchissements à l’écran.

Dans **Ma voix → Raccourci du microphone**, choisir la touche, cocher les modificateurs souhaités puis cliquer sur **Appliquer le raccourci**. Pour F8 seul, choisir F8 et décocher Ctrl, Alt et Maj. Le choix confirmé est mémorisé pour les lancements suivants. Décocher « Activer le raccourci global » puis appliquer pour le désactiver. « Par défaut » prépare Ctrl + Maj + M ; appliquer pour le rétablir.

La mention « Raccourci actif » indique la combinaison réellement enregistrée. Si la nouvelle touche est indisponible, un message apparaît et l’ancienne combinaison reste active. Les lettres et chiffres demandent Ctrl ou Alt afin de ne pas couper le micro en écrivant. F12 est réservé par Windows et n’est pas proposé. L’infobulle du bouton micro rappelle le raccourci ; le pied de fenêtre affiche « Micro coupé » lorsque le micro est coupé.

## Réalisation

- Enregistrement Windows `RegisterHotKey` dans un thread dédié ; `MOD_NOREPEAT` évite les bascules répétées lorsque la touche reste enfoncée. Aucun hook clavier ni journal des touches. [Documentation Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey).
- Le thread agit directement sur l’état partagé du micro. L’interface reprend cet état et informe le salon au prochain rafraîchissement ; elle ne peut plus écraser une coupure venant du raccourci.
- Les échantillons non envoyés et le retour micro en attente sont vidés à chaque transition. Un compteur de transitions écarte aussi les anciennes données lors d’une coupure/réactivation très rapide ou d’une contention des files audio.
- Une nouvelle combinaison est enregistrée avant de libérer l’ancienne. Désactivation, remplacement et fermeture libèrent la réservation. Les événements tardifs de l’ancienne touche sont ignorés.
- Les anciens profils reçoivent le raccourci par défaut. Aucune migration du serveur n’est nécessaire. L’état coupé/actif du micro reste propre à la session, comme auparavant.

## Vérifications

Le 11 novembre 2026 : `cargo test --release --offline --locked --bin la-taverne-native` — **91 tests réussis, aucun échec, 3 tests externes ignorés**.

La fenêtre Ma voix a également été contrôlée visuellement dans le rendu natif de la 0.2.7, en 1250 × 820 : choix de touche, modificateurs, boutons et combinaison active sont visibles en haut de la fenêtre.

Les tests couvrent la lecture des anciens profils, la mémorisation des préférences, les touches invalides, la coupure directe sans rafraîchissement de l’interface, les files audio et une coupure/réactivation rapide. Le test Windows enregistre de vraies combinaisons, injecte un message `WM_HOTKEY` uniquement dans son propre thread puis vérifie la coupure, la réactivation, les conflits, le remplacement, la désactivation et la libération à la fermeture. Il n’injecte aucune frappe dans le jeu ni dans une autre application.

Le maintien physique d’une touche et le comportement dans une partie de WoW restent à confirmer en usage réel. Les combinaisons captées par Windows sont réservées à La Taverne tant qu’elle est ouverte ; choisir une touche inutilisée dans le jeu.

## Livraison

Paquet portable : `dist/La-Taverne-Native-0.2.7-micro.zip`. Fermer puis relancer La Taverne pour charger la nouvelle version. Conserver `taverne-update-helper.exe` et le dossier `licenses` avec le client. Le lecteur YouTube officiel introduit en 0.2.6 reste inclus.

Cette préparation locale ne publie pas de manifeste de mise à jour automatique et ne modifie pas le VPS. Pour revenir en arrière, lancer la distribution 0.2.6 conservée dans `dist/La-Taverne-Native-0.2.6-youtube`.
