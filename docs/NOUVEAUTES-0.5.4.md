# La Taverne 0.5.4 — sorties et vocal

Date : 14 novembre 2026. État : **code modifié dans l'arbre de travail, version passée à 0.5.4. Rien n'est
publié ni commité, le serveur n'est pas redéployé.** La 0.5.3 n'ayant jamais été publiée, la 0.5.4 la
contient : voir [NOUVEAUTES-0.5.3.md](NOUVEAUTES-0.5.3.md).

Palier de risque : 🟡 Standard pour le calendrier et le raccourci ; la reconnexion touche au vocal et n'a pas
pu être essayée en conditions réelles (voir « À essayer »).

## Ce qui change

### Calendrier

1. **Actualisation automatique.** Le calendrier du groupe se recharge seul chaque minute dès qu'un serveur et
   un code sont renseignés, que la page soit ouverte ou non. Après un échec, l'essai suivant attend cinq
   minutes. Une actualisation ne ferme plus le formulaire « Nouvelle sortie » en cours de saisie.
2. **Inscriptions sans faux conflit.** Deux amis qui s'inscrivent en même temps ne se rejettent plus : seule
   l'annulation exige d'avoir vu le dernier état. La limite par rôle reste vérifiée sous le même verrou.
   *Ce point prend effet côté groupe quand le serveur est redéployé ; le carnet local en profite déjà.*
3. **Rappels.** Une heure puis un quart d'heure avant une sortie que vous organisez ou à laquelle vous êtes
   inscrit : annonce dans la fenêtre pendant deux minutes, son, et clignotement dans la barre des tâches.
   Application lancée dix minutes avant : un seul rappel. Carnet local et calendrier du groupe sont couverts.
   Pas de notification Windows « toast » : elle demanderait d'enregistrer l'application auprès de Windows.

### Serveur : annonces Discord (facultatif)

4. Si `TAVERNE_DISCORD_WEBHOOK` est renseigné sur le serveur, celui-ci annonce une nouvelle sortie, une
   annulation et les deux rappels. Les heures utilisent le format `<t:…>` de Discord, affiché dans le fuseau de
   chaque lecteur. Seules les adresses `https://discord.com/api/webhooks/…` sont acceptées ; aucun texte ne peut
   mentionner quelqu'un ; l'adresse n'est jamais écrite dans les journaux ni transmise aux clients. Un échec
   d'annonce n'annule jamais une modification du calendrier.

### Vocal

5. **Raccourci du micro : « Laisser la touche au jeu ».** Nouveau mode facultatif où la touche est observée et
   non réservée : WoW la reçoit aussi. Il permet les boutons de souris (milieu, latéraux 1 et 2) et une touche
   seule sans Ctrl ni Alt. Les modificateurs doivent correspondre exactement (Ctrl+V ne compte pas pour V).
   Le mode réservé d'origine reste le réglage par défaut et n'est pas modifié.
6. **Retour automatique dans le salon.** Après une perte de connexion imprévue : son d'alerte, puis nouvelles
   tentatives à 1, 2, 5, 10 s, puis toutes les 30 s pendant dix minutes environ. Le bouton du salon devient
   « Arrêter les tentatives ». Pas de nouvelle tentative après un refus du serveur, une exclusion ou une
   ouverture de la même session ailleurs.
7. **Départ plus propre.** En quittant un salon, la session a jusqu'à 0,8 s pour prévenir le serveur média,
   au lieu de 0,1 s, afin de ne pas laisser de participant fantôme.

## Ce qui n'est pas dans cette version

- **Pompe audio sur un fil dédié et affichage ralenti** (ancien lot C). C'est une réécriture du chemin de la
  voix, qui ne se valide qu'à deux en vocal réel. À faire seule, dans une version à part, après les essais de
  celle-ci, pour qu'un éventuel défaut soit attribuable.
- Périphériques audio (repli, suivi du périphérique par défaut) : action 7 de l'audit, non commencée.
- Essai du jukebox par le VPS : toujours en attente d'un accord explicite.

## Fichiers modifiés (en plus de ceux de la 0.5.3)

- `src/adventures.rs`, `src/ui_calendar.rs`, `src/addon_view.rs`, `src/main.rs` : calendrier et rappels.
- `server/announce.rs` (nouveau), `server/api.rs`, `server/api.env.example`, `src/bin/taverne-api.rs`.
- `src/hotkey.rs`, `src/model.rs` : raccourci observé.
- `src/network.rs` : délai de départ.

## Vérifications faites

- Client : `cargo test --bin la-taverne-native` — 188 réussis, 0 échec, 5 ignorés.
- Serveur : `cargo test --bin taverne-api` — 21 réussis, 0 échec, 3 ignorés, dont le test existant de
  concurrence sur la dernière place d'un rôle, complété par l'inscription simultanée à un autre rôle.
- Nouveaux tests : rappels (seuils, démarrage tardif, étranger, annulation) ; inscriptions et annulation avec
  révision périmée ; messages Discord (heure, texte neutralisé) et validation de l'adresse ; raccourci observé
  (souris, touche seule, modificateurs exacts, relecture des préférences) ; délais et motifs de reconnexion.

## Construction du 14 novembre 2026

- `dist/La-Taverne-Native-0.5.4/la-taverne-native.exe`, 224 064 512 octets, SHA-256 `9ef569d6…ba672c`,
  construit par `Construire.ps1 -Offline` avec le serveur et le canal du groupe. Non signé, non publié.
- Mode de capture de l'application dans un dossier de données vide : les 35 vues sont produites, la version
  affichée est 0.5.4, le calendrier et la page « Ma voix » s'affichent normalement. La case « Laisser la
  touche au jeu » est dans une section repliée et n'a pas été vue.

## À essayer (rien de ceci n'a été vu en conditions réelles)

1. **Raccourci observé, WoW au premier plan** : bouton latéral de souris en bascule, puis en « maintenir pour
   parler ». Vérifier que WoW reçoit toujours la touche.
2. **Reconnexion** : couper le Wi-Fi vingt secondes en vocal, vérifier le son d'alerte, le retour seul dans
   le salon et la reprise de la voix. Vérifier qu'« Arrêter les tentatives » arrête bien.
3. **Départ** : quitter un salon à deux et vérifier que l'autre ne voit pas de participant fantôme.
4. **Rappel** : créer une sortie dans le carnet local à plus d'une heure, ou attendre un seuil.
5. **Serveur** : redéploiement, puis deux inscriptions simultanées ; création d'un webhook Discord et d'une
   sortie de test.

## Pièges consultés (référence maison)

- `concurrence-lock.md` — la limite par rôle est vérifiée sous le verrou du calendrier ; le test serveur
  lance deux inscriptions concurrentes au lieu de relire le code.
- `date-tz.md` — heures Discord en `<t:…>` (fuseau du lecteur) ; rappels calculés en secondes Unix.
- `integration-tierce.md` — variante « câblée mais jamais appelée » : les annonces Discord ne sont **pas**
  éprouvées contre Discord. Mode de défaillance aujourd'hui : sans webhook, rien n'est envoyé ; avec un
  webhook erroné, le serveur refuse de démarrer ; si Discord refuse, une ligne dans le journal du serveur.
- `filet-non-eprouve.md` — la reconnexion a ses règles testées (délais, motifs), pas son comportement réel.
