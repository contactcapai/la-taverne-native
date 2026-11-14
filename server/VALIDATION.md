# Validation locale du réseau et des services Rust

Essais réalisés le 8 novembre 2026 sous Windows, exclusivement en boucle locale. Aucun service du VPS ou de production n'a été modifié. Les secrets aléatoires et les fichiers de travail sont conservés dans `runtime`, exclu de la distribution.

| Fonction | Vérification réalisée | Résultat |
| --- | --- | --- |
| Relais TCP de diagnostic et gardes | Cinq scénarios avec vraies connexions : authentification, chat, audio PCM exact, jukebox, isolation des salons, plafond commun de dix, libération, dix gros profils et rafales limitées ; deux tests temporels purs | 7 réussites |
| API Rust autonome | Tests de validation, profils normalisés, critères alternatifs, recettes, outils indisponibles, quotas de sortie, délais, contre-pression et annulation des processus | 12 réussites ; 3 fixtures enfants exclues de l'exécution directe |
| Vocal WebRTC natif | Deux clients SDK Rust sur LiveKit 1.13.11 local ; admission, présence, chat, autorité du jukebox et voix synthétique 440 Hz non silencieuse | Réussi |
| Transport musical stéréo | Signaux indépendants gauche 220 Hz / droite 660 Hz à travers Opus/WebRTC, après stabilisation | Réussi ; test complet réseau en 8,67 s |
| Capacité HTTP réelle | API temporaire sur 8792, état séparé, cinq réservations pour chaque salon puis une onzième demande, sans ouvrir dix sessions média | Dix réponses 200 puis 409 `GROUP_FULL` |
| Recherche et export court | Extrait public `jNQXAC9IVRw` ; véritable extraction et décodage serveur | Recherche 7,364 s ; export 10,230 s ; WAV 19,006 s, 48 kHz, 16 bits, deux canaux, 3 649 142 octets |
| Streaming d'une piste longue | Source publique `XhAhviQaxpQ` de 3 601 s ; lecture progressive de deux secondes, deux flux simultanés, annulation du premier puis acceptation d'un troisième | Réussi ; premiers en-têtes en 9,913 s ; 384 000 octets PCM lus ; essai total 28,007 s |
| Arrêt et ressources des outils | Fixtures infinies remplissant les quatre blocs, fermeture du récepteur puis vérification des deux PID et du sémaphore | Les deux processus sont terminés et la place est libérée |

La stéréo nécessite la copie modifiée du SDK 0.10.1 dans `vendor/livekit`. Le correctif déclare les canaux auprès du serveur média. Le test de fréquences reçues vérifie la séparation réelle, au-delà d'une simple déclaration de format. Le code C++ et les notices restent explicitement identifiés.

Les gardes du chat reprennent dix messages par dix secondes et un délai d'envoi de 500 ms. Les réactions sont limitées à une par cinq secondes. Le refus d'un envoi se produit avant sa mise en file, pour permettre à l'interface de garder le brouillon. La réception accepte les regroupements du canal fiable, en conservant le plafond par participant.

La lecture longue utilise `yt-dlp → tube Tokio → FFmpeg → réponse HTTP progressive`. Les données compressées et PCM sont transmises progressivement, sans fichier audio intermédiaire. Le canal PCM conserve quatre blocs de 16 Kio ; la pompe utilise le tampon borné de Tokio. Les deux salons disposent de deux places de lecture, indépendantes de la recherche. Le client conserve son propre tampon borné. Ces limites ne représentent pas la mémoire totale de FFmpeg, Node, du système ou du client ; les mesures RAM/CPU du client sont rapportées séparément.

Les scripts `Test-LiveKit-Local.ps1`, `Test-Capacity-Local.ps1`, `Test-Music-Local.ps1` et `Test-Stream-Local.ps1` reproduisent les scénarios. Le test de capacité refuse de démarrer si des participants existent déjà sur les salons média, car son API temporaire possède son propre état d'admission. Il s'arrête ensuite automatiquement.

Les trois outils tiers du jukebox, leurs licences et leur provenance ont ensuite été copiés dans `server/tools/music`. Leurs SHA-256 ont été vérifiés identiques aux fichiers testés. L'API locale a été redémarrée vers ce dossier indépendant ; aucun ancien dossier client n'est nécessaire à son fonctionnement. Les outils demeurent exclusivement côté serveur, hors du paquet client.

## Limites des résultats

- La capacité d'admission ne valide pas la qualité ou la charge de dix voix simultanées.
- Aucun parcours NAT/TURN, test entre deux foyers ou test du futur second serveur n'a été effectué.
- Le transport et le mixage ont été vérifiés avec des signaux contrôlés ; ces résultats ne remplacent pas une écoute humaine des effets et de la conversation réelle.
- Les sources de plusieurs heures sont acceptées ; la sortie est limitée à une heure par démarrage comme l'ancien extracteur. Une reprise éloignée à travers le tube peut attendre le décodage des données précédentes.
- La disponibilité YouTube et les temps de préparation varient avec le fournisseur et le réseau. Une erreur interrompt la lecture et reste visible ; aucune boucle de tentatives infinies n'est lancée.
- L'adaptateur Blizzard est testé avec des données contrôlées et l'absence de secrets. Les identifiants Blizzard ne sont pas inclus dans les paquets ; une consultation authentifiée réelle reste à vérifier sur le futur service configuré.
- Les processus API et client ont été compilés et essayés sur Windows. La crate serveur indépendante est préparée pour Linux ; sa compilation et son exploitation sur le futur VPS restent à faire dans l'étape prévue avec Brice.
