# Cadrage du lot 1 — les irritants

Ordre des lots validé par Brice le 16 décembre 2026 (voir [PISTES-2026-12.md](PISTES-2026-12.md) §6).
Ce lot corrige quatre gênes signalées par Brice. Numéro de version à fixer à la publication.

Lecture du code du 16 décembre ; rien n'est encore modifié au moment où ce cadrage est écrit.

## Règles du lot

- Travail sur place dans `rust-native`, **sans commit, sans push, sans publication**. Brice décide de la
  branche et de la publication (clé de signature sur le PC fixe).
- Une modification en cours existe dans `src/ui_room.rs` (diagnostic des touches, `TAVERNE_DEBUG_KEYS`) :
  **on n'y touche pas**.
- Le serveur du vocal sert les amis : aucune intervention dessus sans le go de Brice.
- Chaque tâche se termine par `cargo test` au vert et, si l'écran change, des captures hors ligne en
  940 × 640, 1250 × 820 et 1920 × 1080.

## Tâche 1 — Jukebox trop fort pour un nouvel arrivant

**Constat de Brice** : à sa première connexion, un nouveau reçoit le jukebox très fort et cherche en urgence
comment le couper.

**Ce que dit le code** : le réglage par défaut est déjà bas (`music_volume: 0.03`, `src/model.rs:249`, soit
31 % sur la réglette) et il est poussé au moteur audio à chaque tour (`src/main.rs:1147`,
`AudioEngine::set_music_volume`, `src/audio.rs:294`). Le défaut n'explique donc pas le problème à lui seul.

**À faire** : trouver la vraie cause avant de corriger. Pistes à vérifier : la musique reçue du PC lecteur
passe-t-elle bien par le gain « musique » chez celui qui écoute, ou par le gain des voix ? Le gain vaut-il
1 dans le moteur avant le premier tour ? Le niveau de la source est-il trop élevé pour que 0,03 suffise ?

**Fini quand** : avec un dossier de données vide, la musique d'un autre arrive à un niveau bas dès la première
seconde ; un test le prouve ; les réglages déjà enregistrés des amis ne changent pas.

**Diagnostic du 16 décembre (sous-agent, relu par Claude sur les points clés) : aucune cause trouvée dans le
code, aucun fichier modifié.**
- La musique reçue passe bien par le gain « musique » : piste publiée et reconnue comme
  `ScreenshareAudio` (`server/livekit_client.rs:412` et `:438`), puis `push_remote_music` (`src/main.rs:993`).
- Le moteur démarre à 0,03, pas à 1 (`Controls::default`, `src/audio.rs:39`). Un test existant le prouve
  pour un profil neuf (`src/audio.rs:902`).
- Tant que l'état du jukebox n'est pas arrivé, la musique est ignorée, pas jouée fort (`src/main.rs:995`).
- Essai lancé : 26 tests « music » au vert. La suite complète n'a pas été relancée (rien n'a changé).
- Explications restantes, **non vérifiées** :
  1. le profil de l'ami date d'avant la 0.2.9 (11 novembre) : le défaut valait alors 0,35 et les réglages
     enregistrés ont été conservés ;
  2. 0,03 reste trop fort à l'oreille avec un casque ou un Windows réglé haut ;
  3. le son fort n'était pas le jukebox : le son d'un partage d'écran démarre à 1,0, les sons d'entrée et de
     chope à 0,5 ;
  4. chez un arrivant tardif, la piste ne serait pas reconnue comme musique et passerait comme une voix, à
     plein volume. Lu dans le code seulement, impossible à essayer ici.
- **À demander à l'ami concerné** : quelle version, installée quand, et que montrait sa réglette de musique à
  la première ouverture (31 % : défaut appliqué ; 70 % environ : ancien 0,35).
- **Essai à l'oreille par Brice** : lancer avec un dossier de données vide pendant qu'un autre PC diffuse.
- Options si c'est le niveau lui-même : baisser le défaut des nouveaux profils (0,01), faire monter la
  musique en douceur à la première réception, ou normaliser la source (plus lourd, change le son pour tous).

