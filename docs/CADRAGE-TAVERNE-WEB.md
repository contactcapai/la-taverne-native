# Cadrage — La Taverne dans un navigateur

Date : 28 novembre 2026. État : **proposition, rien n’est codé.** Fait suite à la demande de Brice :
rejoindre le salon depuis une fenêtre web quand il est en déplacement, sans installer le client Windows.

Palier de risque : 🔴 Structurant. Un second client à maintenir, une page publique sur Internet, et le
serveur du groupe (hébergé par l’association Esport des Sacres) à redéployer.

## Le besoin

Aujourd’hui, La Taverne n’existe que comme application Windows. En déplacement, sur un PC qui n’est pas le
sien ou sur un téléphone, Brice ne peut ni parler ni écrire à ses amis. Le besoin est de **rejoindre le même
salon** depuis un navigateur : voix, fil de discussion, liste des présents.

Second besoin, ajouté le même jour : **voir qui est dans la taverne sans se connecter au vocal**. Un coup
d’œil avant d’entrer, depuis la page comme depuis l’application.

Ce n’est pas un remplacement du client Windows. Les effets de voix, l’addon, l’Atelier complet et le rôle
de PC lecteur du jukebox restent dans l’application.

## Ce qui rend la chose faisable

Constats sur le code actuel :

- Le vocal passe par LiveKit, donc par WebRTC, que les navigateurs parlent nativement. Le SDK officiel
  `livekit-client` (JavaScript) rejoint les mêmes salons que le SDK Rust.
- L’admission est une simple requête : `POST /v1/join` avec le code du groupe et le profil, qui renvoie un
  jeton valable 60 secondes et l’adresse du serveur média ([server/api.rs](../server/api.rs), fonction `join`).
- Le fil du salon, la liste des présents et l’état du jukebox circulent en JSON sur le canal de données
  LiveKit, sujet `taverne-native-v1` ([server/livekit_client.rs](../server/livekit_client.rs)). Les messages
  de plus de 12 000 octets sont découpés avec l’en-tête `TAVFRAG1` : la page doit savoir les réassembler et
  les découper de la même façon.
- Les pistes sont identifiées par leur source : `microphone` pour la voix, `screen_share_audio` pour le
  jukebox, `screen_share` pour le partage d’écran de la 0.7.0.
- Calendrier et mémoire du groupe sont déjà des routes HTTP (`/v1/calendar`, `/v1/group`).

## Voir qui est là sans entrer

Aujourd’hui, la liste des présents n’est connue qu’une fois dans le salon : elle vient du serveur média.
Le serveur du groupe sait pourtant déjà la demander (il compte les participants pour la limite de dix,
fonction `refresh` de [server/api.rs](../server/api.rs)).

Proposition : une route `POST /v1/presence`, protégée par le code du groupe comme les autres, qui renvoie
pour chaque salon (La Taverne, Le Donjon) le nom, la race et la classe des présents, et qui tient le
jukebox. Rien de plus : ni micro coupé ou non, ni ce qui se dit.

- **Dans la page web** : la liste s’affiche dès que le code est saisi, avant le bouton « Entrer », et se
  rafraîchit toutes les trente secondes. On peut la laisser ouverte dans un onglet.
- **Dans le client Windows** : la même liste sur l’écran d’accueil, tant que l’on n’est pas entré. C’est
  une petite évolution du client, indépendante de la page.
- **Consentement** : être dans le salon, c’est déjà être vu de ceux qui ont le code. La route ne montre
  rien à quelqu’un qui n’a pas le code.
- **Débit** : une requête toutes les trente secondes par personne qui regarde ; à compter dans le plafond
  par adresse décrit plus bas.

Cette route peut être livrée seule, avant la page : elle sert aussi au client Windows.

## Identité : pas de comptes

Décision proposée : **ni login ni mot de passe.** L’accès reste le code du groupe ; l’identité reste la clé
de groupe déjà utilisée pour le calendrier et la mémoire du groupe.

| Option | Pour | Contre |
|---|---|---|
| **Code du groupe + clé de groupe (recommandé)** | Rien de nouveau à stocker sur le serveur ; même identité que sur le PC | Il faut avoir sa clé sous la main la première fois |
| Lien ou QR code à usage unique, généré par le client Windows | Rien à recopier | Demande d’avoir son PC allumé à ce moment-là ; une route de plus sur le serveur |
| Comptes avec mot de passe | Familier | Mots de passe à stocker sur le serveur de l’association, oublis, réinitialisation par mail, surface d’attaque |

La clé est conservée dans le navigateur (stockage local). Sur un PC partagé, un bouton « Oublier cet
appareil » l’efface. La voix seule ne demande pas la clé : le code du groupe suffit, comme dans le client.

## Découpage en tranches

Chaque tranche est utilisable seule.

| Tranche | Contenu | Effort |
|---|---|---|
| **Web 0** | Route `/v1/presence` ; « qui est là » sur l’écran d’accueil du client Windows | S |
| **Web 1** | Page d’entrée (code, nom, salon) avec « qui est là » avant d’entrer ; voix dans les deux sens ; liste des présents et qui parle ; fil du salon (lire et écrire, « lever ma chope ») ; écoute du jukebox ; couper le micro, couper l’écoute, volume par compagnon | M à L |
| **Web 2** | Images dans le fil (lire et envoyer) ; regarder un partage d’écran ; partager son écran depuis un ordinateur ; mise en page pour téléphone | M |
| **Web 3** | Calendrier des sorties (lire, s’inscrire) avec la clé de groupe ; mémoire du groupe en lecture (« qui peut fabriquer quoi ») | M |
| **Web 4** | Lien ou QR code à usage unique depuis le client Windows ; installation comme application (PWA) ; notifications de rappel | M |

