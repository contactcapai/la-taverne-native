# La Taverne 0.2.8 — retour du Jukebox audio

Le PC qui lance le morceau prépare le son YouTube et diffuse une piste stéréo au salon. Les compagnons reçoivent uniquement cette piste, avec leur propre volume musique. Il n’y a plus de lecteur vidéo ni de dépendance WebView2 pour le Jukebox. La recherche, les liens YouTube, la file, la pause et le passage au morceau suivant se pilotent dans La Taverne.

## Différence avec les versions précédentes

L’ancien client Tauri préparait la musique localement avec yt-dlp, Node et FFmpeg (`../src/music.rs`), puis publiait une piste LiveKit distincte du micro (`../ui/jukebox-player.mjs` et `../ui/jukebox-session.mjs`). Cette piste était prélevée avant le gain d’écoute personnel.

Le premier client natif avait déplacé la préparation YouTube sur le VPS, où le fournisseur refusait les requêtes. Les versions 0.2.6/0.2.7 avaient ensuite remplacé ce flux par un lecteur officiel sur chaque ordinateur : les anciennes versions ne recevaient plus d’audio et les nouvelles ouvraient une fenêtre vidéo. Cette présentation ne correspondait pas au besoin de diffusion audio du salon.

La 0.2.8 reprend le chemin local de l’ancien client, avec le transport natif actuel. Les données décodées sont émises par blocs stéréo de 20 ms ; les files restent bornées et les commandes d’arrêt annulent aussi la préparation et les processus auxiliaires. Les gains personnels et la sourdine générale concernent l’écoute locale, sans modifier les échantillons envoyés aux compagnons.

## Outils et mise à jour

Les mêmes outils que dans l’ancien projet sont inclus, compressés, dans l’exécutable : yt-dlp 2026.10.26, Node 22.16.0 et FFmpeg 8.1.1. Leur provenance et leurs licences figurent dans `assets/music-tools` et dans la distribution.

À la première recherche, yt-dlp et Node sont préparés dans `%LOCALAPPDATA%/LaTaverneNative/music-tools/2026.10.26-v1`. FFmpeg est préparé lors de la première lecture. Les tailles et SHA-256 sont vérifiés avant exécution ; les programmes sont lancés sans shell et leurs processus enfants appartiennent à un groupe arrêté avec le lecteur. Les licences sont également conservées avec les outils extraits.

Le téléchargement de cette version est plus volumineux. En contrepartie, la mise à jour de l’exécutable suffit : aucune installation manuelle des outils ni dépendance à l’ancien dossier du projet. Aucun compte, cookie personnel ou configuration externe yt-dlp n’est utilisé. Le son est traité progressivement en mémoire ; aucune bibliothèque de morceaux n’est enregistrée sur disque. Une vidéo refusée reste en erreur dans la file, sans tentative de contournement ni passage automatique au titre suivant.

## Compatibilité des salons

Le DJ doit utiliser la 0.2.8. Le morceau diffusé porte une source `youtube-audio:<id>` : les clients 0.2.6/0.2.7 ne l’associent pas à leur fenêtre vidéo et acceptent sa piste musicale native. Les demandes d’ajout des invités conservent `youtube:<id>` pour rester compatibles avec le protocole existant ; le DJ les transforme avant lecture. Aucune modification du serveur n’est nécessaire.

La page `updates/youtube-player-0.2.6.html` reste nécessaire aux anciens DJ et ne doit pas être retirée du VPS lors de la publication. Le nouveau client n’y accède plus.

## Vérifications

- L’ancien moteur local a été exercé sur `v1tW5sBiiQQ` : 12 secondes de PCM stéréo non silencieux, sans lecture sonore sur le PC ni conservation du morceau. Rapport : `server/runtime/legacy-music-probe.json`.
- Suite client : 94 tests réussis, aucun échec, 4 essais externes ignorés. Validation des liens et sources, filtrage des en-têtes, stéréo, fin tronquée, annulation en pause et pendant une attente du décodeur. Rapport : `server/runtime/local-youtube-tests.log`.
- L’essai réseau explicite `network::tests::local_youtube_reaches_another_native_client` prépare YouTube sur le PC puis mesure le signal décodé par un deuxième client natif dans un salon LiveKit local. Il n’utilise aucun microphone. Le résultat est enregistré dans `server/runtime/local-youtube-proof-profile/music-reception-proof.json`.
- Cet essai a réussi : 10,1 secondes envoyées, 10 secondes reçues, RMS reçu 0,00423, fermeture du lecteur en 19 ms.
- L’application complète a ensuite joué un second morceau (`dQw4w9WgXcQ`) jusqu’à 22,24 secondes, publié une piste musicale native et confirmé `youtubeOpen: false`. Capture micro inactive et sortie de test silencieuse. Une première fenêtre de test s’était fermée avant la lecture ; le second passage a réussi. Rapports : `server/runtime/jukebox-ux-profile/diagnostic-state.json` et `server/runtime/gui-media-proof-jukebox-ux.json`.
- Le contrôle final avec l’exécutable de distribution et un profil entièrement vierge a également réussi : extraction des trois outils et de leurs cinq documents de licence/provenance, puis 21,6 secondes de lecture et une piste musicale publiée, sans lecteur YouTube ni capture micro. Cette vérification confirme le fonctionnement au premier lancement malgré la fermeture du premier essai. Rapports : `server/runtime/jukebox-028-first-run-profile/diagnostic-state.json` et `server/runtime/gui-media-proof-jukebox-028-first-run.json`.
- La recherche locale « funk mix groove » a renvoyé cinq morceaux, dont un mix de 10 816 secondes. Rapport : `server/runtime/local-youtube-search.json`. Les fenêtres ont été rendues avec le mécanisme de capture interne de l’application pour contrôler la présentation.

Les mesures automatiques ne constituent pas une écoute humaine entre deux foyers. La disponibilité des vidéos reste dépendante de YouTube.

## Distribution

La 0.2.7 publiée a été vérifiée séparément : signature valide, détection pour les versions 0.2.1 à 0.2.6, téléchargement de l’exécutable et contrôle du ZIP. Rapports : `server/runtime/channel-verification-027`.

La 0.2.8 est une nouvelle version locale. Elle ne doit jamais remplacer les fichiers immuables de la 0.2.7. Sa publication nécessite un nouveau manifeste signé et les noms de fichiers correspondants ; le manifeste est publié en dernier. Aucune publication automatique ni modification du VPS n’est effectuée par cette correction.

**Publiée le 2026-11-11** sur le canal (`native.json` 0.2.8, signature vérifiée depuis l’URL publique, exe et zip téléchargés avec les empreintes attendues). Les fichiers 0.2.7 et `youtube-player-0.2.6.html` restent en ligne ; ancien manifeste dans `backups/native.json.0.2.7`.
