# Lot 3 — Vie de taverne

Suite du tri du 16 décembre 2026 (`PISTES-2026-12.md` §6). Travail sur place, sans commit, sans publication.

## Fait le 16 décembre 2026 (nuit) : le menu de gestes

- Le bouton chope de la barre du bas ouvre une grille de douze gestes, avec les images de Brice
  (`assets/icons/gestures`) : lever sa chope, trinquer, applaudir, bûche dans le feu, dés, pièce, poing sur la
  table, huer, luth, cloche, cri de guerre, s'endormir.
- Le geste s'affiche sur la scène chez tous ceux du salon : l'image surgit, monte et s'efface en 3 secondes,
  avec une légende (« Lunéa : 4 + 3 = 7 »). Une ligne discrète reste dans le fil du salon.
- Dés et pièce : le tirage est fait par l'application de celui qui lance et voyage avec le geste, donc tout le
  monde voit le même résultat. **Écart avec la note du lot** (« le serveur tire ») : les gestes passent d'une
  application à l'autre sans traverser notre serveur. Quelqu'un qui modifierait son application pourrait
  tricher ; acceptable entre amis, à revoir pour les paris.
- Réglage « Voir les gestes des compagnons » (Réglages, « À la vôtre ») : décoché, plus d'animation ni de son,
  seule la ligne du fil reste.
- Un geste toutes les 3 secondes au plus par personne ; la chope garde ses 5 secondes.
- **Aucun changement du serveur.** Une application 1.1.2 ignore les nouveaux gestes sans erreur (lu dans le
  code, pas essayé) ; elle voit toujours la chope, qui garde son ancien message.

