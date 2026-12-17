# La Taverne 1.1.1 — bonnet, grelots de Noël, carnet et portraits

Demandes de Brice du 15 décembre 2026, après la publication de la 1.1.0. Aucun changement côté serveur ni
dans l'addon.

## Décor de Noël

- **Bonnet** posé au-dessus du médaillon et non plus sur le visage. Avec plusieurs rangées de compagnons,
  les médaillons se serrent pour lui laisser la place (un cinquième plus petits au plus) et le bonnet
  rétrécit en petite fenêtre. Pas de bonnet sur la rangée compacte sous un écran partagé.
- **Sons d'arrivée et de départ** : tant que le décor de Noël est affiché, la porte et les pas sont
  remplacés par une porte suivie de grelots et par des grelots qui s'éloignent (`arrival-noel.wav`,
  `departure-noel.wav`). Mêmes réglages de volume, même bouton d'essai. Le départ ne contient pas de vrais
  bruits de pas : aucun des essais générés n'en avait.

## Carnet d'aventures, « Mes personnages »

- « Tous les personnages du compte » : des cartes de même hauteur à la place du tableau (3, 2 ou 1 par
  rangée selon la largeur) : portrait ou médaillon de niveau cerclé à la couleur de la classe, bourse aux
  couleurs des pièces, lieu, expérience de repos, dernière session, métiers en pastilles. La fortune du
  compte est à côté du titre.
- Le bloc d'installation de l'addon se replie en une ligne quand l'addon est installé et à jour.

## Portraits par race, classe et sexe

- 36 nouveaux portraits (Orc, Tauren, Troll, Mort-vivant, hommes et femmes, plus le paladin mort-vivant),
  soit 42 avec les six premiers. Choix dans `src/avatars.rs` : jeton du jeu ou nom français, sexe du relevé
  de l'addon, sinon nom au féminin ; à défaut l'autre sexe, puis l'emblème.
- Utilisés dans le carnet (cartes, fiche, cartes du compte) et dans le carnet d'un ami.
- **Pas fait** : le choix « Votre portrait » du profil propose toujours les six premiers. Ce choix est
  envoyé aux autres joueurs et contrôlé contre une liste fixe (`protocol.rs`) : un client resté en 1.1.0
  pourrait le refuser, et le comportement du serveur n'a pas été vérifié.
- Polestar ne note pas le sexe : un personnage sans relevé de La Taverne s'affiche en homme.

## Sources

- Portraits : générés avec ChatGPT (OpenAI) à la demande de Brice, dans le style des six premiers.
- Sons de Noël : générés avec ElevenLabs Sound Effects (`eleven_text_to_sound_v2`), ramenés en mono à
  −12 dBTP. Descriptions et mesures : `livrables/audio-propositions/elevenlabs/noel/MANIFESTE.md` (hors dépôt).
- Images du décor : Gemini (Google), comme en 1.1.0.

## État

- Compile, 234 tests au vert. Vues capturées sur le banc hors ligne en 940 × 640, 1250 × 820 et
  1920 × 1080 pour le bonnet et la page du carnet.
- **Pas essayé à la souris.** Le bloc de l'addon replié n'a pas été vu sur capture (le banc n'a pas de
  WoW), ni le bas de la page du carnet en 940 × 640 (le banc ne fait pas défiler).
- Les sons ont été écoutés et validés par Brice ; leur branchement dans le client n'a pas été entendu.
