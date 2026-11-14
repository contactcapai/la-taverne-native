# Serveurs de la version native

Ces composants sont séparés de la production. Aucun script ne contacte le VPS.

## Architecture

`taverne-api` est une API Rust HTTP avec admission, code de groupe, capacité globale de dix personnes sur les deux salons, jetons de 60 secondes, réservations persistées et réconciliation périodique des participants. Elle fournit également les personnages et rubriques WoW via l'adaptateur Rust Blizzard. Les secrets Blizzard restent exclusivement côté serveur. Sans ces secrets, les personnages sont indisponibles et le vocal reste disponible.

L'admission suppose un seul processus API pour cette instance média et ce fichier d'état ; plusieurs réplicas concurrents ne sont pas pris en charge.

Le vocal distant utilise une copie locale du SDK Rust LiveKit 0.10.1 avec un correctif de déclaration stéréo documenté dans `vendor/livekit/PROVENANCE-TAVERNE.md`. WebRTC/Opus est fourni par **libwebrtc C++**, téléchargé à la compilation. L'API de contrôle et l'interface ne nécessitent ni JavaScript ni WebView2. Le serveur média LiveKit est un composant tiers écrit en Go avec ses dépendances natives ; ce n'est pas un serveur média réécrit en Rust.

Le client accepte une adresse HTTPS pour l'API et exige WSS pour le média, à l'exception des adresses loopback pour les tests. Les salons `native-taverne` et `native-donjon` et le canal de données `taverne-native-v1` sont indépendants des salons de production. Les clients historiques ne partagent pas les données du jukebox et du chat de cette instance native.

Le jukebox distant est piloté par Rust et utilise côté serveur uniquement des outils externes `yt-dlp`, FFmpeg et, si présent, Node pour les signatures YouTube. Leurs chemins sont configurés avec `TAVERNE_MUSIC_TOOLS`. Le client ne contient aucun de ces outils ni moteur JavaScript. `POST /v1/music/stream`, protégé par le code du groupe, produit du PCM `s16le`, 48 kHz, deux canaux avec le marqueur `X-Taverne-Audio-Format: pcm_s16le_48000_2`. Les pistes longues restent proposées, y compris plusieurs heures ; la lecture est produite progressivement avec une limite d'une heure par démarrage, identique à l'ancien extracteur. `yt-dlp` envoie directement les données compressées dans un tube borné vers FFmpeg, sans fichier intermédiaire. Le déplacement `positionMs` est réalisé en décodant côté FFmpeg ; une reprise éloignée peut prendre plus de temps. Aucun WAV d'une heure n'est téléchargé en mémoire ou conservé pour cette lecture.

Le producteur conserve quatre blocs de 16 Kio au maximum dans son canal ; la sortie est freinée par le client. Une fermeture du flux arrête et attend le décodeur, libère sa place, et ferme toute son arborescence de processus (job Windows ou groupe Unix). Le décodage signale une interruption après vingt secondes sans données. Le serveur conserve une recherche disponible pendant une lecture. `/v1/music/audio` reste un export WAV de diagnostic pour les pistes courtes, avec cache borné ; le client de lecture progressive utilise `/stream`.

`taverne-server` est un relais TCP **de test local uniquement**, limité au loopback. Il permet les essais automatisés sans LiveKit : présence, profils, chat, réactions, file du jukebox, voix PCM 48 kHz mono et musique stéréo. Il n'a ni chiffrement, ni compression audio, ni tolérance aux pertes WebRTC et ne doit pas être exposé sur Internet. Le client refuse une adresse TCP distante.

## Démarrage local avec le vrai média

Compiler depuis `rust-native` : `cargo build --release --bins`.

Sous Windows, `server/Start-Local.ps1` démarre les deux exécutables en arrière-plan avec des secrets locaux aléatoires conservés dans `server/runtime` (ignoré par Git). Il utilise le média dans `server/tools/livekit-server.exe` ou le chemin passé à `-MediaExecutable`. `server/Stop-Local.ps1` arrête uniquement les processus enregistrés dont le chemin correspond. Aucun secret n'est affiché automatiquement. Le lancement manuel suit ci-dessous.