## Tâche 2 — Avertir avant de changer de vocal

**Constat** : un clic sur « Le Donjon » fait quitter le vocal de la Taverne d'un coup. Si l'on diffuse la
musique, elle s'arrête (jugé normal par Brice), sans aucun avertissement.

**Code** : onglets des salons dans `src/ui_shell.rs:365`, bascule dans `App::switch_room`
(`src/main.rs:707`), qui quitte puis reconnecte.

**À faire** : si l'on est connecté au vocal, demander confirmation (« Quitter le vocal de La Taverne pour Le
Donjon ? »), avec une ligne de plus quand on diffuse la musique. Pas de question si l'on n'est pas connecté.

**Fini quand** : le clic ouvre la confirmation, « Rester » ne change rien, « Changer » bascule ; captures aux
trois tailles.

## Tâche 3 — Avancer dans une piste et la reprendre

**Constat** : une musique de 1 h 44 coupée par erreur à 30 minutes ne peut pas être reprise où elle en était.

**Code** : le lecteur sait déjà démarrer à une position (`position_ms` dans `Player::start`,
`start_remote`, `start_youtube`, `src/music.rs:53-63`). Il manque la commande dans l'écran
(`src/ui_jukebox.rs`) et la mémoire de la dernière position.

**À faire** : une barre de position sur laquelle le PC lecteur peut cliquer ; mémoriser la position d'une
piste interrompue et proposer « Reprendre à 30:12 ». À vérifier : le démarrage en cours de piste pour les
trois sources (fichier, serveur, YouTube) et ce que le protocole du jukebox partagé transmet aux autres.

**Fini quand** : on peut se replacer dans une piste et la reprendre après une coupure ; les autres entendent
la même position.

## Tâche 4 — Calendrier : le groupe d'abord, inscription simple

**Constats** (voir PISTES §5) : l'écran s'ouvre sur le carnet local privé ; pas de « Je ne viens pas » ;
l'inscription demande trois listes et ne reprend pas l'inscription en cours.

**Code** : `src/ui_calendar.rs` (`Planner`, `remote: false` par défaut), `src/adventures.rs`
(`STATUSES`, `Action::Join`), et le serveur pour le nouveau statut.

**À faire** :
1. Ouvrir sur le calendrier du groupe quand un groupe est configuré.
2. Préremplir personnage, rôle et statut avec l'inscription existante ; boutons directs « Je viens »,
   « Peut-être », « Je ne viens pas ».
3. Nouveau statut « Je ne viens pas », compatible avec les applications plus anciennes des amis.

**Attention** : le point 3 touche le serveur, donc **go de Brice avant tout déploiement**. Les points 1 et 2
peuvent sortir sans lui.

**Fini quand** : on s'inscrit en un clic depuis le calendrier du groupe, et l'organisateur voit qui a dit non.

## Ordre et validation

Tâches 1, 2, 3 puis 4. Après chaque tâche : compte rendu à Brice. En fin de lot : essai à deux postes par
Brice (son, changement de vocal, reprise de piste, inscription), puis publication sur son go.

## Avancement au 16 décembre 2026 (soir)

Rien n'est commité, poussé ni publié. Modifications sur place : `src/main.rs`, `src/ui_shell.rs`,
`src/ui_jukebox.rs`, `src/ui_diagnostics.rs`.

- **Tâche 1** : diagnostic fait, pas de cause dans le code, en attente des réponses de l'ami et d'un essai
  à l'oreille.
- **Tâche 2, codée** : un clic sur l'onglet de l'autre salon, quand on est connecté au vocal, ouvre
  « Changer de salon vocal ? » (« Rester ici » / « Changer de salon »), avec une ligne de plus si l'on
  diffuse la musique. Hors connexion, la bascule reste immédiate. Nouvelle vue de capture `room-switch`
  (36 vues), vue aux trois tailles. **Pas essayé à la souris ni connecté à un vrai salon.**
