# Expérience en jeu — La Taverne (écrit pour la 0.3.0, addon actuel : 0.5.3)

La chope de mini-carte ouvre un panneau dédié. Son déplacement ne déclenche plus l’ouverture du panneau au relâchement. Sa position est conservée par personnage ; elle suit les changements de taille de la mini-carte, avec placement adapté aux formes rondes et carrées. `/taverne reset` replace la chope et recentre le panneau.

Le panneau distingue le relevé **en mémoire** de l’enregistrement sur disque. « Actualiser pour La Taverne » capture puis recharge l’interface pour enregistrer ; ce bouton reste bloqué pendant un combat. L’addon ne peut pas confirmer que l’application PC a lu ce fichier. Aucune fausse indication « connecté » n’est affichée.

Le bouton « Ouvrir Dungeon Journal » appelle la commande publique de l’addon installé uniquement après clic. Il est désactivé si ce journal n’est pas actif. Le panneau signale également une passerelle prête, absente, partielle ou en erreur.

Les événements d’équipement, sacs, métiers, niveau et journal sont regroupés. Après le premier relevé, les captures automatiques sont espacées d’au moins dix secondes. Une garde ignore les événements synchrones provoqués pendant la lecture des données, pour éviter une boucle de relevés. Aucune capture automatique ne recharge l’interface. Une capture explicite ou la déconnexion ne subit pas ce délai.

La passerelle lit les quêtes et les prérequis dans le DungeonJournal déjà installé, sans modifier cet addon ni embarquer son catalogue. Les états des quêtes sont lus une seule fois par identifiant pendant une capture. Aucune requête de chargement de quête n’est émise : les API utilisées interrogent seulement l’état disponible.

L’export est borné à 60 donjons, 700 quêtes, 80 quêtes par donjon, 30 prérequis par quête et 1 200 prérequis au total. Un budget supplémentaire de texte de 450 000 octets réduit les catalogues exceptionnellement grands avant sérialisation. Les limites de texte respectent les caractères UTF-8. Un catalogue tronqué est signalé, jamais présenté comme complet. La taille échappée finale est contrôlée avant remplacement du dernier relevé ; si nécessaire le catalogue est omis et les données d’équipement, sacs et métiers restent exportées.

L’identité actuelle du personnage (`guid`, `name`, `realm`) reste compatible avec les relevés précédents. Le second résultat de `UnitFullName` sur Forever ne doit pas être renommé arbitrairement en nom de famille : le client natif utilise déjà le dossier de sauvegarde pour le nom visible. Ce point reste à confirmer avec une API Forever documentée avant une migration du contrat.

## Validation

Les tests Lua simulés couvrent : capture Unicode, absence d’API, conservation du dernier relevé en cas d’erreur, blocage combat, salves de 100 événements, absence de boucle réentrante, déplacement sans clic parasite, redimensionnement et mini-carte carrée, réinitialisation, accès Dungeon Journal, progression/prérequis et limitation d’un grand catalogue traduit.

Le rendu exact du panneau, les mini-cartes modifiées par d’autres addons et la passerelle avec le client Forever doivent encore être testés en jeu. Aucune installation ni modification sur D: n’a été réalisée.

## Suite possible

- Un rappel discret avant une sortie serait utile, mais les événements du calendrier natif ne peuvent pas être injectés dans WoW pendant l’exécution sans un canal explicite. Ne pas promettre de synchronisation instantanée bidirectionnelle.
- Un futur import volontaire d’un code de sortie pourrait afficher un rendez-vous et une liste de préparation en jeu. Il faudrait définir le format, la validation et le consentement avant l’ajout.
- Le guidage de quête reste confié à Dungeon Journal ; La Taverne sert à préparer le groupe, choisir le reroll et consulter l’avancement entre deux sessions.
