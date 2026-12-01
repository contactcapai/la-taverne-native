# La Taverne native

Chat vocal privé pour une petite bande de joueurs (5 à 10) de WoW Forever, écrit
en Rust : interface egui, voix WebRTC/Opus via LiveKit, effets de voix par race,
jukebox partagé, fiches de personnages et atelier d'artisanat. Projet personnel
d'exploration de Rust, sous licence [MIT](LICENSE). Non affilié à Blizzard
Entertainment.

**Compiler** : `./Construire.ps1`. Les outils tiers du jukebox ne sont plus dans
l’exécutable (0.8) : `./scripts/Fetch-MusicTools.ps1` les prépare pour le serveur de mises à jour. Les binaires publiés sont
compilés par [GitHub Actions](.github/workflows/build-windows.yml) ; voir
[CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md).

## Download / Téléchargement

Windows x64 builds are published on the
[Releases page](https://github.com/contactcapai/la-taverne-native/releases).
They are built by GitHub Actions from this repository and signed through
SignPath: free code signing provided by [SignPath.io](https://about.signpath.io/),
certificate by [SignPath Foundation](https://signpath.org/). See the
[code signing policy](CODE_SIGNING_POLICY.md) and its
[privacy section](CODE_SIGNING_POLICY.md#privacy-policy).

*La Taverne* is a private voice chat for small groups of World of Warcraft
Forever players, written in Rust: per-race voice effects, shared jukebox,
character sheets, crafting and auction-house companion. Not affiliated with
Blizzard Entertainment.

## Version 0.6.0 — La mémoire du groupe

- Publiez les personnages de votre choix (identité, métiers, recettes relevées) : vos amis
  voient « qui peut fabriquer quoi » dans l’Atelier, même quand vous êtes hors ligne.
- Rien n’est publié sans cocher la case du personnage ; jamais les sacs ni l’équipement.
  « Tout retirer du serveur » efface votre fiche.
- Clé de groupe copiable, pour garder votre identité en changeant de PC.
- Serveur : route `/v1/group`, à redéployer pour activer la fonction.

Voir [docs/NOUVEAUTES-0.6.0.md](docs/NOUVEAUTES-0.6.0.md).

## Version 0.5.4 — Sorties et vocal

*Non publiée séparément : contenue dans la 0.6.0.*

- Calendrier du groupe actualisé seul chaque minute ; deux inscriptions simultanées ne se
  rejettent plus ; rappels une heure et un quart d’heure avant vos sorties (annonce, son,
  barre des tâches).
- Raccourci du micro : mode « Laisser la touche au jeu », qui permet les boutons de souris
  et une touche seule.
- Retour automatique dans le salon après une coupure de connexion.
- Serveur : annonces Discord facultatives du calendrier (`TAVERNE_DISCORD_WEBHOOK`).

Voir [docs/NOUVEAUTES-0.5.4.md](docs/NOUVEAUTES-0.5.4.md).

## Version 0.5.3 — Filet de sécurité et diagnostic de l’addon

*Non publiée séparément : contenue dans la 0.5.4.*

- Si le fichier de données est illisible au démarrage, il est mis de côté sous un nom
  daté au lieu d’être écrasé, et l’application l’annonce.
- L’enregistrement automatique n’écrit plus que lorsque quelque chose a changé, et hors
  du fil d’affichage.
- Addon 0.5.3 : commande `/taverne diag` (API présentes, addons actifs, essai d’un message
  d’addon à soi-même) ; le résultat s’affiche dans la fiche du personnage.
- Requêtes AHledger espacées de 2,5 s (24 par minute au plus).
- Sources créditées dans l’application, l’addon et ce document.

Voir [docs/NOUVEAUTES-0.5.3.md](docs/NOUVEAUTES-0.5.3.md).

## Version 0.5.2 — Noms des objets AHledger

Dans « AHledger · web », les objets inconnus de votre addon reçoivent leur nom
(en anglais, fourni par AHledger) au fil du défilement de la liste, et deviennent
alors trouvables par la recherche. Les dates et les graphiques de l’hôtel des
ventes sont affichés en heure locale.
Voir [docs/CORRECTIF-AHLEDGER-0.5.2.md](docs/CORRECTIF-AHLEDGER-0.5.2.md).

## Version 0.5.1 — Connexion AHledger

La vue « AHledger · web » de l’Atelier se charge seule, retrouve le marché choisi
et ne se vide plus après quelques secondes : les prix affichés sont redemandés au
fournisseur tant que la vue est ouverte. L’historique web couvre sept jours.
Voir [docs/CORRECTIF-AHLEDGER-0.5.1.md](docs/CORRECTIF-AHLEDGER-0.5.1.md).

## Version 0.5.0 — Atelier et hôtel des ventes

L’Atelier occupe désormais l’espace principal, avec navigation latérale, catalogue
virtualisé, fiche de recette, courses regroupées, favoris et graphiques AH.
Les commandes vocales restent accessibles. Les relevés réels alimentent un
historique local ; le fournisseur web garde son marché et son cache séparés.
Voir [docs/ATELIER-AH-0.5.0.md](docs/ATELIER-AH-0.5.0.md) pour l’utilisation,
les sources, les limites et l’état de validation de la connexion web.

## Version 0.4.1 - Réparation des mises à jour

L'assistant est embarqué dans le client et restauré automatiquement avant une
installation s'il manque ou diffère de la copie embarquée. Le téléchargement
reste celui du canal signé existant. Le client peut donc être déplacé seul sans
perdre cette capacité de réparation.

Pour les anciennes installations déjà bloquées, `reparer-maj-taverne.exe` retrouve
La Taverne ouverte (ou demande de sélectionner son exécutable), puis remet
l'assistant à sa place après confirmation. Retourner ensuite dans La Taverne et
cliquer **Installer et redémarrer**. Le réparateur ne remplace pas le client, ne
ferme aucun programme et ne modifie pas le profil. Il doit être publié sur le VPS
pour être proposé aux amis ; sa présence locale ne constitue pas une publication.

Préparation : `Construire.ps1` compile d'abord l'assistant, puis l'embarque dans
le client et le réparateur. Les fichiers 0.4.0 restent conservés.

## Version 0.4.0 — Atelier et vocal (13 novembre 2026)

L’Atelier réunit recettes, stocks des sacs, courses et prix AH observés. Le vocal ajoute un limiteur d’écoute, la baisse douce du jukebox, le mode maintenir pour parler et des réglages de micro mémorisables. Détails : [docs/ATELIER-ET-VOCAL-0.4.0.md](docs/ATELIER-ET-VOCAL-0.4.0.md).

Le paquet actuel est `dist/La-Taverne-Native-0.4.0-windows-x64.zip`. Décompresser, lancer `Demarrer.cmd`, puis installer l’addon inclus depuis **Mes personnages** en ayant fermé WoW. Garder `taverne-update-helper.exe` à côté du client. Le paquet de production est configuré pour le serveur natif et le canal de mises à jour signé existants ; il conserve les préférences 0.3.x. Il est préparé localement, sans publication automatique.

Les notes de prototypes et versions précédentes ci-dessous sont conservées pour l’historique.

L'interface des relevés dispose maintenant d'une connexion par dossier de jeu,
de cartes de personnages et d'onglets Équipement, Sacs et Métiers.
Version d'essai : `dist/La-Taverne-Addon-Confort/Demarrer-Prototype.cmd`.
Voir [docs/ADDON-CONFORT.md](docs/ADDON-CONFORT.md). Le même profil de test est conservé.

## Prototype addon La Taverne (12 novembre 2026)

La fenêtre **Mon personnage** contient maintenant **Relevés WoW** : import local
des sauvegardes de notre addon, équipement, métiers, sacs et date de capture.
Le dossier installable est `addon/LaTaverne`. Les données de sacs restent locales.
Installation, fonctionnement et limites : [docs/ADDON-PROTOTYPE.md](docs/ADDON-PROTOTYPE.md).
Ce prototype n'est pas une mise à jour publiée ; la compatibilité en jeu reste à valider.

La **0.2.9** ajoute un volume musique plus progressif, affiché en pourcentage, et un niveau par défaut plus doux. Les niveaux déjà enregistrés gardent la même intensité. Voir `docs/VOLUME-MUSIQUE-0.2.9.md`.

Client Windows indépendant, écrit en Rust avec egui, CPAL et Rodio. Depuis la **0.2.8**, le Jukebox reprend la diffusion audio de l’ancien client : préparation YouTube sur le PC lecteur, puis piste musicale stéréo envoyée au salon. Aucune fenêtre YouTube n’est ouverte chez les participants. Les outils locaux sont inclus dans l’exécutable et préparés automatiquement à la première recherche ou lecture. Voir `docs/JUKEBOX-AUDIO-0.2.8.md`. Les descriptions ci-dessous du fournisseur PCM sur le VPS et le document `docs/YOUTUBE-0.2.6.md` sont historiques ; ils ne décrivent plus le chemin YouTube de la 0.2.8.

## Sources et remerciements

La Taverne lit d’abord ce que le jeu fournit lui-même, par son propre addon. Les addons
tiers sont des sources facultatives : **lus s’ils sont installés chez le joueur, jamais
recopiés** dans ce dépôt ni dans l’addon, et toujours nommés là où leur donnée apparaît.
Sans eux, la fonction concernée s’efface.

| Donnée | Source | Usage |
|---|---|---|
| Quêtes de donjon | Addon ForeverDungeonJournal | Lu en mémoire s’il est actif |
| Prix relevés en jeu | Hôtel des ventes affiché, addon Auctionator | Lus s’ils sont disponibles |
| Prix et historique en ligne | [AHledger](https://ahledger.com) — *Prices from AHledger* | Conservés le temps permis par le service, jamais archivés |
| Fiches de personnages | API Blizzard Forever | Par le serveur du groupe |
| Aperçus d’objets | Wowhead | JSON public, lien vers la page |

La Taverne n’est pas affiliée à Blizzard Entertainment ni aux auteurs de ces addons et
services. Les bibliothèques logicielles sont listées dans
[docs/DEPENDENCIES.md](docs/DEPENDENCIES.md).

## Lancer

Le dossier `dist/La-Taverne-Native` contient la distribution portable : ouvrir `Demarrer.cmd` ou `la-taverne-native.exe`. Les illustrations, miniatures prédéfinies et sons sont intégrés à l’exécutable : aucun dossier d’assets ni ancien client n’est nécessaire à leur lecture. Conserver `taverne-update-helper.exe` à côté du client pour les futures mises à jour. Le client requiert Windows x64, une sortie audio et un pilote graphique compatible OpenGL. Un casque est conseillé pour le retour de voix.

Pour construire : `./Construire.ps1` (option `-Offline` une fois les dépendances téléchargées). Pour développer : `cargo run --bin la-taverne-native`. Tous les chemins de compilation partent de ce dossier, projet Cargo autonome.

Pour préparer ultérieurement une distribution avec le serveur déjà renseigné : `./Construire.ps1 -ServerUrl https://votre-serveur`. Les options facultatives `-UpdateUrl` et `-UpdatePublicKeyFile` incorporent ensemble l’adresse du manifeste et sa clé publique native. La génération du manifeste signé est décrite dans `docs/NATIVE-RELEASE.md`. Le paquet fourni pour les essais locaux ne contient aucune clé privée ni adresse de production.

## Essai local

Les réglages ouvrent par défaut le relais de diagnostic `tcp://127.0.0.1:8790`. Ce transport de test reste réservé à ce PC. Lancer `taverne-server.exe` avec la variable privée `TAVERNE_GROUP_CODE`, puis saisir le même code dans les deux clients. Le vrai transport vocal est WebRTC/Opus via le SDK Rust LiveKit : voir `server/README.md` pour l’API Rust et le média local isolé. Aucun code de groupe n’est livré dans le paquet.

La fenêtre Ma voix permet de choisir micro et sortie, de comparer les trois modes et de tester le retour au casque sans serveur. « Arrêter et libérer l’audio » ferme les flux audio. Depuis la 0.2.7, Ctrl+Maj+M coupe/réactive le micro même depuis un jeu ou avec La Taverne réduite. La combinaison se modifie dans Ma voix → Raccourci du microphone → Appliquer le raccourci. Ctrl+Maj+D reste un raccourci local pour couper/réactiver l’écoute. Voir `docs/RACCOURCI-MICRO-0.2.7.md`.

Les réglages, fiches, rerolls, carnet, historique et caches sont conservés dans `%LOCALAPPDATA%/LaTaverneNative/client.json`. La variable `TAVERNE_NATIVE_DATA` permet un dossier séparé pour les tests. Le code de groupe est enregistré uniquement sur demande dans une entrée distincte du coffre Windows. Les anciens réglages et secrets du client historique ne sont pas importés.

## Fonctionnement et dépendances

La voix est traitée sur le PC par RNNoise (port Rust nnnoiseless), détection de parole et Signalsmith natif (bibliothèque C++ enveloppée par Rust). Les neuf races utilisent les paramètres historiques. WebRTC et Opus incluent libwebrtc C++ ; le serveur média LiveKit est un logiciel tiers en Go. Le SDK Rust LiveKit 0.10.1 est une copie locale modifiée : la publication stéréo annonce correctement ses deux canaux et TF_STEREO, comme documenté dans `vendor/livekit/PROVENANCE-TAVERNE.md`. « Client Rust natif » ne signifie pas que chaque bibliothèque tierce est réécrite en Rust.

Le jukebox décode les fichiers WAV/MP3/OGG/FLAC, puis diffuse le son du PC lecteur. Les fichiers locaux et YouTube sont lus progressivement ; les titres longs restent proposés, y compris lorsque leurs métadonnées annoncent plusieurs heures. Le serveur limite chaque démarrage YouTube à une heure, comme l’ancien extracteur. Le plafond de 128 Mio ne concerne que l’option de fichier HTTPS direct chargée en mémoire ; il ne s’applique pas au flux YouTube ni au fichier local.

Depuis la 0.2.8, la résolution et le décodage YouTube se font sur le PC lecteur : le client utilise `yt-dlp`, `ffmpeg` et `node`. Depuis la 0.8, ils ne sont plus dans l’exécutable : le client les télécharge une seule fois, au premier usage du Jukebox, depuis le serveur de mises à jour (`updates/music-tools/<version>/`, déposés avec `scripts/Fetch-MusicTools.ps1`), les range dans `%LOCALAPPDATA%\LaTaverneNative\music-tools\` et vérifie leur taille et leur empreinte SHA-256, inscrites dans l’exécutable signé, avant de les lancer. Ces trois outils tiers ne sont pas signés par La Taverne. La disponibilité d’un titre dépend du fournisseur vidéo ; l’annulation et les erreurs interrompent le traitement et libèrent les processus.

Les données de personnages proviennent de l’API Blizzard Forever via le serveur Rust ; les identifiants Blizzard restent sur ce serveur. Sans configuration Blizzard, le vocal et les fonctions locales continuent à fonctionner. Les objets peuvent afficher un aperçu natif au survol ou au focus clavier : le client lit le JSON public Wowhead Forever en français et transforme son texte HTML en lignes natives, sans charger de script ni de fenêtre web. En cas d’indisponibilité, les informations déjà connues et le lien Wowhead restent utilisables. Le lien ouvre le navigateur habituel.

Les mises à jour disposent d’un format de manifeste natif signé Ed25519 distinct de Tauri. Sans adresse de distribution et clé publique configurées, aucune mise à jour n’est téléchargée. Après vérification de la signature et de l’empreinte, **Installer et redémarrer** ferme le client pour libérer l’audio. L’assistant Rust adjacent attend sa fermeture, revérifie le fichier, conserve une copie `.previous`, remplace le client puis le relance ; un refus de lancement déclenche une restauration. Sans assistant, le fichier téléchargé reste utilisable pour un remplacement manuel après fermeture. La publication, le canal de distribution et la signature Windows du paquet restent à préparer séparément. Les tests de remplacement utilisent des fichiers synthétiques, sans installer cette refonte à la place du client actuel.

Les routes du fournisseur musical, les variables privées du serveur personnages et le format exact de manifeste sont décrits dans `docs/PARITY.md`. Pour YouTube, yt-dlp, FFmpeg et Node sont livrés avec le client (voir ci-dessus) ; le chemin par le serveur existe encore dans le code mais n’est plus appelé. Les dépendances `js-sys`/`web-sys` présentes dans le verrou Cargo concernent les cibles navigateur de bibliothèques multiplateformes ; elles ne constituent pas un moteur JavaScript Windows embarqué.

## Validation

La passe release conserve **127 exécutions de tests réussies, sans échec** dans `server/runtime/final-validation-network.log` ; certains tests de modèles sont partagés entre exécutables. Un essai distinct avec deux clients natifs et le vrai LiveKit local a transmis chat, état d’hôte, voix synthétique à 440 Hz et musique stéréo gauche 220 Hz/droite 660 Hz. Le contrôle public Wowhead a aussi réussi. Le coffre Windows a refusé l’écriture de son entrée de test dans la session d’exécution : la mémorisation du code reste à contrôler depuis la session utilisateur. La compilation finale est journalisée dans `server/runtime/final-client-build.log`.

La capture CPAL a été ouverte puis libérée pendant deux secondes, avec un RMS observé à zéro ; une sortie seule sans microphone a aussi fonctionné deux secondes sans erreur. Cela ne valide pas la qualité d’une conversation. Vingt-huit captures OpenGL couvrent quatorze vues en deux tailles, avec des fixtures, sans microphone ni réseau. Le thème sombre forcé possède un test réussi. L’accès au pilotage natif CUA ayant été refusé, ces rendus ne constituent pas un parcours de clics et de clavier complet.

Voir `docs/VALIDATION.md` pour le rapport consolidé, `docs/PARITY.md` pour chaque fonction et sa preuve, et `docs/AUDIO-PARITY.md` pour les moteurs. Restent à essayer : personnage Blizzard réellement autorisé, deux foyers avec NAT/TURN, dix parleurs simultanés, qualité humaine des effets, périphériques et jeu actif, arrivée tardive/départ du lecteur musical, installation sur un autre PC et canal natif publié. Les tests du helper de mise à jour ont uniquement remplacé des fichiers synthétiques.

Sur ce PC, les relevés courts de l’exécutable final donnent 90,66 Mio de mémoire résidente au repos, 110,35 Mio avec un microphone silencieux et l’effet Orc configuré, puis 112,39 Mio avec le flux YouTube actif. CPU de la machine : 0,19 %, 1,54 % et 1,68 % respectivement. Aucun processus enfant du client. Détails, mémoire privée et limites dans `docs/VALIDATION.md`.

Aucun gain de RAM ou de CPU n’est garanti. Les mesures de cette version doivent être comparées à celles du client historique dans les mêmes conditions et avec le même nombre de participants.