Fichiers : `src/protocol.rs`, `src/network.rs`, `server/livekit_client.rs` (code embarqué dans l'application),
`src/ui_shortcuts.rs`, `src/ui_shell.rs`, `src/main.rs`, `src/model.rs`, `src/ui_diagnostics.rs`
(vue `room-gestures`).

Aussi : le cadre de Brice habille les cartes de personnages du carnet (découpe en neuf morceaux).

## Vérifié

237 tests de l'application au vert ; l'application et `taverne-api` compilent ; captures aux trois tailles.

## Pas vérifié

- Aucun vrai clic, aucun envoi entre deux postes : le menu ouvert n'apparaît sur aucune capture.
- L'animation en mouvement (une seule image figée capturée).
- Le comportement réel d'une 1.1.2 qui reçoit un geste.

## Ajouté ensuite, la même nuit

- **Table de dés** : médaillon « dés » sur la scène, à gauche du calendrier. Il ouvre une fenêtre avec un tapis
  vert, des dés dessinés qui roulent puis se posent, trois boutons (1, 2 ou 3 dés) et les six lancers
  précédents du salon. Les lancers faits depuis le menu de gestes y arrivent aussi. L'historique ne vit que
  tant que l'application est ouverte.
- **La bûche ravive le feu** : pendant trois minutes, une lueur chaude qui vacille monte du bas de la scène,
  avec des braises ; elle s'éteint sur les vingt dernières secondes. C'est une lueur posée par-dessus le décor,
  pas le feu de l'image qui change.
- Vues de capture `room-gestures` (avec le feu ravivé) et `room-dice`.
- Un test (`loopback_batch…`, Atelier) a échoué une fois sur toute la suite, puis est passé trois fois seul et
  une fois avec la suite : test réseau local instable, sans lien avec ces changements, à surveiller.

## Reste dans le lot

- **Sons** : seul « trinquer » en a un (celui de la chope, que Brice trouve à refaire). Il faut un son par
  geste : à produire (ElevenLabs proposé par Brice) ou à trouver libre de droits.
- Accueil plus décoré (demande des images de Brice).
- Salons vocaux à la demande (touche le serveur : accord de Brice requis).
- La lueur du feu et les dés qui roulent n'ont été vus que figés, sur capture.

## Sons des gestes : descriptions prêtes pour ElevenLabs (16 décembre 2026)

Brice a dit que Claude peut créer les sons avec ElevenLabs. La clé n'est pas dans `C:\ClesPrivees` ; il faut
un fichier `C:\ClesPrivees\elevenlabs.env` (`ELEVENLABS_API_KEY=…`). Même méthode que pour les sons de Noël :
`eleven_text_to_sound_v2`, 3 essais par son, mono, −12 dBTP. Estimation : 12 sons × 3 essais × 1,5 à 2 s,
soit environ 2 500 crédits.

| Geste | Description |
|---|---|
| Lever sa chope | A heavy wooden tankard lifted and set down on an oak table with a soft thud and a small slosh of ale, close and warm, no voices, no music |
| Trinquer | Two heavy wooden beer tankards clinking together once, solid and dull wood knock with a small splash, close and warm, no voices, no music |
| Applaudir | A small group of five people clapping warmly for two seconds in a small wooden tavern room, no cheering, no voices, no music |
| Bûche dans le feu | A dry log thrown into a fireplace, a soft thump then a burst of crackling sparks, close and warm, no voices, no music |
| Dés | Two bone dice shaken briefly in a hand then rolling on a wooden table and coming to rest, close, no voices, no music |
| Pièce | A single metal coin flipped in the air with a bright ring, then landing and spinning to a stop on a wooden table, no voices, no music |
| Poing sur la table | A fist slamming once on a heavy oak tavern table, tankards rattling briefly, close, no voices, no music |
| Huer | A small group of five people booing playfully for one and a half seconds in a small tavern, good-natured, no music |
| Luth | A short cheerful medieval lute flourish, five plucked notes ending on a bright chord, dry and close, no voices |
| Cloche | A brass counter bell rung twice quickly, bright and clear with a short natural ring-out, no voices, no music |
| Cri de guerre | A deep war horn blown once, short and powerful, slightly distant, natural ending, no voices, no music |
| S'endormir | A man snoring once softly and slowly, close, cosy, slightly comical, no music |

## Mise à jour du 16 décembre (soir) : les sons sont générés et branchés

- Douze sons générés avec ElevenLabs (clé du projet du jeu de brassage, sur indication de Brice), deux essais
  chacun, environ 1 650 crédits. Manifeste hors dépôt : `livrables/audio-propositions/elevenlabs/gestes/`.
- Chaque geste joue son son (`assets/audio/gesture-*.wav`), au volume du réglage « chope » ; « lever sa
  chope » n'utilise plus l'ancien `reaction-cheers.wav`.
- **Rien n'a été écouté.** Plusieurs essais saturent à la source (cor, huées, luth) : à écouter par Brice.

## Mise à jour du 16 décembre (nuit) : accueil décoré et réglettes

- Six meubles de Brice posés sur le sol du salon : le tableau d'affichage ouvre le calendrier du mois, le
  coffre ouvre le mur des trophées, l'ardoise annonce le défi de la semaine (à venir) ; tonneau, chandelier
  et râtelier en décor. Masqués quand la fenêtre est basse (moins de 560 de haut pour la scène) ou quand les
  compagnons tiennent sur deux rangées.
- Les douze réglettes de volume et la barre d'avancée du jukebox sont habillées (bois, laiton, tonneau pour la
  musique et l'ambiance, chope pour les chopes). La réglette d'egui continue de faire le travail dessous.
- Page de choix des sons : `livrables/audio-propositions/elevenlabs/gestes/choisir-les-sons.html`.
- Vu sur captures (salon en 1250 et 1920, réglages et jukebox en 1250). Aucun vrai clic ni glissé.
- Sons des gestes : Brice a écouté et choisi les douze (chope, trinquer, dés, pièce et poing refaits en
  deuxième série, environ 700 crédits de plus). À sa demande, niveau monté et égalisé entre les gestes
  (détail dans `livrables/audio-propositions/elevenlabs/gestes/MANIFESTE.md`). Pas réécouté dans l'application.
