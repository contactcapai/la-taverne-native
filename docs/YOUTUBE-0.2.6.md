# YouTube officiel — La Taverne 0.2.6

## Fonctionnement

Le lecteur officiel YouTube s’ouvre dans une fenêtre Windows dédiée, créée par le client Rust avec Wry 0.57.1, Tao 0.37.2 et Microsoft Edge WebView2. Vidéo, publicités, contrôles et liens YouTube restent visibles. Aucune extraction audio, exportation de cookies ou modification des requêtes YouTube ne sert à lire les vidéos.

Chaque participant lit la vidéo directement sur son PC. LiveKit transporte le titre, la position et les commandes du salon, mais plus le son YouTube. L’hôte fournit l’horloge du morceau ; un invité corrige un décalage de plus de trois secondes. Les fichiers locaux, ambiances et voix gardent leur moteur natif.

Le lien YouTube collé dans la recherche est reconnu localement (watch, youtu.be, shorts, live). Il ne dépend ni de yt-dlp ni de la recherche du VPS. La recherche par mots-clés conserve le service existant et reste susceptible d’échouer : utiliser le lien direct dans ce cas.

Tous les participants doivent utiliser 0.2.6 ou plus récent. Les clients anciens ne reçoivent pas de piste audio pour les nouveaux morceaux YouTube. Ne pas mélanger les versions pour tester cette fonctionnalité.

## Usage et limites

- Microsoft Edge WebView2 Runtime doit être disponible sur Windows. La fenêtre du lecteur s’ouvre uniquement pour YouTube ; elle se ferme à la sortie du salon ou au passage à un fichier local.
- YouTube peut demander un clic sur « Activer la lecture sur cet ordinateur ». Ce clic est personnel, pas un échec de la connexion vocale.
- Fermer le lecteur interrompt l’écoute de ce PC ; « Rouvrir la fenêtre YouTube » permet de revenir au morceau. Si l’hôte ferme ou met son lecteur en pause, le salon suit sa pause.
- Une vidéo privée, supprimée, géobloquée ou interdite à l’intégration reste indisponible. Les publicités et demandes de connexion peuvent différer selon les participants : synchronisation approximative, pas une promesse de lecture à l’échantillon près.
- La présence de WebView2 augmente les ressources utilisées pendant YouTube. Les mesures mémoire/CPU historiques de la version entièrement native ne décrivent pas cette version.

## Page HTTPS et sécurité

Page : `https://taverne-native.esportdessacres.fr/updates/youtube-player-0.2.6.html`.

Source livrée : `assets/youtube-player.html`. Hébergement sur `native-updates`, avec une route exacte dans `config/updates-nginx.conf`, type `text/html`, `Cache-Control: no-store`, `Referrer-Policy: strict-origin-when-cross-origin`. Une sauvegarde `backups/updates-nginx-before-youtube-*.conf` précède la modification. Configuration Nginx testée puis rechargée ; aucun redémarrage API/LiveKit ni changement du manifeste de mise à jour.

La page ne reçoit ni code de groupe, ni jeton LiveKit, ni identité d’un participant. Le pont natif accepte les messages uniquement de cette URL exacte, avec taille bornée. Les commandes sont sérialisées en JSON ; identifiants vidéo et positions sont validés. Les données WebView2 restent dans le profil local `youtube-webview`.

Pour revenir en arrière : relancer le client 0.2.5 et son ancien raccourci. La page peut rester hébergée sans incidence sur les anciens clients. Restaurer la configuration sauvegardée du seul service `native-updates` si la route doit être retirée. Ne pas toucher aux salons pour ce retour arrière.

## Contrôles

- `node server/test-youtube-player.cjs` : chargement, ordre d’initialisation, horloge hôte, rattrapage invité, pause, volume, visibilité, autoplay, erreurs, changement de titre.
- Tests Rust : validation stricte des URL/identifiants et rejet des positions invalides, plus suite client de non-régression.
- Suite finale : 87 tests réussis, 3 intégrations facultatives ignorées (`server/runtime/youtube-final-tests.log`).
- Application complète dans un salon local : position YouTube réelle à 22 581 ms, fenêtre ouverte, microphone non capturé, aucune piste musicale LiveKit publiée. Le chemin de lecture utilise bien le lecteur officiel, pas le flux audio du VPS.
- `server/probe-youtube-window.py` : fenêtre officielle réelle, sans salon ni microphone, volume nul. Le titre `v1tW5sBiiQQ`, bloqué à l’extraction sur le VPS, a été lu ; la durée et la progression sont remontées par l’API officielle. La capture fournie par l’utilisateur confirme la vidéo affichée.
- L’inspection automatisée de la fenêtre par Computer Use a été refusée ; aucun contournement de cette autorisation. Les contrôles s’appuient sur les événements du lecteur, les tests et la capture de l’utilisateur.

Un essai entre deux foyers reste nécessaire pour qualifier le décalage perçu, les publicités et les restrictions propres aux comptes. Cette version ne garantit pas que toute vidéo YouTube soit intégrable.

## Publication du client

La page HTML est installée ; le client 0.2.6 n’est pas automatiquement publié par cette modification. Pour la distribution signée, suivre `distribution-native/PUBLIER-UNE-MISE-A-JOUR.md`, signer le nouvel exécutable et publier le manifeste en dernier. Conserver le helper de mise à jour et les licences Wry/Tao/WebView2 incluses dans le paquet. Ne pas réutiliser un nom de fichier publié pour un contenu différent.

Références : [API IFrame YouTube](https://developers.google.com/youtube/iframe_api_reference), [identification et exigences du lecteur intégré](https://developers.google.com/youtube/terms/required-minimum-functionality).
