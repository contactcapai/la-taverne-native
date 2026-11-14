# Cadrage de la 0.5.3 — échéances et filet de sécurité

Date : 14 novembre 2026. État : **lots A, B, D et E codés et testés ; lot C reporté (voir ci-dessous) ;
rien n'est construit, publié ni commité.** Résultat : [NOUVEAUTES-0.5.3.md](NOUVEAUTES-0.5.3.md). Fait suite à la feuille de route révisée de
[AUDIT-COMPAGNON-2026-11-14.md](AUDIT-COMPAGNON-2026-11-14.md) (section 2.5).

Palier de risque proposé : 🟡 Standard. La version touche la sauvegarde des données du joueur et le contrat
entre l'addon et l'application, mais ni le serveur ni le vocal.

Effort total estimé : une à deux séances de code, plus une séance en jeu de dix minutes pour Brice.

## Ce que la lecture du code a changé par rapport à la feuille de route

- **L'historique 30 jours est déjà retiré du mode web** depuis la 0.5.1
  ([market.rs:1280](../src/market.rs:1280)). Il n'y a plus rien à faire sur ce point.
- **L'écriture de `client.json` est déjà atomique** (fichier provisoire puis renommage,
  [model.rs:927](../src/model.rs:927)). Le risque restant est seulement l'écrasement après un chargement raté.
- **L'application ignore les champs inconnus du relevé** : on peut ajouter un bloc de diagnostic sans changer
  `schemaVersion`, et une application plus ancienne lira toujours le relevé.

## Lot A — AHledger : marge sous le plafond du 10 décembre — S

- [market_web.rs:184](../src/market_web.rs:184) espace les requêtes de 2 s, soit 30 par minute au plus : c'est
  exactement le plafond annoncé sans clé. Passer à **2,5 s** (24 par minute). Toutes les requêtes (marchés,
  tableau, historique, noms) passent par ce même fil, donc ce seul réglage suffit.
- Ajuster l'essai réel `ahledger_live` ([market_web.rs:742](../src/market_web.rs:742)) au même délai.
- **Porte après l'échéance** : relancer `ahledger_live` le 10 décembre ou juste après, et consigner le résultat
  dans la note de version. Une échéance tierce ne se constate que par un appel réel.

## Lot B — Protéger `client.json` — S à M

Aujourd'hui ([main.rs:268-272](../src/main.rs:268)), un fichier illisible ou de plus de 6 Mo fait démarrer
l'application avec des données vides, et la sauvegarde automatique l'écrase cinq secondes plus tard
([main.rs:1169-1193](../src/main.rs:1169)).

1. **Mise de côté au chargement raté.** Le fichier est renommé `client.illisible-AAAAMMJJ-HHMMSS.json`
   (heure du PC) avant toute sauvegarde. On garde les trois plus récents. Si le renommage échoue, la
   sauvegarde automatique est **bloquée** pour la session.
2. **Message persistant** dans l'application : ce qui s'est passé, où est le fichier mis de côté.
3. **Sauvegarde seulement après modification.** Toutes les cinq secondes, on sérialise et on compare
   l'empreinte à celle du dernier fichier écrit ; l'écriture et la synchronisation disque ne partent que si
   elle diffère, et sur un fil dédié. La sauvegarde de fermeture reste synchrone.
   - Variante écartée pour cette version : un marqueur de modification posé à chaque changement. Il éviterait
     aussi la sérialisation, mais demande de toucher la centaine d'endroits qui modifient les données ; à
     revoir lors du découpage de `main.rs`.
4. **Tests, dont le chemin d'échec** : fichier corrompu → le fichier mis de côté existe, octets identiques,
   rien n'est écrasé ; fichier trop gros → même résultat ; renommage impossible → aucune écriture ; données
   inchangées → aucune écriture ; données modifiées → une écriture.

## Lot C — Rafraîchissement moins gourmand en vocal — reporté

