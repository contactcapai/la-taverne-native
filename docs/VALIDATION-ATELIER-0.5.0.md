# Validation de l’Atelier 0.5.0

Contrôles effectués le 13 novembre 2026 sur les modules Rust intégrés, avec des données entièrement synthétiques. Les essais ci-dessous n’utilisent aucun profil de joueur, aucune sauvegarde WoW réelle et aucun microphone. Ce rapport couvre les tests automatisés et le rendu egui sans GPU ; les captures du client complet constituent un contrôle visuel complémentaire.

## Résultats exécutés

| Contrôle | Résultat | Preuve |
|---|---|---|
| Compilation release du client et de `atelier-check` | Réussie, avec avertissements du compilateur | `server/runtime/atelier-integration/build-client.log` |
| Compilation de la finition visuelle finale | Réussie ; interface native, sans nouvelle dépendance | `server/runtime/atelier-polish/build.log` |
| Tests du binaire de contrôle | 62 réussis, aucun échec | `server/runtime/atelier-integration/tests-final.log` |
| Tests du client après filtrage explicite des contrôles concernés | 149 réussis, aucun échec ; 4 ignorés et 16 filtrés | Même journal |
| Cinq profils synthétiques rendus par le code de production | 50 assertions réussies, cinq codes de sortie 0 | `server/runtime/atelier-integration/qa/results/summary.json` |
| Sources audio et mise à jour protégées | Dix fichiers identiques octet pour octet à la référence | `server/runtime/atelier-integration/qa/protected-check.json` |

Les deux binaires partagent certaines unités de test : les 211 exécutions réussies ne représentent pas 211 tests différents. Les 50 assertions des profils sont distinctes de ces exécutions unitaires. Les deux derniers tests par binaire vérifient qu'un marché local reste accessible après le retrait de ses sources tant que son historique existe.

Le binaire `atelier-check.exe` utilisé pour les profils a pour SHA-256 :

```text
A69B9D3E335B598DA59EBEA088FF81F4D33D51CD34F3D70A955A54508D53092F
```

Les cinq profils et les 50 assertions ont été exécutés de nouveau après la finition visuelle intégrant `atelier_style` : tous réussissent. Les mesures ci-dessous et cette empreinte correspondent à cette dernière passe. Les résultats et le rapport précédents restent conservés dans `server/runtime/atelier-integration/qa/history/before-style-20261113T164442Z` ; les contrôles de données et leurs critères n'ont pas été remplacés par de simples essais visuels.

## Profils et intégrité des données

Le diagnostic charge les modules `workshop`, `market`, `addon` et `model` de production. Il refuse les profils dépourvus de marqueur synthétique ou de personnages `Player-QA-*`, valide les snapshots, puis copie uniquement les fichiers de test dans un répertoire d’exécution isolé. `TAVERNE_NATIVE_DATA` désigne cette copie et `TAVERNE_NATIVE_RENDER_CHECK` désactive les requêtes web et la persistance de l’historique. Il ne démarre pas le client vocal.

| Profil | Assertions | Résultat observé |
|---|---:|---|
| `legacy-overlap` | 14 | Deux plans `local:…:10` et `api:10`, trois favoris dont un orphelin conservés. Besoin de 11 composants, stock du marché choisi 5, manque 6. Les 100 composants d’un autre marché ne sont pas ajoutés. Prix unitaire 1 250 pc, valeur des matières 13 750 pc, achats manquants 7 500 pc. |
| `catalogue-10000` | 12 | Vingt sources de 500 recettes : 10 000 entrées présentes. La recherche `elixir` retrouve les noms accentués, la recherche `10000` retrouve exactement une recette, une recherche absente ne renvoie rien. |
| `stale-observations` | 8 | Relevés de 26 heures : stock déclaré inconnu ; les prix des besoins sont `null` dans le diagnostic. Leur absence n’est pas transformée en prix gratuit. |
| `corrupt-legacy` | 8 | JSON tronqué : session en lecture seule, octets du fichier initial conservés. |
| `invalid-zero-quantity` | 8 | Plan contenant une quantité nulle : document refusé en lecture seule et conservé. Aucun calcul gratuit n’est accepté à partir de ce plan. |

