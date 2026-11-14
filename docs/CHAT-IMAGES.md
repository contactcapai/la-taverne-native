# Images dans le chat natif

- Déposer un fichier PNG, JPEG ou WebP dans le fil du salon, utiliser « Image… »,
  ou coller une capture avec Ctrl+V lorsque le champ de message est actif.
- « Coller » permet aussi de lire une image du presse-papiers. Le collage de texte
  du champ reste géré normalement par egui.
- Une fenêtre permet de vérifier et retirer l’image avant envoi. Le texte du
  message peut servir de légende. Un clic sur une vignette ouvre l’image agrandie.

La préparation et le décodage s’effectuent hors du fil de l’interface. Les fichiers
sources sont limités à 12 Mio et 24 millions de pixels, puis convertis en JPEG
sans métadonnées, avec un côté maximal de 1600 pixels et au plus 180 000 octets.
Une image au maximum peut être envoyée toutes les cinq secondes. Les huit dernières
images restent dans l’historique local ; les anciennes pièces jointes sont remplacées
par un message explicite. Les textures de vignettes sont limitées à seize et le
visualiseur ne conserve qu’une image agrandie.

Le transfert utilise les messages fiables du salon LiveKit, fragmentés en paquets
d’au plus 12 018 octets, avec une enveloppe totale plafonnée à 256 000 octets.
Il ne crée aucun flux vidéo ni capture continue. Le relais TCP de test gère aussi
ces messages et leur isolation par salon. Les participants doivent utiliser la
nouvelle version native pour recevoir les images ; aucun déploiement serveur
de production n’a été effectué pour cette modification.

Sur Windows, egui-winit absorbe Ctrl+V lorsqu’il n’y a pas de texte à coller.
Le client vérifie donc uniquement l’état de ce raccourci lorsque son propre champ
de message et sa fenêtre ont le focus. Il ne lit le presse-papiers image qu’à la
demande de l’utilisateur.

Validation : 77 tests du client et 8 tests du relais local passent (3 tests d'integration optionnels ignores). Compression/decompression, historique borne, fragments LiveKit et transmission d'image entre deux clients TCP avec isolation des salons sont couverts. Les essais reseau necessitent l'acces loopback local.

Visualiseur : un clic ouvre une grande fenetre redimensionnable, meme lorsqu'une autre vignette charge. Modes Adapter et 100 %, defilement a taille reelle, fermeture par la croix ou Echap. Deux tests cibles valident le clic pendant un chargement et les dimensions conservees sans agrandissement artificiel.
