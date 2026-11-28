# La Taverne 0.7.0 — partage d’écran et personnages retrouvés

Date : 28 novembre 2026. État : **codée ; voir « Vérifications faites » pour ce qui est éprouvé et ce
qui ne l’est pas.**

Palier de risque : 🔴 Structurant (nouvelle piste vidéo dans le salon, nouvelle autorisation du serveur,
changement de la règle de publication dans la mémoire du groupe).

## Ce qui change

### 1. Partage d’écran dans le salon

- Bouton **Partager mon écran** dans la barre du salon. Une fenêtre propose les écrans puis les fenêtres
  ouvertes, avec deux qualités : **Fluide** (720p, 24 images par seconde, pour un combat) et **Net**
  (1080p, 12 images par seconde, pour lire une interface ou une carte).
- Pendant le partage : mention « ● EN DIRECT — Vous partagez : … » et bouton **Arrêter le partage**.
  Fermer la fenêtre partagée arrête le partage et le dit.
- Chez les compagnons : une ligne « X partage son écran » avec **Regarder / Masquer**, et une visionneuse
  qui s’ouvre seule la première fois. **Fenêtre séparée** la détache pour un second écran.
- Seule l’image est envoyée, jamais le son du PC. Le curseur est visible.
- Tant que personne ne regarde, le client demande au serveur de ne pas lui envoyer les images : un
  partage ne coûte du débit qu’à ceux qui le regardent.
- La voix n’emprunte pas le même chemin : les images ne passent pas par la file des messages du salon.

### 2. Personnages et métiers retrouvés sur un autre PC

Défaut corrigé : sur un second PC, après avoir collé sa clé de groupe, l’application ne trouvait aucun
personnage local et **retirait la fiche du serveur**. Les personnages publiés depuis le premier PC
disparaissaient pour tout le groupe.

- Un personnage publié le reste tant qu’il n’est pas retiré **explicitement** (case décochée, bouton
  « Retirer de la mémoire du groupe », ou « Tout retirer du serveur »). L’absence de relevé sur un PC
  n’est plus une raison de le retirer.
- L’application ne publie plus rien avant d’avoir reçu la réponse du serveur : elle sait donc toujours
  ce qu’elle remplace.
- **Mon personnage → Tous mes personnages** affiche « Retrouvés dans la mémoire du groupe » : les
  personnages publiés depuis un autre PC, avec classe, niveau, métiers, rangs et nombre de recettes.
- **Atelier** : leurs recettes apparaissent sous « Personnage (vous · autre PC) · groupe ».
- Même personnage relevé sur deux PC : le relevé le plus récent l’emporte, dans les deux sens.
- L’équipement et les sacs ne sont pas dans la mémoire du groupe : ils restent sur le PC d’origine.

### Serveur

- Le jeton d’admission autorise désormais la source `screen_share` en plus du micro et de la musique.
  **Sans redéploiement du serveur, le partage est refusé** et le client l’explique (« Le serveur du
  groupe n’autorise pas encore le partage d’écran »). Rien d’autre n’est affecté.
- La mémoire du groupe ne change pas côté serveur.

## Ordre de mise en service

1. Redéployer le serveur (copie datée avant). Les clients 0.6.0 ignorent la nouvelle autorisation.
2. Publier le client 0.7.0. Un client 0.6.0 présent dans le salon n’affiche pas le partage et n’en est
   pas gêné : il ne reçoit que de l’audio.

## Fichiers

- Nouveaux : `src/screen.rs`, `src/ui_screen.rs`.
- Modifiés : `server/livekit_client.rs`, `server/api.rs`, `src/group_sync.rs`, `src/ui_addon.rs`,
  `src/addon_view.rs`, `src/network.rs` (essai), `src/main.rs`.

## Limites connues

- Pas de son du PC dans le partage.
- Un seul écran regardé à la fois ; si deux compagnons partagent, « Regarder » choisit lequel.
- Un jeu en plein écran exclusif peut donner une image noire : utiliser le mode fenêtré plein écran.
- Retirer un personnage sur un PC alors qu’il reste coché sur un autre PC allumé : cet autre PC le
  republie. Il faut le décocher là où il est coché.

## Vérifications faites (28 novembre 2026, sur le portable)

- Client : `cargo test --release --bin la-taverne-native` — 202 réussis, 0 échec, 7 ignorés.
- Serveur : `cargo test --release --bin taverne-api` — 27 réussis, 0 échec, 3 ignorés (le test du
  calendrier exige que le dossier `server/runtime/addon-check` existe ; il manque sur un dépôt neuf).
- **Essai réel du partage d’écran** (`network::tests::livekit_loopback_screen_share`, serveur média
  LiveKit 1.13.11 et API d’admission lancés en local) : capture d’un vrai écran, piste vidéo publiée,
  20 images 1280 × 720 reçues en 1,8 s par l’autre participant, arrêt du partage constaté chez lui.
- Non-régression en réel sur le même serveur local : voix, chat et jukebox
  (`livekit_loopback_chat_voice_and_jukebox`), mémoire du groupe (`group_live_local`).
- Mode de capture (35 vues) : visionneuse du partage et cartes « Retrouvés dans la mémoire du groupe »
  affichées avec des données d’exemple.

**Non vérifié.** Le partage d’écran entre deux PC par Internet (débit réel, pare-feu), le partage d’une
fenêtre de WoW en jeu, la fenêtre séparée sur un second écran, et le retour des personnages avec une
vraie clé de groupe contre le serveur en service. Le serveur du groupe n’est pas redéployé et le client
0.7.0 n’est pas publié.

## Ergonomie (ajout du 28 novembre 2026)

- **Atelier → Artisans** : nouvelle section « Mémoire du groupe » listant chaque personnage publié
  (ceux des compagnons, et les vôtres venant d’un autre PC) avec classe, niveau, âge du relevé, et
  pour chaque métier le rang, une jauge et le nombre de recettes relevées.
- Même page : accords corrigés (« 1 métier · 1 recette apprise ») et date lisible (« fiche reçue il y
  a 20 j ») au lieu de l’horodatage brut.
- **Mon personnage**, sans personnage sélectionné : un encadré explique quoi faire et mène à la vue
  d’ensemble, au lieu d’une ligne isolée.

Vérifié par les 202 tests du client (dont le comptage des recettes par métier) et par le mode de
capture avec des données d’exemple.

## Voir qui est là sans entrer (ajout du 28 novembre 2026)

- **Serveur** : nouvelle route `POST /v1/presence`, protégée par le code du groupe. Elle renvoie pour
  chaque salon le nom, la race et la classe des présents, et rien d’autre. Les textes sont bornés et
  nettoyés : un participant peut réécrire ses propres métadonnées.
- **Client** : tant que l’on n’est pas entré, le panneau « Autour du feu » affiche qui est déjà là, et
  une ligne pour l’autre salon. Actualisé toutes les trente secondes ; rien n’est demandé une fois dans
  le salon. Face à un serveur ancien (404), le client reste silencieux et réessaie toutes les trente
  minutes.
- C’est la tranche « Web 0 » du cadrage de la Taverne web (branche `docs/cadrage-taverne-web`) : la
  même route servira à la page.

Vérifié : 204 tests du client, 28 tests du serveur ; essai réel sur les serveurs locaux (salons vides,
mauvais code refusé en 401, deux participants listés avec race et classe) ; capture de l’écran d’accueil
avec des données d’exemple. Non vérifié sur le serveur en service, qui n’est pas redéployé.