> **Résultat de la vérification d'entrée : le lot ne peut pas se faire tel quel.** Le son passe par la
> boucle d'affichage. `tick` relaie les trames de micro vers le réseau
> ([main.rs](../src/main.rs), `drain_capture` puis `ClientMessage::Audio`), pousse la voix reçue vers la
> sortie (`ServerMessage::Audio` puis `push_remote`) et fait de même pour la musique. La cadence de 16 ms
> est donc la pompe audio : la ralentir ajouterait du retard et des coupures.
> Le vrai correctif est de sortir cette pompe sur un fil dédié, puis seulement de ralentir l'affichage.
> C'est un changement de structure du vocal, à valider à deux en conditions réelles : il part en 0.5.4,
> avec la reconnexion automatique. Aucun code du lot C n'est livré en 0.5.3.
> Conséquence utile pour le lot B : l'ancienne sauvegarde synchrone toutes les 5 s pouvait elle aussi
> retarder le son ; elle est maintenant hors de ce fil.

Texte d'origine, conservé pour mémoire :

[main.rs:1917-1923](../src/main.rs:1917) redessine toutes les 16 ms dès qu'on est connecté.

1. **Vérification d'entrée, avant de coder** : confirmer que rien de temps réel ne dépend de la cadence de
   `tick` (l'audio passe par ses propres fils ; la boucle ne fait que relever des files de messages). Si un
   traitement en dépend, il est noté ici et le lot est réduit.
2. Cadence proposée : 33 ms quand la fenêtre est au premier plan et qu'un vumètre ou un halo est visible ;
   100 ms au premier plan sinon ; 250 ms quand la fenêtre est en arrière-plan ou réduite (le cas « WoW au
   premier plan »).
3. Les fils qui produisent un événement visible (message de salon, changement de participants) demandent un
   redessin immédiat, pour que le tchat ne paraisse pas en retard.
4. **Mesure avant et après** avec [Mesurer.ps1](../Mesurer.ps1), en vocal, fenêtre en arrière-plan. Référence
   de l'audit : 18,5 % d'un cœur. Le gain est consigné dans la note de version, quel qu'il soit.

## Lot D — Addon 0.5.3 : diagnostic et mise à niveau — S à M

1. **`/taverne diag`**, à la demande du joueur uniquement. Ajoute au relevé un bloc `diag` :
   - version du client (`GetBuildInfo`), `WOW_PROJECT_ID` ;
   - présence de chaque API utilisée ou envisagée : `C_Container`, `C_TradeSkillUI`, `C_AuctionHouse`,
     `C_QuestLog`, `C_Item.GetItemInfo`, `GetItemInfo`, `GetProfessions`, `C_ChatInfo.SendAddonMessage`,
     `C_ChatInfo.RegisterAddonMessagePrefix`, `GetMoney`, `GetInventoryItemDurability`, `GetSavedInstanceInfo` ;
   - addons chargés parmi une liste connue (Questie, Guidelime, RestedXP, ForeverDungeonJournal, Auctionator,
     AHledger, Guildhall, Guildon) ;
   - essai de message d'addon : enregistrement d'un préfixe, envoi d'un message à soi-même, réception ou non
     dans les cinq secondes. Un seul message, hors combat, hors instance.
   Puis l'addon affiche un résumé dans le tchat et propose `/taverne capture` pour écrire le relevé.
   Réalisé dans `LaTaverne.lua` plutôt que dans un nouveau fichier : la liste des fichiers de l'addon est
   écrite en dur à trois endroits de l'empaquetage, qu'il valait mieux ne pas toucher. La liste des addons
   est celle de tous les addons actifs (100 au plus), pas une liste fermée : elle reste sur le PC du joueur.
2. **`GetItemInfo`** ([Economy.lua:15](../addon/LaTaverne/Economy.lua:15)) : essayer `C_Item.GetItemInfo`
   d'abord, l'ancien global ensuite.
3. **Version** : `0.4.0` → `0.5.3` dans [LaTaverne.toc](../addon/LaTaverne/LaTaverne.toc) et
   [LaTaverne.lua:45](../addon/LaTaverne/LaTaverne.lua:45).
4. **Application** : `addon.rs` lit le bloc `diag` s'il est présent, avec des bornes (nombre d'entrées, longueur
   des textes) ; la vue de l'addon affiche un panneau « Diagnostic » avec un bouton « Copier ».