Pour chaque profil, le fichier `atelier.json` reste identique avant et après les rendus ; le profil source reste également inchangé. Aucun fichier d’historique de marché n’est créé en mode diagnostic. Les empreintes avant/après et tous les contrôles figurent dans les JSON individuels de `qa/results`.

Le schéma enregistré de l’Atelier reste compatible : plans, favoris, prix et libellé de marché. Il n’y a pas de conversion destructive. Les noms de recettes et composants sont validés en caractères pour conserver les données accentuées. Les marchés locaux restent leurs libellés exacts ; aucun identifiant web n’en est déduit automatiquement.

## Catalogue volumineux et caches

Le test de 10 000 recettes utilise une zone egui de **1 366 × 620 points**. Après la première construction, 100 frames identiques sont exécutées, puis les cinq destinations Artisanat, Courses, AH, Favoris et Données sont rendues. La page de chargement des artisans appartient au client complet et n’est pas couverte par ce diagnostic isolé.

| Mesure sur Artisanat, 10 000 recettes | Valeur observée |
|---|---:|
| Première frame, construction et layout | 32,899 ms |
| Première frame avec tessellation CPU | 33,189 ms |
| Layout médian des 100 frames suivantes | 0,173 ms |
| Layout au 95e percentile | 0,213 ms |
| Layout maximal de ces 100 frames | 0,345 ms |
| Maximum de primitives egui de haut niveau (`shapes`) | 197 |
| Génération du catalogue, avant/après les 100 frames | 1 / 1 |

Le changement de révision des sources reconstruit le catalogue, puis une modification d’`ExtrasCache` le reconstruit à nouveau. Une écriture identique dans `ExtrasCache` conserve la génération. Ces contrôles passent sur les cinq profils. Les listes de recettes utilisent `show_rows` ; les 10 000 recettes ne produisent pas 10 000 lignes dessinées par frame.

Ces chiffres décrivent cette exécution locale, sans rendu GPU, et le coût du layout après mise en cache. Ils ne mesurent ni la consommation RAM, ni la latence HTTP, ni les performances de tous les ordinateurs. Les 100 frames chronométrées concernent Artisanat, pas un historique AH de 100 000 points.

L’historique local possède un test séparé de réduction d’une série de 100 000 observations à 600 points maximum, en conservant les extrêmes et les extrémités. Les indices des relevés et les séries locales sont mis en cache ; le tri complet et la construction de la série ne se répètent pas à chaque frame.

## Marchés, historique et limites de conservation

Les tests et la revue de code couvrent :

- la séparation des marchés, objets, sources et dates dans l’historique local ;
- la déduplication d’un même relevé, avec remplacement explicite d’une valeur au même instant ;
- le rejet d’un flux marqué AHledger dans l’historique des observations locales ;
- les limites de 30 jours, 100 000 observations et 20 Mio, les écritures atomiques, les documents corrompus préservés et les erreurs de sauvegarde ;
- l’élagage au chargement et périodiquement, ainsi que la confirmation de sauvegarde à la fermeture avec délai borné ;
- la réduction graphique bornée et la conservation des lacunes et des données absentes ;
- les identifiants marché/objet/période attendus dans les réponses web, les réponses tronquées et les nombres de lignes incohérents ;
- le calcul du TTL à partir de `Cache-Control` et `Age`, le refus de conserver `no-store`/`no-cache`, l’expiration et les délais `Retry-After` longs ou exprimés en date HTTP.

La revue a vérifié que `MarketPanel.poll()` est appelé même lorsque l’Atelier est fermé. Les données web expirées et les copies de prix destinées aux listes sont évincées. Les réponses d’une sélection antérieure ne remplacent pas la sélection courante. Les observations addon continuent d’être transmises à l’historique hors de la page AH.

