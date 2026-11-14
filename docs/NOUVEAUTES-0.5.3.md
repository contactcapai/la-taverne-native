# La Taverne 0.5.3 — filet de sécurité et diagnostic de l'addon

Date : 14 novembre 2026. État : **code modifié dans l'arbre de travail, version passée à 0.5.3 dans
`Cargo.toml` et `Cargo.lock`. Rien n'est construit, publié ni commité.**
Cadrage : [CADRAGE-0.5.3.md](CADRAGE-0.5.3.md).

## Ce qui change

1. **Données protégées.** Si `client.json` est illisible ou trop gros au démarrage, il est renommé
   `client.illisible-AAAAMMJJ-HHMMSS.json` au lieu d'être écrasé cinq secondes plus tard. Un bandeau l'annonce
   jusqu'au clic sur « Compris ». Les trois fichiers mis de côté les plus récents sont gardés. Si le renommage
   échoue, plus rien n'est enregistré pendant la session.
2. **Enregistrement automatique allégé.** Toutes les cinq secondes, une copie des données part vers un fil
   dédié, qui n'écrit que si le contenu a changé. La boucle d'affichage, qui relaie aussi le son, ne fait
   plus ni sérialisation ni écriture disque.
3. **Addon 0.5.3 : `/taverne diag`.** À la demande du joueur, hors combat : API présentes ou absentes (18
   sondées), addons actifs, essai d'un seul message d'addon chuchoté à soi-même (jamais en instance). Le
   résultat part avec le relevé suivant et s'affiche dans la fiche du personnage, sous « Diagnostic de
   l'addon », avec un bouton « Copier le diagnostic ». L'application garde le dernier diagnostic quand les
   relevés suivants n'en contiennent pas.
4. **Noms d'objets sur Forever.** L'addon essaie `C_Item.GetItemInfo` avant l'ancien `GetItemInfo`, signalé
   absent sur ce client.
5. **AHledger.** Requêtes espacées de 2,5 s au lieu de 2 s : 24 par minute au plus, sous le plafond de 30
   annoncé pour le 10 décembre 2026.
6. **Sources créditées.** Le relevé indique l'addon tiers dont viennent les quêtes de donjon ; la fiche du
   personnage l'affiche. Page « Sources et remerciements » dans Réglages, section du même nom dans le README,
   ligne dans le panneau et le `.toc` de l'addon.
7. **Documentation corrigée.** Le README affirmait qu'aucun outil d'extraction n'était livré avec le client ;
   il décrit maintenant `yt-dlp`, `ffmpeg` et `node` embarqués. Limite de 2 Mio dans ADDON-PROTOTYPE.

## Ce qui n'est pas dans cette version

- **Le rafraîchissement ralenti (lot C)** : reporté en 0.5.4. Le son passe par la boucle d'affichage ; la
  ralentir couperait la voix. Détail dans le cadrage.
- L'essai du jukebox par le VPS : non lancé, il attend un accord explicite.

## Fichiers modifiés

- `src/persist.rs` (nouveau), `src/main.rs`, `src/model.rs` : protection et enregistrement.
- `src/addon.rs`, `src/ui_addon.rs`, `src/addon_view.rs` : diagnostic et sources.
- `src/market_web.rs` : délai entre requêtes.
- `addon/LaTaverne/LaTaverne.lua`, `Economy.lua`, `Interface.lua`, `LaTaverne.toc`.
- `addon/tests/diag.lua` (nouveau), `addon/tests/economy.lua`, fixtures `generated-*.lua` régénérées.
- `README.md`, `Cargo.toml`, `Cargo.lock`, `docs/`.

## Vérifications faites

- `cargo test --bin la-taverne-native` : 183 réussis, 0 échec, 5 ignorés (174 en 0.5.2).
  Nouveaux : 7 tests de persistance, dont le cas où la mise de côté échoue (rien n'est écrit, le fichier
  d'origine reste intact) ; 2 tests de lecture du diagnostic, dont le bloc malformé qui ne fait pas rejeter
  le relevé.
- Tests Lua : `smoke`, `dungeons`, `economy`, `interface`, `diag` réussis. Lua n'était pas installé sur le PC
  de développement : ils ont été lancés par un petit lanceur Lua 5.1 bâti hors dépôt (crate `mlua`,
  dossier temporaire). Le dépôt ne gagne aucune dépendance.
- Essai réel AHledger (`ahledger_live`) : 32 marchés, 6 011 objets, 120 points d'historique.

## Construction et recette du 14 novembre 2026

- EXE construit par `Construire.ps1 -Offline` avec le serveur et le canal de mise à jour du groupe :
  `dist/La-Taverne-Native-0.5.3/la-taverne-native.exe`, 226 046 464 octets, SHA-256 `08f7b8d1…6ab021`.
  Non signé, non publié.
- Recette par le mode de capture de l'application (35 vues), dans un dossier de données d'essai contenant un
  `client.json` tronqué :
  - le fichier a été renommé `client.illisible-20261114-151022.json`, octets intacts, et un nouveau
    `client.json` a été écrit à côté ;
  - le bandeau « Données : … » avec le bouton « Compris » est visible en haut de la fenêtre ;
  - la version affichée est 0.5.3.
- **Non vus à l'écran** : la page « Sources et remerciements » (elle est sous la partie visible de la fenêtre
  Réglages dans la capture) et le panneau « Diagnostic de l'addon » (il demande un relevé réel).

## Ce qui reste à faire

1. Ouvrir Réglages et faire défiler jusqu'à « Sources et remerciements » pour la voir une fois.
2. **Séance en jeu** (dix minutes, voir le cadrage) : c'est elle qui valide l'addon sur Forever. Les tests
   Lua tournent sur des API simulées.
3. Copie datée, publication sur le canal, commit.
4. **Après le 10 décembre 2026** : relancer `ahledger_live` et consigner le résultat ici.
