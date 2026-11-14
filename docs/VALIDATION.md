# Validation locale — La Taverne native

État du 8 novembre 2026. Ce rapport décrit les essais effectués sur ce PC, sans changement de production ni déploiement VPS. Les essais entre deux foyers et la configuration de la seconde instance sont une étape ultérieure.

## Compilation et tests automatiques

La configuration Windows officielle de LiveKit impose un runtime C/C++ statique. Elle est conservée dans `.cargo/config.toml`, avec deux tâches de compilation simultanées pour limiter la mémoire de construction sur ce PC de 16 Gio.

Commande finale exécutée depuis `rust-native` avec accès aux serveurs de fixtures locaux : `cargo test --release --locked --offline --bins -- --test-threads=1`.

| Exécutable de test | Résultat |
| --- | --- |
| Diagnostic audio | 11 réussis |
| Client natif | 74 réussis, 3 essais explicites ignorés dans la passe générale |
| API Rust | 14 réussis, 3 fixtures enfants ignorées dans la liste générale |
| Préparation de version signée | 8 réussis |
| Relais local | 7 réussis |
| Assistant de mise à jour | 13 réussis |

Total final : **127 exécutions réussies, aucun échec dans cette passe**, journal `final-validation-network.log`. Certains tests de modèles sont partagés entre plusieurs exécutables : ce total n’est pas un nombre de scénarios uniques. Les fixtures enfants du fournisseur musical sont invoquées séparément par leurs tests parents pour vérifier délai et arrêt de processus. Une tentative précédente sans accès aux sockets locaux a été interrompue puis relancée dans l’environnement adapté ; elle n’est pas comptée comme validation réussie.

Vérifications couvertes : signal de hauteur, bypass et sortie finie des neuf races ; RNNoise sur bruit stationnaire ; mixage gauche/droite, voix centrée, volumes, silence et files bornées ; décodage stéréo, boucle et annulation réseau ; admission/refus et dix participants répartis sur deux salons ; échange chat/PCM et contrôle du jukebox ; grand instantané de dix profils ; carnet/favoris/rerolls/historique/cache ; objets, quantités et composants ; critères de hauts faits par identifiant ; données Blizzard sur fixtures ; recherche et chargement volontaire des artisans avec une erreur individuelle ; signature de mise à jour, refus des altérations et remplacement de fichiers de test.

Le premier essai du relais a découvert un comportement Windows des sockets acceptées, corrigé par un passage explicite en mode bloquant avant les délais. Une première construction a aussi révélé le réglage de liaison statique exigé par le SDK ; les résultats ci-dessus proviennent de la reconstruction corrigée.

Les journaux complets des essais techniques sont dans `server/runtime` (dossier privé de test, non distribué). Les fichiers de configuration d’exemple ne contiennent aucun secret de production.

## Essais complémentaires

### Transport et services locaux

Deux clients SDK natifs ont échangé via le vrai LiveKit 1.13.11 local : admission, chat, hôte/file du jukebox, voix synthétique à 440 Hz et musique stéréo gauche 220 Hz/droite 660 Hz. Le premier essai a révélé une déclaration de piste stéréo manquante dans le SDK Rust ; le correctif local documenté dans `vendor/livekit` annonce les deux canaux et TF_STEREO. Le dernier test réel corrigé passe en 14,44 s (`livekit-smoke.log`).

Un essai HTTP indépendant a accepté dix admissions réparties entre les deux salons puis refusé la onzième avec `409 GROUP_FULL`. Il vérifie la capacité d’admission, sans simuler dix personnes parlant. Le code et les secrets locaux ne sont pas distribués.

Le fournisseur YouTube a réellement recherché puis décodé un titre public de 19 s en WAV stéréo 48 kHz/16 bits. Un second essai avec un titre public de 3 601 s a reçu les premiers octets en 9,913 s, lu deux secondes de PCM progressivement, ouvert deux flux simultanés et vérifié qu’une annulation libère une place pour un troisième démarrage (`stream-smoke-report.json`, 28,007 s au total). Il n’a pas téléchargé ni écouté une heure complète. Les métadonnées 12 h, les grandes longueurs HTTP annoncées et les fichiers locaux au-delà de 128 Mio sont vérifiés par fixtures, sans prétendre à une écoute réelle de 12 h. La durée maximale par démarrage YouTube est une heure, comme le traitement historique.

Les outils yt-dlp/FFmpeg/Node et leurs licences ont été copiés et vérifiés par SHA-256 dans `server/tools/music`, séparément du client. L’API locale utilise ce dossier autonome. Aucun outil ni runtime serveur ne rejoint le paquet client.

### Audio matériel et calcul

Le diagnostic CPAL a ouvert le microphone Logitech PRO X Wireless et la sortie par défaut pendant deux secondes, puis les a libérés sans erreur. 9 600 échantillons restaient dans la file observée ; le RMS était nul. Un essai séparé a ouvert la sortie seule pendant deux secondes sans microphone. Ces essais prouvent l’ouverture et la libération des flux, pas la qualité d’une conversation.

Le banc synthétique a traité dix secondes de signal pour les 19 configurations naturelles/transformées : environ 54 ms de calcul en mode naturel et 163 à 193 ms pour les transformations sur ce PC. Ces temps de traitement ne sont ni une mesure CPU du client complet, ni une latence vocale de bout en bout. Les délais internes annoncés du DSP sont 1 920 échantillons en naturel et 6 016 en transformation (`audio-benchmark.csv`).

### Interface et distribution