- **Tâche 3, codée** :
  - le PC lecteur clique dans la barre de progression pour se placer dans le morceau (`App::seek_music`,
    le décodeur repart à cette position et le salon reçoit la nouvelle position) ;
  - en quittant un salon alors qu'on diffusait depuis plus de dix secondes, l'application retient le
    morceau et sa position, et le Jukebox propose « Reprendre « titre » à 30:12 » (ou « Oublier »).
    Retenu pour la séance en cours seulement, pas après un redémarrage.
  - **Pas essayé avec du son** : le départ en cours de piste existait déjà dans le lecteur, mais le
    déplacement en direct sur un fichier, un morceau du serveur et YouTube reste à écouter à deux postes.
    Les morceaux de durée inconnue n'ont pas de barre, donc pas de déplacement.
- **Tâche 4** : pas commencée.
- Constat annexe : `cargo build --release` échoue sur l'outil `atelier-check` (deux erreurs qui existaient
  avant ces modifications : `group_sync` introuvable, `atelier_style::workspace` absent). L'application
  elle-même compile (`--bin la-taverne-native`).
- Tests du 16 décembre au soir : `cargo test --bin la-taverne-native` → 236 réussis, 0 échec, 14 ignorés.
  Captures hors ligne aux trois tailles (940 × 640, 1250 × 820, 1920 × 1080) : 36 vues chacune, sortie 0.
- **Tâche 1, précision de Brice (16 décembre au soir)** : à la toute première ouverture, la réglette de
  musique doit être à 25 %, puis l'application garde le réglage choisi. Fait : le volume de départ passe de
  31 % à 25 % (`MUSIC_VOLUME_DEFAULT` dans `src/model.rs`, même valeur dans `src/audio.rs`). 236 tests au
  vert, application compilée. **Reste inexpliqué** : Brice parle d'une réglette à 100 % à l'arrivée, alors
  que le départ était déjà à 31 % ; un ami qui a un réglage enregistré (ancienne version) le conserve.

## Tâche 4 codée (16 décembre 2026, nuit)

Sur place, sans commit, sans publication, sans rien déployer. Fichiers : `src/ui_calendar.rs`,
`src/adventures.rs`, `server/api.rs`.

- **Le groupe d'abord** : dès qu'un code de groupe est configuré, l'écran s'ouvre sur « Calendrier du
  groupe ». Une seule fois par séance : si le joueur revient à « Mon carnet local », son choix tient.
- **Réponse en un clic** : sous le titre de la sortie, quatre boutons « Je viens », « Peut-être »,
  « Remplaçant », « Je ne viens pas » ; celui de la réponse en cours reste allumé. « Retirer ma réponse »
  remplace « Me désinscrire ». Le personnage et le rôle reprennent l'inscription existante.
  Le bloc est remonté au-dessus de la composition pour rester visible en 940 × 640.
- **« Je ne viens pas »** : nouveau statut `no`. Il ne prend pas de place, ne déclenche pas de rappel,
  n'exige pas de personnage importé, et s'affiche en « Ne viennent pas : … » pour tout le monde.
- **Compatibilité** : l'application annonce une nouvelle capacité (`refus`). Le serveur n'envoie les refus
  qu'aux applications qui l'annoncent ; les 1.1.2 et plus anciennes reçoivent le calendrier sans eux, que
  leur contrôle accepte. Une application nouvelle face à un serveur pas encore mis à jour affiche
  « "Je ne viens pas" arrive avec la prochaine mise à jour du serveur » ; les trois autres réponses marchent.
- **Vérifié** : 237 tests de l'application et 38 du serveur au vert (un test nouveau sur le refus) ;
  captures aux trois tailles. **Pas vérifié** : aucun clic réel, aucun échange avec le vrai serveur, pas
  d'essai entre une application nouvelle et une 1.1.2.
- **Reste pour finir le lot** : essai à deux postes par Brice, puis, sur son go, publication de
  l'application **et** mise à jour du serveur (dans cet ordre indifférent : chaque côté tolère l'autre).