5. **Tests** : `addon/tests` (bloc `diag` produit avec et sans les API) ; tests Rust (relevé avec `diag`, sans
   `diag`, `diag` hors bornes refusé sans rejeter le reste du relevé).
6. Corriger les écarts de documentation relevés par l'audit (512 Kio / 2 Mio dans
   [ADDON-PROTOTYPE.md](ADDON-PROTOTYPE.md), titre de [WOW-EXPERIENCE.md](WOW-EXPERIENCE.md)).

## Lot E — Sources créditées — S

1. Chaque bloc du relevé venant d'un tiers porte sa source : `dungeons.source = "ForeverDungeonJournal"`,
   prix : `"Auctionator"` ou `"Hôtel des ventes"`. L'application l'affiche à côté de la donnée.
2. Une page « Sources et remerciements » dans l'application : AHledger, ForeverDungeonJournal, Auctionator,
   et les bibliothèques déjà listées dans [DEPENDENCIES.md](DEPENDENCIES.md).
3. La même liste dans le [README](../README.md) et une ligne dans la fenêtre de l'addon.
4. Règle écrite dans le README : les addons tiers sont lus s'ils sont installés, jamais recopiés.

## Hors code — Essai du jukebox par le VPS (attend la décision C de l'audit)

Sur le VPS, dans un dossier temporaire : télécharger `yt-dlp`, demander l'adresse du flux audio de trois ou
quatre liens à deux moments différents, sans rien télécharger d'autre, puis supprimer le dossier. Rien n'est
installé durablement, aucun service n'est modifié. Résultat consigné ici ; il décide du contenu jukebox de la
0.5.4. Cet essai n'est pas lancé sans accord explicite.

## Séance en jeu, pour Brice (dix minutes, après installation de l'addon 0.5.3)

1. Se connecter en monde ouvert, hors combat. Taper `/taverne diag`.
2. Ouvrir une fenêtre de métier, puis l'hôtel des ventes si un est proche.
3. Taper `/taverne capture` (l'interface se recharge).
4. Dans l'application : vérifier que le relevé est daté de la minute, ouvrir « Diagnostic », cliquer « Copier »
   et coller le résultat dans la discussion.

## Hors périmètre de la 0.5.3

Calendrier, rappels, Discord, raccourci vocal, reconnexion (0.5.4) ; relevé enrichi, quêtes du groupe,
répertoire des recettes (0.6) ; tout changement côté serveur ; découpage de `main.rs`.

## Vérifications avant publication

- `cargo test --bin la-taverne-native` : tout passe, nouveaux tests compris.
- Tests Lua de `addon/tests`.
- `ahledger_live` lancé une fois à la main.
- Mesure processeur avant et après (lot C).
- Recette à l'écran : corrompre une copie de `client.json` dans un dossier de données d'essai
  (`TAVERNE_NATIVE_DATA`) et constater la mise de côté ; Atelier ouvert cinq minutes sans erreur 429.
- Copie datée avant déploiement, publication sur le canal, note `NOUVEAUTES` ou `CORRECTIF`, commit.
- Après le 10 décembre : relance de `ahledger_live` (porte du lot A).

## Pièges consultés (référence maison)

- `integration-tierce.md` — variante « la dépendance qui expire » : d'où la relance de l'essai réel après le
  10 décembre ; « seul un appel réel fait foi » : d'où `/taverne diag` plutôt que de se fier aux guides tiers.
- `reecriture-de-fichier.md` — écriture atomique déjà en place ; mise de côté par renommage, pas par recopie.
- `filet-non-eprouve.md` — le lot B teste le chemin où le renommage échoue.
- `cadrage-perime.md` — confirmé en pratique : le retrait du 30 jours figurait encore à la feuille de route
  alors qu'il était déjà livré.

## Décisions attendues

1. Feu vert pour les lots A à E ?
2. Lot B : la comparaison d'empreinte toutes les cinq secondes convient-elle, ou préfères-tu attendre le
   découpage de `main.rs` pour un vrai marqueur de modification ?
3. Essai du jukebox sur le VPS : oui ou non ?