Hors périmètre, tranche après tranche : effets de voix par race, réduction de bruit maison (le navigateur
applique la sienne), raccourci micro global, PC lecteur du jukebox, lecture de l’addon, Atelier complet.

## Ce que le serveur doit changer

1. **Servir la page.** Fichiers statiques (HTML, JavaScript, CSS) par la passerelle existante, sur la même
   origine que l’API : `https://taverne-native.esportdessacres.fr/web/`. Même origine veut dire **pas de
   réglage CORS** à ouvrir, ce qui évite d’exposer l’API à d’autres sites.
2. **Limiter les essais de code par adresse.** Aujourd’hui le plafond est commun à tout le groupe : 60
   requêtes et 20 échecs par minute ([server/api.rs](../server/api.rs), fonction `authenticate`). Avec une
   page publique, un inconnu qui enchaîne vingt mauvais codes par minute **bloquerait l’entrée de tout le
   monde**. Il faut un compteur par adresse IP en plus du compteur global, et vérifier que la passerelle
   transmet bien l’adresse du visiteur.
3. **Route de présence** `/v1/presence` (voir plus haut), avec ses tests : mauvais code refusé, salons
   vides, noms bornés.
4. **Rien d’autre pour Web 1.** Le jeton, les salons, la limite à dix personnes et les sources autorisées
   sont inchangés. Un navigateur compte comme un participant.

## Choix techniques proposés

- **Page statique, sans cadriciel lourd** : TypeScript, `livekit-client`, un outil de construction (Vite).
  Dossier `web/` dans ce dépôt, construit par GitHub Actions, déployé comme des fichiers.
- **Bibliothèques servies par notre serveur**, pas par un CDN tiers : la page ne doit dépendre de personne
  d’autre pour fonctionner, et aucun tiers ne doit voir qui se connecte.
- **Contrat partagé** : les messages du salon sont décrits une fois (`src/protocol.rs`). La page en reprend
  les mêmes noms de champs, et un test vérifie qu’un message produit par le client Rust est lu par la page
  et inversement, fragments compris.
- **Thème** : reprendre les couleurs et les illustrations du client, déjà dans `assets/`.

## Points de vigilance

- **Micro dans le navigateur.** Il exige HTTPS (déjà le cas) et une autorisation à chaque nouvel appareil.
  Sur iPhone, le son ne démarre qu’après un geste de l’utilisateur : prévoir un bouton « Entrer ».
- **Écho.** Le client Windows désactive l’annulation d’écho de WebRTC et conseille le casque. Dans le
  navigateur, on la laisse activée : sur téléphone, sans casque, c’est indispensable.
- **Téléphone en veille.** Un navigateur mobile coupe le micro quand l’écran s’éteint ou que l’on change
  d’application. À dire clairement dans la page ; c’est une limite de la plateforme.
- **Deux clients, un protocole.** Toute évolution des messages du salon devra être faite deux fois. Le test
  de contrat ci-dessus est ce qui évite la dérive.
- **Code du groupe sur un PC inconnu.** Il n’est pas mémorisé par défaut ; case « Se souvenir de moi sur
  cet appareil » décochée au départ.
- **Jukebox.** La page écoute, propose un titre par lien YouTube (le PC lecteur l’ajoute), mais ne peut pas
  devenir PC lecteur : la préparation audio se fait avec des outils locaux.
- **Déploiement.** Le serveur est celui de l’association ; le portable de Brice n’y a pas accès. Chaque
  mise en ligne se fait depuis son PC principal, avec copie datée avant.

## Vérifications prévues pour Web 1

- Test de contrat : messages et fragments échangés entre le client Rust et la page, dans les deux sens.
- Essai réel contre le serveur média local (`server/tools/livekit-server.exe`) : un client Windows et un
  navigateur dans le même salon ; voix dans les deux sens, fil, présents, jukebox entendu.
- Essai sur Chrome, Firefox et Safari (iPhone) : autorisation du micro, démarrage du son.
- Serveur : vingt mauvais codes depuis une adresse ne bloquent pas une autre adresse.
- Recette à deux par Internet après déploiement : Brice sur la page, un ami sur le client Windows.

## Décisions attendues

1. **Identité** : code du groupe et clé de groupe, sans comptes (recommandé) ?
2. **Périmètre de Web 1** : voix, présents, fil, écoute du jukebox — ou ajouter tout de suite le partage
   d’écran en lecture ?
3. **Téléphone** : mise en page mobile dès Web 1, ou d’abord l’ordinateur portable en déplacement ?
4. **Adresse** : `…/web/` sur le domaine actuel, ou un sous-domaine plus court à donner aux amis ?
5. **Ordre** : après le déploiement de la 0.7.0, ou en parallèle ?
6. **Présence** : commencer par Web 0 (route et affichage dans le client Windows), utile tout de suite ?
7. **Feu vert pour coder Web 1** (page et changement du serveur, sans déploiement) ?
