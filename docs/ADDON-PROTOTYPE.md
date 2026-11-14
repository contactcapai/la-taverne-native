# La Taverne — premier prototype de notre addon

Ce prototype ajoute un addon original et un lecteur de ses sauvegardes au client
Rust natif. Il n'utilise ni code, ni compte, ni service Hearthwatch.

## Installer et essayer

1. Fermer WoW, puis copier **le dossier LaTaverne entier** fourni dans
   `Interface/AddOns` du client **Forever** utilisé par Battle.net. Il faut obtenir
   `Interface/AddOns/LaTaverne/LaTaverne.toc` et `LaTaverne.lua` au même niveau.
2. Relancer WoW et activer La Taverne dans la liste des addons. Le manifeste cible
   l'interface `16001`. Le numéro du client peut être vérifié avec
   `/dump select(4, GetBuildInfo())`. Une autre version doit être validée avant de
   changer le manifeste : activer les addons périmés ne prouve pas la compatibilité.
3. Se connecter à un personnage, puis taper `/taverne capture` hors combat.
   Cette action recharge volontairement l'interface afin d'enregistrer le relevé.
4. Ouvrir le **client natif du prototype**, puis **Mon personnage** et
   **Relevés WoW — notre addon La Taverne**.
5. Cliquer **Ajouter une sauvegarde WoW…** et sélectionner :
   `WTF/Account/<compte>/<royaume>/<personnage>/SavedVariables/LaTaverne.lua`.
   Ce fichier est différent du script dans `Interface/AddOns`.
6. Cocher **Actualiser automatiquement**. Le client relit les fichiers choisis
   toutes les dix secondes en arrière-plan. Un changement en jeu n'est visible
   qu'après une nouvelle sauvegarde par WoW (`/reload` ou déconnexion).
7. Recommencer avec le fichier de chaque reroll souhaité, jusqu'à vingt fichiers.

Le panneau présente l'identité, le niveau, l'équipement, les rangs de métiers,
les piles d'objets des sacs, une recherche et la date du dernier relevé.
Les composants présents dans les sacs ne sont pas considérés comme disponibles
pour les autres joueurs.

## Fiches déjà présentes dans la Taverne

Le relevé est consultable même sans fiche Blizzard. Pour enrichir une fiche
existante, sélectionner cette fiche dans Mes personnages. Si son nom complet
correspond au relevé, le bouton **Actualiser cette fiche depuis l'addon** permet
d'en reprendre uniquement le niveau et l'équipement. Vérifier le royaume indiqué
avant cette action : les fiches historiques ne stockent pas encore le GUID WoW.
L'identifiant Blizzard, le portrait et les autres informations sont conservés.
Si la fiche est liée au salon, ces changements suivent son partage habituel.

Les sacs et les métiers du relevé restent **locaux**. Aucun nouveau relevé n'est
envoyé au serveur. Les recettes et stocks ne sont pas encore raccordés au
catalogue d'artisans. Aucune identité Blizzard numérique n'est fabriquée à partir
du GUID du personnage.

## Données et robustesse

- L'addon enregistre une chaîne JSON dans une seule variable sauvegardée par
  personnage, `LaTaverneExport`. Il n'effectue aucun appel réseau.
- Les événements sont regroupés, les captures sont suspendues en combat et les
  erreurs conservent la dernière capture valide. Aucun rechargement automatique
  de l'interface : seul `/taverne capture` déclenche `ReloadUI()`.
- Le client décode un sous-ensemble strict de chaîne Lua, **sans exécuter Lua**.
  Il refuse les fichiers tronqués, le code ajouté, les versions inconnues,
  les doublons d'emplacements et les valeurs hors limites.
- Limites : 512 Kio par fichier, 19 emplacements d'équipement, 600 piles de sacs,
  10 métiers et 20 fichiers suivis. La taille du cache est bornée à 6 Mo.
- Une sauvegarde plus ancienne ou appartenant à une autre identité ne remplace
  pas silencieusement un relevé déjà importé. L'erreur s'affiche dans le panneau.
- Les chemins choisis et relevés sont enregistrés dans
  `%LOCALAPPDATA%/LaTaverneNative/addon-local.json`, séparément des profils réseau.
  `TAVERNE_NATIVE_DATA` permet une isolation pour les essais.
- **Retirer le relevé local** efface sa copie du cache et arrête sa lecture ;
  cela ne supprime ni la sauvegarde de WoW ni une fiche déjà enrichie.

## Validation reproductible

Depuis `rust-native` :

```text
lua addon/tests/smoke.lua
cargo test --offline --locked --release --bin la-taverne-native addon
cargo build --offline --locked --release --bin la-taverne-native
```

Le scénario Lua simule les API de WoW et produit
`addon/tests/generated-snapshot.lua`. Ce fichier est une fixture synthétique,
sans données de joueur. Il vérifie les accents, les métiers avec cases vides,
le refus en combat, la conservation après erreur, les sacs vides, les API
absentes et l'absence de rechargement automatique. Le test Rust relit aussi
cette fixture pour vérifier la chaîne complète addon → sauvegarde → lecteur.

**La compatibilité effective des API et les événements dans WoW Forever restent
à valider en jeu.** Une simulation et une compilation ne remplacent pas cet essai.
Un rang de métier ne prouve pas la connaissance d'une recette.

## Étape suivante

Après validation sur un vrai personnage : collecte des recettes connues,
liaison durable GUID/fiche, choix des rubriques partagées, stockage des relevés
sur le serveur avec accès par groupe, puis comparaison des composants entre
compagnons. Banque, quêtes et carte ne font pas partie de ce prototype.
