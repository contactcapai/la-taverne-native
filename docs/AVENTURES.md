# La Taverne — carnet d’aventures

## Utilisation

La fenêtre Personnages ouvre désormais un carnet avec menu latéral : tous les personnages, donjons et quêtes, calendrier, connexion. La liste des personnages reste visible à gauche. On peut rechercher un nom, une classe ou un métier, sélectionner un reroll et désigner le principal (étoile). La sélection ne change pas automatiquement le personnage partagé dans le salon vocal.

Chaque personnage conserve ses propres sacs, équipement, métiers et état des quêtes. La date du relevé est affichée : il ne s’agit pas de données en temps réel. Les illustrations sont celles de La Taverne, pas des portraits extraits du jeu ; les combinaisons sans illustration utilisent l’emblème.

## Installer la version de test

Fermer l’ancienne Taverne de test et lancer `Demarrer-Aventures.cmd` dans `dist/La-Taverne-Aventures`. Le même profil de test est réutilisé. Pour les nouveaux relevés, fermer WoW et remplacer le dossier `LaTaverne` dans `World of Warcraft/_forever_/Interface/AddOns` par celui fourni. Ne pas remplacer les dossiers WTF ou SavedVariables.

La chope de mini-carte ouvre le panneau de l’addon. « Actualiser pour La Taverne » capture puis recharge l’interface. Le déplacement de la chope est mémorisé par personnage. L’actualisation explicite est bloquée en combat. `/taverne` et `/taverne capture` restent disponibles.

## Dungeon Journal

La passerelle originale `DungeonBridge.lua` lit en mémoire l’addon **ForeverDungeonJournal**, lorsqu’il est installé et actif. Structure inspectée localement : version 1.7.3. La version de DungeonJournal en ligne peut être plus récente ; les changements de sa structure interne peuvent nécessiter d’adapter la passerelle.

Aucun code ni catalogue tiers n’est redistribué. Les noms, points de départ, objectifs et prérequis proviennent du DungeonJournal de l’utilisateur, avec ses fonctions de traduction. Les relevés sont locaux. La progression est interrogée auprès des API WoW au moment de la capture ; elle est propre au personnage.

Après installation de La Taverne 0.3.0, faire un relevé pour chaque personnage voulu. Les anciens relevés restent lisibles mais n’ont pas de quêtes. Le journal est optionnel : son absence n’empêche pas l’export des sacs et de l’équipement. Une erreur de passerelle produit un avertissement sans empêcher cet export.

La vue Donjons affiche les quêtes de la faction du personnage, leur état, le donneur et son lieu, ainsi que les étapes préalables disponibles. Une quête non terminée n’est pas forcément disponible : niveau, classe et autres restrictions restent à vérifier dans le jeu. Les chaînes incomplètes et les traductions absentes restent celles de la source. La Taverne ne calcule pas d’itinéraire ; le bouton copie `/dj`, à coller dans WoW pour utiliser les cartes et le guidage de votre journal.

## Calendrier

Deux espaces explicites :

- **Mon carnet local** : sorties et inscriptions privées, enregistrées sur ce PC ; aucune synchronisation avec les amis.
- **Calendrier du groupe** : requêtes au serveur configuré, avec le code du groupe. Les données locales ne sont jamais automatiquement publiées.

Les sorties ont un donjon, une date, une heure et une note de rendez-vous. La date est saisie dans le fuseau local du PC, stockée en UTC puis affichée dans le fuseau de chaque participant. Les heures ambiguës ou inexistantes au changement d’heure sont refusées.

Une inscription par identité de calendrier et par sortie ; choix du reroll, de son niveau issu du relevé et du rôle. Composition : 1 tank, 1 soigneur, 3 DPS. On peut changer son inscription ou se désinscrire. Les rôles complets sont refusés sans perdre l’inscription précédente. Les conflits de modification demandent une actualisation. Seul l’organisateur peut annuler, après confirmation dans l’interface. Les sorties passées et annulées restent consultables.

Le calendrier partagé transmet seulement les informations de sortie et d’inscription (nom affiché, personnage, identifiant du personnage, niveau, rôle). Les sacs, métiers et catalogue de quêtes ne sont pas envoyés. L’identité locale est une capacité aléatoire conservée dans `calendar-identity.txt` : ne pas partager ce fichier. Il ne s’agit pas d’une vérification d’identité Blizzard.

## Serveur du groupe

Le client affiche un message explicite si `/v1/calendar` manque. Le serveur actuel n’est pas modifié par l’installation de la version de test.

Le code serveur livré ajoute `POST /v1/calendar` à l’API Rust existante. Il utilise la même authentification par code de groupe et le même limiteur de requêtes. Les modifications sont sérialisées par verrou, vérifiées par révision et persistées avant confirmation. Le calendrier est stocké à côté du fichier d’admission, sous l’extension `calendar.json`. Aucune nouvelle variable d’environnement n’est nécessaire. Conserver les paramètres et secrets existants lors d’une future mise à jour du serveur ; un serveur Linux doit être recompilé pour Linux.

Le module `src/adventures.rs` est partagé par l’application et l’API. Le serveur de relais TCP seul ne fournit pas le calendrier : il faut l’API HTTP(S). Hors boucle locale, HTTPS est obligatoire. Les chargements sont limités à 2 Mo, les données à 200 sorties et 5 inscriptions par sortie.

## Vérifications et limites

Tests : export Lua, panneau et mini-carte simulés, passerelle avec journal synthétique, lecture des anciennes sauvegardes, réglages de mini-carte avant/après l’export, conservation des relevés, capacité et propriété des inscriptions, conflit concurrent côté API, persistance, contrôles de rendu de l’application.

Les captures de démonstration emploient des personnages et quêtes fictifs ; elles ne constituent pas des guides de jeu. Le rendu de l’addon et la passerelle sur le client Forever devront encore être vérifiés en jeu. Aucun déploiement sur le serveur du groupe ni installation sur D: n’est effectué par cette préparation.

## Références consultées

- Hearthwatch : https://www.curseforge.com/wow/addons/hearthwatch et https://hearthwatch.group — principe de captures locales et vue de groupe, sans reprise de son code.
- DungeonJournal : https://www.curseforge.com/wow/addons/dungeonjournal — documentation des quêtes, cartes et commande `/dj`.
- Addon installé de l’utilisateur : `ForeverDungeonJournal/ForeverDungeonJournal.toc`, structure `Core/Bootstrap.lua`, `Data/Dungeons.lua`, `Data/QuestChains.lua` et fonctions de localisation de `Core/Journal.lua`, consultés en lecture seule.
