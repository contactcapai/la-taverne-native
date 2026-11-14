# La Taverne — interface des personnages

## Ouvrir la nouvelle version

Fermer la Taverne de test précédente, puis ouvrir `Demarrer-Prototype.cmd`
dans `rust-native/dist/La-Taverne-Addon-Confort`.
Le lanceur conserve le même profil de test (`LaTaverneNative-AddonPrototype`) :
les personnages déjà importés et les réglages sont repris.
L'addon installé dans WoW n'a pas changé ; aucune nouvelle copie n'est nécessaire.

## Connecter le jeu

Dans **Mon personnage**, cliquer sur **Connecter mon WoW** (ou **Ajouter des
personnages** si un relevé est déjà présent), puis choisir le dossier
`D:\World of Warcraft` ou son sous-dossier `_forever_`.
La Taverne recherche les relevés existants de l'addon et active leur lecture
automatique. Elle ne copie rien dans le dossier du jeu.

Si aucun personnage n'est détecté, taper `/taverne capture` en jeu puis cliquer
sur **Actualiser**. Ce bouton recherche également les nouveaux rerolls dans le
dossier choisi. La lecture automatique actualise les personnages déjà suivis.

## Consulter un personnage

- Les cartes permettent de passer d'un personnage à l'autre.
- L'en-tête affiche le nom, la classe, le niveau et l'ancienneté du relevé.
  Les illustrations disponibles sont génériques ; elles ne représentent pas
  le modèle exact du personnage en jeu. Les autres combinaisons utilisent
  l'emblème de la Taverne.
- **Équipement** : emplacements sur deux colonnes, noms des objets et détails au survol.
- **Sacs** : grille d'objets, quantités, recherche par nom ou identifiant,
  détails au survol et ouverture sur Wowhead au clic.
- **Métiers** : rangs et barres de progression. La collecte des recettes reste à venir.
- Le bouton **Copier /taverne capture** copie la commande à coller dans WoW.

Les icônes sont chargées depuis Wowhead et son CDN. Si elles sont indisponibles,
les cases conservent des initiales et les noms au survol. Les demandes réseau
sont limitées aux objets visibles, avec les limites de concurrence et de cache
des lecteurs existants. Aucun compte ni secret Blizzard n'est envoyé à Wowhead.

## Réglages et compatibilité

Les chemins de sauvegarde et l'import individuel sont dans **Réglages > Options
avancées**. Les anciennes fiches et la recherche restent dans **Fiches du salon
et recherche Blizzard**, sous le panneau principal.

Les caches créés par le premier prototype restent lisibles. La détection parcourt
uniquement les niveaux compte/royaume/personnage sous le dossier de jeu choisi,
ignore les jonctions dans les sous-dossiers parcourus, et reste limitée à
20 personnages et 10 000 entrées de répertoire. Les relevés invalides ou plus
anciens ne remplacent pas les données valides. Les sacs et métiers restent locaux.

L'interface montre l'âge d'une capture ; elle ne prétend pas suivre le jeu en
direct. WoW écrit le relevé après `/taverne capture`, `/reload` ou déconnexion.

## Contrôles

Les tests ciblés `cargo test --offline --locked --release --bin la-taverne-native addon`
couvrent le contrat de sauvegarde, la conservation des relevés, l'enrichissement
explicite, le rendu sans réseau, la découverte des personnages et la restriction
des adresses d'icônes. Le mode de rendu applicatif inclut trois vues dédiées :
`addon-equipment`, `addon-bags` et `addon-professions`.