Le screenshot fourni par Brice a montré un thème clair incorrect. Le client force désormais son thème sombre indépendamment du réglage système ; un test vérifie le passage depuis un contexte clair. Des captures du framebuffer OpenGL propre à l’application couvrent 14 vues à 1 250 × 820 et à 940 × 640, sur fixtures, sans microphone ni connexion. Elles permettent de contrôler le rendu, les contrastes et le débordement des panneaux. Elles ne constituent pas un parcours manuel complet : l’accès au pilotage CUA de cette application a été refusé.

La distribution portable contient le client Rust, son assistant de mise à jour, la documentation et les licences. Les images et sons sont intégrés à l’exécutable. Le générateur de manifeste signé reste un outil de préparation dans les sources, sans clé privée distribuée. Le manifeste natif, sa vérification Ed25519 et le remplacement avec restauration sont testés sur des fichiers synthétiques. Aucun canal natif n’a été publié et aucun certificat Authenticode n’a été configuré.

Le test explicite public `item_preview::tests::public_forever_3488_native_http` passe : objet Forever français 3488, nom, dégâts, endurance et niveau requis reconnus depuis le JSON public Wowhead. Le test explicite du coffre Windows, sur une entrée de test aléatoire, a en revanche été refusé lors de `CredWriteW` dans la session d’exécution. La mémorisation automatique n’est donc pas déclarée validée sur ce PC ; la saisie manuelle reste disponible et l’erreur est affichée.

L’inventaire Windows conserve 408 paquets résolus, dont 382 accessibles hors dépendances de test. Les 640 copies de licences, 660 empreintes et 680 références de l’inventaire ont été vérifiées. Le client inclut des bibliothèques C/C++ natives (Signalsmith et WebRTC) ; il ne contient aucun navigateur embarqué ni moteur JavaScript.

## Ressources mesurées sur l’exécutable final

PC Windows x64, Ryzen 5 3600XT, 6 cœurs/12 processeurs logiques, 16 Gio de RAM. Exécutable release de 49 714 176 octets ; fenêtre 1 250 × 820 visible. Aucun Cargo ni compilation pendant ces relevés. Chaque scénario utilise un profil de test distinct et une copie du même exécutable. Mesures de 20,6 à 20,7 secondes après 8 s de chauffe (20 s pour YouTube).

| Scénario | Mémoire résidente moyenne / pic (Mio) | Mémoire privée moyenne (Mio) | CPU sur toute la machine | CPU équivalent un cœur |
| --- | --- | --- | --- | --- |
| Hors ligne, micro et musique arrêtés | 90,66 / 91,70 | 106,71 | 0,19 % | 2,28 % |
| Un client LiveKit local, micro ouvert silencieux, RNNoise et Orc comique configurés | 110,35 / 110,58 | 117,25 | 1,54 % | 18,51 % |
| Même client avec YouTube lu progressivement et diffusé | 112,39 / 112,83 | 121,18 | 1,68 % | 20,12 % |

La sortie maître était à zéro pour éviter une diffusion sonore inattendue. Le microphone et le DSP fonctionnaient, mais il ne s’agissait pas d’une voix humaine active. Le serveur média confirme un participant et sa piste microphone dans le deuxième scénario. Le troisième a aussi publié une piste musicale ; l’état interne a montré le titre `youtube:XhAhviQaxpQ` et une position de lecture de 18 820 ms après réception de PCM, depuis une position initiale nulle. Aucun client supplémentaire n’a été ajouté pour obtenir ces preuves. Le fichier d’état final n’est pas une série temporelle de synchronisation.

`server/runtime/measurements.json` contient les échantillons de mémoire et les deltas CPU ; `gui-media-proof-voice.json`, `gui-media-proof-music.json` et les états `perf-*/diagnostic-state.json` complètent la preuve d’activité. Les trois relevés ne trouvent **aucun processus enfant du client**. Les DLL importées sont les API système Windows/OpenGL (`client-pe-dependencies.txt`), sans WebView2 ni runtime JavaScript. Le serveur API, LiveKit et les décodeurs YouTube sont des processus distincts exclus de ces chiffres client.

Ce sont des instantanés courts sur ce PC : ni dix parleurs, ni session de jeu prolongée, ni mesure GPU, ni preuve de consommation constante. Mémoire résidente et mémoire privée sont des indicateurs différents. Les 814 Mo évoqués pour l’ancien client n’ont pas été remesurés dans les mêmes conditions ; aucun pourcentage de gain comparable n’est calculé.

## Limites des essais humains

Les fixtures Blizzard ne constituent pas une connexion réelle avec un personnage autorisé. L’absence d’accès Blizzard sur l’instance isolée produit une erreur explicite sans couper le vocal. La qualité subjective de chaque transformation sur parole réelle, le bruit de clavier, le changement/débranchement des périphériques USB, dix personnes parlant simultanément, le jeu en cours et le passage NAT/TURN sur deux réseaux domestiques demandent des essais humains distincts.

Les ressources de l’ancien client ont été évoquées à environ 814 Mo au total dans la conversation précédente, mais les conditions exactes et le rôle des effets/du jukebox n’ont pas été démontrés. Les mesures natives ci-dessous ne permettent pas d’attribuer causalement un gain à un composant.

## Périmètre des fichiers historiques

Les modifications fonctionnelles sont confinées au projet autonome `rust-native`. Une invocation de `cargo fmt` depuis la racine a reformaté par erreur les fichiers Rust du client historique ; elle n’a modifié ni logique ni paramètres. Aucun client historique n’a été reconstruit, publié ou déployé pour ce portage. Les sources historiques n’étant pas dans un dépôt Git dans ce dossier, leur formatage antérieur n’a pas pu être restauré automatiquement.
