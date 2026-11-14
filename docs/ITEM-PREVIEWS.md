# Aperçus Wowhead natifs

Le client ne télécharge aucun script et ne possède aucun moteur JavaScript. L’ancien script de tooltip a été lu comme source technique pendant le portage, sans être exécuté. Cette lecture a établi le contrat public utilisé par le client : environnement `CLASSICPLUS=16`, sélecteur de page `forever`, locale française 2 et chemin numérique `/tooltip/item/ID`.

Sources officielles lues le 8 novembre 2026 :

- [Script public de référence](https://wow.zamimg.com/js/tooltips.js), lu uniquement comme texte pendant l’investigation.
- [JSON public de l’objet 3488, Forever/fr](https://nether.wowhead.com/tooltip/item/3488?locale=2&dataEnv=16).
- [Documentation des tooltips Wowhead](https://www.wowhead.com/tooltips).

La lecture HTTP publique de 3488 a répondu 200 sans compte, cookie, code groupe ni accès Blizzard privé. Le nom retourné est « Hache de guerre en cuivre » ; ses données comportent dégâts 25–38, vitesse 3,50, endurance 3 et niveau requis 8. Ce constat ne provient pas de la fixture historique de personnage. Les données reçues sont conservées dans le dossier privé de validation `server/runtime/wowhead-tooltip-3488.json`. La lecture d’investigation est distincte du test intégré natif `item_preview::tests::public_forever_3488_native_http`, explicite et ignoré dans la passe générale jusqu’à son exécution séparée.

## Client

`src/item_preview.rs` construit une URL HTTPS à hôte fixe `nether.wowhead.com`, avec ID entier strictement positif inférieur à un milliard. Aucune URL fournie par un participant n’est suivie ; aucun en-tête d’authentification, cookie, secret ou référent privé n’est envoyé. Redirections refusées, délai 8 s, deux workers maximum, réponse JSON 64 Kio, HTML 48 Kio.

Le parseur HTML 5 Rust `scraper` produit des lignes et segments typés. Il ne possède ni exécution JavaScript ni moteur CSS. Titres/accents de texte, couleurs de qualité, cellules de tableaux, retours de ligne et devises sont représentés nativement. Scripts, styles, cadres, objets intégrés, SVG et attributs exécutables sont ignorés. Aucun `src` d’image ni `href` reçu dans le HTML n’est chargé. Les seules dimensions du tooltip sont décidées par l’interface native, pas par le HTML distant.

Limites :80 lignes,256 segments,16 Kio de texte, profondeur 32, cache 128 entrées/2 Mio avec éviction des moins récemment utilisées. Les échecs sont réessayables après 60 s ; les données réussies sont conservées au maximum 24 h en mémoire. Les informations reçues ne sont pas transformées en statistiques manquantes : un champ absent reste absent.

`bind` attache l’aperçu au vrai widget d’objet. Le survol est différé et le focus clavier ouvre aussi l’aperçu ; Échap ferme l’aperçu actif. Les vues de diagnostic ne provoquent aucune requête pour un ID simplement présent dans une fixture. La requête ne commence que lorsqu’un aperçu demandé par survol/focus est montré. Les liens finaux sont reconstruits depuis l’ID vers Forever/fr, indépendamment des liens reçus. Le tooltip affiche le crédit Wowhead et Blizzard.

Les tests de sécurité et de mise en page sont des fixtures locales : sous-arbres dangereux ignorés, entités décodées, conservation des tableaux et monnaies, bornes JSON/ID/dimensions. Ils ne remplacent pas l’essai de lecture HTTP native ni le parcours utilisateur au clavier. Le dessin natif n’est pas une copie pixel pour pixel du CSS Wowhead.