1. Télécharger `livekit-server` depuis les releases officielles [LiveKit](https://github.com/livekit/livekit/releases). Copier `livekit-isolated.example.yaml` vers un fichier privé ; remplacer clé et secret aléatoires. Lancer `livekit-server --config CHEMIN_PRIVE`.
2. Définir les variables ci-dessous dans une console privée, puis lancer `target/release/taverne-api.exe`.
3. Ouvrir deux clients et saisir `http://127.0.0.1:8791`, le même code de groupe et des noms différents. Rejoindre le même salon. Utiliser un casque.

Variables :

| Variable | Valeur locale |
| --- | --- |
| `LIVEKIT_API_KEY` | clé de la configuration média |
| `LIVEKIT_API_SECRET` | secret de la configuration média, 32 caractères minimum |
| `LIVEKIT_INTERNAL_URL` | `http://127.0.0.1:17880` |
| `LIVEKIT_PUBLIC_URL` | `ws://127.0.0.1:17880` |
| `TAVERNE_GROUP_CODE` | secret aléatoire, 24 caractères minimum |
| `TAVERNE_API_BIND` | `127.0.0.1:8791` |
| `TAVERNE_STATE_FILE` | chemin privé de `admission.json` |
| `TAVERNE_BLIZZARD_CLIENT_ID` | facultatif, serveur uniquement |
| `TAVERNE_BLIZZARD_CLIENT_SECRET` | facultatif, serveur uniquement |
| `TAVERNE_MUSIC_TOOLS` | dossier serveur avec `yt-dlp`, FFmpeg et Node ; sélection automatique de `server/tools/music` par Start-Local |
| `TAVERNE_MUSIC_CACHE` | cache WAV court ; `server/runtime/music-cache` pour le lanceur local |

Arrêter les clients avant les serveurs ; les réservations sans participant expirent après 70 secondes. Conserver le fichier d'admission lors d'un redémarrage serveur. Une erreur de lecture ou d'écriture de l'état bloque les nouvelles admissions.

## Préparation du second serveur

À effectuer ultérieurement avec Brice : hôte et ports distincts, nouvelle instance LiveKit et nouveaux secrets, HTTPS devant l'API loopback, WSS devant la signalisation média, ports UDP/TCP et TURN propres à cette instance. L'API refuse une écoute HTTP sur une adresse publique. Aucun fichier présent ne modifie Traefik, les DNS, le pare-feu ou les services de production.

Les fichiers `api.env.example`, `taverne-native-api.service.example` et `compose.local.example.yaml` préparent les configurations sans les appliquer.

L'API dispose de sa propre crate : `cargo build --release --manifest-path server/api/Cargo.toml` depuis `rust-native`. Elle ne dépend ni de l'interface graphique, ni de CPAL/ALSA/OpenGL, ni du SDK média libwebrtc client. Le relais local se compile séparément avec `cargo build --release --manifest-path server/relay/Cargo.toml`. Ces commandes ne déploient aucun service.

Valider depuis deux foyers : admission/refus du code, dix connexions maximum sur les deux salons, reconnexion, audio bidirectionnel, sourdine et volumes individuels, départ du PC lecteur, arrivée tardive et file synchronisée, pertes réseau, libération du micro et fermeture complète. Les tests loopback ne prouvent pas le passage NAT/TURN ni la qualité réelle sur deux postes.

## Tests

`cargo test --bin taverne-server` vérifie avec de vraies connexions TCP : code incorrect, arrivées, chat, PCM exact, autorité du jukebox, file et isolation entre salons. `cargo test --bin taverne-api` vérifie les fonctions pures de validation et l'adaptateur personnages. Un essai média LiveKit distinct est nécessaire pour valider réellement WebRTC.

Après démarrage des services, `server/Test-LiveKit-Local.ps1` lance le test réel avec deux clients natifs, voix 440 Hz et canaux musique indépendants 220/660 Hz. `server/Test-Music-Local.ps1` vérifie la recherche et l'export WAV d'un extrait court. `server/Test-Stream-Local.ps1` recherche une piste longue, reçoit progressivement deux secondes de PCM, annule puis vérifie qu'un autre décodeur peut démarrer. Les résultats sont conservés dans `server/runtime`, jamais dans les fichiers distribués.

