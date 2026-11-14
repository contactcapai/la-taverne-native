# La Taverne 0.4.0 — Atelier et vocal

Version préparée le 13 novembre 2026. Aucune publication effectuée pendant ce travail.

## Atelier

Le bouton **Atelier** ouvre quatre onglets : Fabriquer, Mes courses, Prix AH et Artisans. Les recettes des personnages et compagnons déjà chargées restent accessibles. Un clic sur une recette conserve le catalogue à l’écran et ouvre ses composants dans le même panneau.

- Recherche par recette, métier, artisan et composant connu ; favoris conservés entre les sessions.
- Nombre de fabrications et rendement minimal/maximal lorsqu’il est connu.
- Sacs des personnages importés, regroupés uniquement sur le royaume et la faction sélectionnés ; date de chaque relevé visible.
- Liste de courses persistante pour plusieurs recettes : les composants communs sont additionnés avant de soustraire le stock.
- Achats estimés séparés de la valeur de toutes les matières consommées. Un prix manquant reste inconnu, jamais assimilé à un composant gratuit.
- Prix unitaires avec source et ancienneté, accessibles au survol et dans Prix AH. Les stocks et prix de plus de 24 heures sont exclus par défaut ; leur inclusion est volontaire.
- Saisie manuelle de prix en pièces d’or, d’argent et de cuivre, limitée au marché sélectionné.
- Écart théorique entre la vente nette et la valeur des matières lorsque tous les prix et le rendement minimal sont connus. Commission supposée réglable ; dépôt perdu, frais d’artisan et risque de mévente non inclus.
- Demande à un artisan et courses copiables. Aucun message envoyé automatiquement.

Les sacs, prix, recettes observées et listes de courses restent locaux. Ils ne sont pas ajoutés au profil partagé dans le salon. Banque, courrier, réservations externes et enchères personnelles ne sont pas comptés. Le panier est commun à l’application ; son chiffrage utilise toujours le marché sélectionné.

## Addon inclus

L’addon passe en **0.4.0** et ajoute `Economy.lua`. Son panneau affiche le nombre de recettes et de prix observés.

1. Fermer WoW et utiliser **Mon personnage → Mes personnages → Installer / mettre à jour l’addon WoW**.
2. Ouvrir les métiers en jeu. La Taverne lit les recettes apprises affichées sans modifier les filtres. Les relevés peuvent donc être partiels.
3. À l’AH, effectuer les recherches habituelles. La Taverne observe les minima des résultats affichés lorsque l’API correspondante est disponible. Auctionator peut fournir des prix supplémentaires si son API donne aussi leur ancienneté.
4. Utiliser `/taverne capture` hors combat, ou se déconnecter du personnage. WoW n’écrit pas les SavedVariables sur disque en continu.
5. Ouvrir l’Atelier dans l’application. Les dernières observations sont conservées d’une session de jeu à l’autre, avec leurs dates.

Une recette avec composants incomplets ou choix de qualité ambigu reste visible, mais son ajout au panier et son estimation sont désactivés. L’addon ne choisit aucun composant facultatif, ne lance aucune recherche AH, n’achète rien et ne fabrique rien. Les minima AH sont indicatifs et regroupés par identifiant d’objet : vérifier variante, qualité, lot et prix unitaire en jeu.

La passerelle Dungeon Journal existante est conservée. Le contrat `ForeverDungeonJournal_NS` et le raccourci `/dj` ont été inspectés sur la version installée **2.0.4**. Aucun fichier ni base de données de cet addon tiers n’est redistribué.

L’installation embarquée cible désormais explicitement `_forever_`. Elle vérifie que WoW est fermé avant la copie et avant le remplacement, puis conserve une sauvegarde de l’ancien addon. Les fichiers de personnages et les autres addons restent hors de l’opération.

## Vocal

- Limiteur stéréo après le mixage et le volume d’écoute : atténuation des pics, retour progressif au volume choisi, sans amplification automatique du micro.
- Baisse progressive du jukebox pendant la parole, avec maintien entre les syllabes et remontée douce. Option désactivable ; réglage de musique conservé.
- Raccourci global configurable en mode bascule ou **maintenir pour parler**. La coupure manuelle reste prioritaire et les buffers sont vidés lors des transitions. Un raccourci PTT impossible à enregistrer reste fermé à l’ouverture de l’application.
- Mesure guidée de cinq secondes proposant un volume fixe. Application volontaire ; aucun audio enregistré. Les réglages de gain, bruit, coupe-bruit et sensibilité peuvent être mémorisés par microphone puis restaurés volontairement.
- Qualité de connexion affichée dans Ma voix et sur les portraits ; état de reconnexion et renvoi du profil après rétablissement LiveKit.
- Tentatives bornées de réouverture des périphériques après une erreur audio, en conservant les périphériques choisis. Le bouton d’application des périphériques permet de réessayer manuellement.

Les essais synthétiques ne remplacent pas une conversation sur les casques des joueurs. Prévoir avant diffusion générale : maintenir/relâcher le raccourci avec WoW au premier plan, comparer les volumes à deux personnes, couper/rétablir le réseau et débrancher/rebrancher le casque choisi. La récupération automatique dépend du signal d’erreur fourni par le pilote.

## Compatibilité et publication

Le format des anciens relevés et les réglages 0.3.x restent lisibles. Le serveur n’a pas besoin de migration pour les nouvelles fonctions locales. Les notifications de qualité vocale sont internes au client LiveKit.

Le paquet de production utilise `https://taverne-native.esportdessacres.fr` et le canal signé existant. Il ne contient aucun marqueur de test et ne change pas le dossier de préférences des utilisateurs. Consignes détaillées dans `distribution-native/0.4.0/PUBLICATION.md` du projet et dans le paquet de publication.

## Sources techniques consultées

- Sources Blizzard de l’interface, miroir : https://github.com/Gethe/wow-ui-source — contrats métiers et hôtel des ventes, avec détection des capacités à l’exécution.
- Retour de développeur Forever sur l’API AH et ses ambiguïtés de marchés : https://us.forums.blizzard.com/en/blizzard/t/wow-forever-api-what-works-so-far-plus-a-ts-client/60334 — raison de ne pas ajouter d’import web AH supposé fiable.
- SDK LiveKit Rust vendorizé dans le projet : événements `ConnectionQualityChanged`, `Reconnecting` et `Reconnected`.
- Version locale de ForeverDungeonJournal 2.0.4 : contrat de passerelle vérifié en lecture seule.

## Vérification

Les résultats précis et les limites de l’environnement de test figurent dans `VALIDATION-0.4.0.md`.