Les relevés actuels restent regroupés par identifiant d’objet : ils ne distinguent pas toutes les variantes. Cette limite est affichée dans l’interface. Les quantités fournies sont des unités proposées à la vente ; aucune vente réalisée n’est déduite d’un prix ou d’une quantité proposée.

## Limites environnementales et essais non réalisés

La tentative de suite générale a rencontré des échecs d’intégration. Une connexion TCP indépendante vers `127.0.0.1` a reproduit un refus Windows **WinError 10013 / PermissionError**. Quinze tests nécessitant le réseau local ont ensuite été filtrés, sans modifier leur code. Un seizième test de raccourci Windows a également été filtré ; il avait échoué mais sa cause précise n’a pas été établie avant l’interruption de la première suite. Il ne faut pas attribuer automatiquement cet échec au réseau ou à un défaut du raccourci.

La liste exacte est conservée dans `server/runtime/atelier-integration/blocked-loopback-tests.json`, et la première tentative dans `tests-all-loopback-attempt.log`. Les quatre tests déjà ignorés concernent Windows Credential Manager, l’accès public Wowhead, LiveKit voix/jukebox et YouTube avec LiveKit.

Les essais HTTPS vers `api.ahledger.com` ont échoué sur la résolution DNS dans cet environnement. Les formats de réponses sont vérifiés sur des données synthétiques, conformément à la documentation du fournisseur. **Le service AHledger en direct n’est donc pas validé ici.** Le chargement des marchés, des prix et d’une série réelle reste à vérifier depuis un PC disposant de cet accès.

Aucun essai de microphone, de conversation entre deux clients, de raccourci clavier global, de WoW réel ou d’installation d’une mise à jour n’a été effectué pour ce rapport. Les dix fichiers protégés incluent le moteur audio, son interface, le client LiveKit, le raccourci et les composants de mise à jour. Leur identité binaire prouve l’absence de modification de ces sources ; elle ne remplace pas une validation fonctionnelle complète. La revue de `main.rs` confirme que le tick de l’application reste exécuté avant le dessin de l’Atelier.

## Contrôle visuel du client complet

Le binaire final a produit 35 captures à **1 366 × 768** et 35 à **940 × 640**.
Les rapports `renders-1366x768/render-report.json` et
`renders-940x640/render-report.json`, dans `server/runtime/atelier-integration`,
confirment des profils synthétiques sans réseau ni microphone. Les pages
Artisanat, Courses, AH, Favoris, Données et Artisans, ainsi que le salon, ont
été contrôlées visuellement. Les dernières captures Artisanat/Courses/AH ont
été revues aux deux tailles après correction des débordements.

La fiche recette reste dans sa colonne et conserve son bouton d'ajout. À petite
taille, son corps défile indépendamment du budget. Le détail AH prend toute la
largeur disponible avec un retour à la liste ; son graphique reste visible.
L'aperçu AH ne contient que le point fourni par le relevé synthétique existant :
aucun historique de démonstration supplémentaire n'a été fabriqué.

La finition visuelle utilise des pictogrammes vectoriels, une sélection dorée,
des lignes alternées et des panneaux contrastés. Les espacements entre les
libellés et les quantités ont été ajustés après inspection. L'aperçu Favoris
réutilise la recette synthétique déjà présente pour contrôler une carte remplie.
Le détail des changements est dans `FINITIONS-ATELIER-0.5.0.md`.

## Reproduction des profils

Depuis `rust-native`, après compilation du diagnostic :

```powershell
python server/runtime/atelier-integration/qa/generate_fixtures.py
& server/runtime/atelier-integration/qa/run-fixtures.ps1 -Executable target/release/atelier-check.exe
python server/runtime/atelier-integration/qa/check_protected.py
```

Le générateur réécrit uniquement ses profils synthétiques. Le lanceur produit des rapports JSON et des codes de sortie, plus le SHA-256 de l’exécutable utilisé. Le répertoire `qa/runs` conserve les copies isolées. Les résultats sont consultables dans `server/runtime/atelier-integration/qa/results`.
