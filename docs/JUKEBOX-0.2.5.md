# Jukebox natif 0.2.5 — version locale à valider en salon réel

## Changements

- Recherche de titre, artiste ou lien YouTube, avec validation par Entrée.
- Le bouton Lire réserve automatiquement le Jukebox libre puis démarre le titre après confirmation du salon. Les ajouts suivants rejoignent la file. Un autre compagnon peut proposer des titres au lecteur en cours.
- Lecture, pause, volume personnel, file d’attente et commandes regroupés. Fichiers locaux dans une section repliable. Fenêtre dédiée plus grande, sans double titre.
- Erreur de lecture persistante dans la fenêtre, bouton Réessayer depuis le début, file conservée. Recherche vide et recherche refusée sont distinguées.
- Une fin de flux largement antérieure à la durée connue ne déclenche plus le morceau suivant. Tolérance de deux secondes pour les durées arrondies ; limite serveur d’une heure prise en compte. Pour une durée inconnue, seul un flux inférieur à une seconde est rejeté.
- Échec de sortie audio visible ; explications adaptées aux réponses HTTP du service musical.

## Vérifications effectuées le 11 novembre 2026

- 85 tests client réussis, 3 intégrations facultatives ignorées dans cette suite. Journal : `server/runtime/jukebox-ux-final-tests.log`.
- Test LiveKit isolé à deux clients réussi : chat, voix, musique stéréo et canaux distincts. Journal : `server/runtime/livekit-smoke.log`.
- Nouveau parcours Lire exécuté dans l’application sur une session locale séparée : plus de 16 secondes de lecture d’un fichier intégré, puis plus de 21 secondes d’une source YouTube. Piste musicale publiée et active. Aucun microphone capturé ; volume de sortie du diagnostic à zéro. Cela ne constitue pas un essai acoustique humain.
- Diagnostic reproductible : démarrer `server/Start-Local.ps1`, exécuter `server/Test-Jukebox-Ui-Local.ps1`, puis le même script avec `-Online`, et arrêter avec `server/Stop-Local.ps1`. La version en ligne utilise un titre de contrôle et les outils musicaux locaux. Aucun service distant n’est redémarré.
- Les contrôles visuels natifs couvrent l’écran vide, les résultats, la lecture et l’erreur. Ils ne créent pas de connexion ni de microphone.

## Limites et publication

La cause exacte des sauts signalés sur les postes utilisateurs n’a pas été reproduite. Les essais locaux réussis ne prouvent pas que toutes les sources YouTube fonctionneront depuis l’IP du VPS ; le rapport de déploiement documente des refus intermittents du fournisseur. Cette version améliore le parcours et empêche les fins prématurées de vider silencieusement la file.

Version 0.2.5 compilée avec le serveur et le canal existants, mais non signée ni publiée sur le canal automatique. Ne pas remplacer les fichiers immuables de la 0.2.4. Pour publier après validation, suivre `distribution-native/PUBLIER-UNE-MISE-A-JOUR.md`, signer le nouvel exécutable et publier le manifeste en dernier. Aucun changement API/LiveKit n’est nécessaire pour les modifications de ce client. L’archive historique de déploiement Claude Code conserve son ancien client.
