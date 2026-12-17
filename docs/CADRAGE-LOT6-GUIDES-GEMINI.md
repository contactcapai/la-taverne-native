# Lot 6 — Guides pour tous avec Gemini

Suite du tri du 16 décembre 2026 (`PISTES-2026-12.md` §6). Travail sur place, sans commit, sans publication,
sans mise en ligne. **Aucun appel à Gemini n'a été fait : la clé n'est pas sur ce PC.**

## Fait

**Le moteur n'est plus taillé pour un paladin forgeron** ([server/grimoire_guide.rs](../server/grimoire_guide.rs))
- La spé n'est plus figée sur « protection » : le serveur liste les spés classées pour la classe et la faction
  du personnage (`GET /v1/grimoire/specs/{personnage}`), l'application les propose.
- Les pièces à fabriquer valent pour tous les métiers (forge, cuir, couture, ingénierie…), selon le niveau de
  métier du personnage, plus seulement pour la forge.
- Le bloc « Grand gardien » (plaques de tank vendues en Durotar) ne sort que pour un guerrier ou paladin
  protection de la Horde qui a la forge.

**La demande libre, ordonnée par Gemini** ([server/grimoire_api.rs](../server/grimoire_api.rs))
- `POST /v1/grimoire/polestar/{personnage}/ask` avec la spé et une demande de 400 caractères au plus.
- Le moteur calcule d'abord toutes les étapes possibles. Gemini reçoit ce dossier **en un seul appel** et ne
  peut que **choisir des étapes, les ordonner et y ajouter un conseil court**. Une réponse qui nomme une étape
  inexistante, ou deux fois la même, est refusée en entier. Les quêtes, objets et lieux restent ceux du moteur.
- Le dossier envoyé à Google : classe, spé, niveau, faction, métiers, étapes possibles. **Ni nom de
  personnage, ni nom de joueur, ni identifiant du relevé.**
- Limites : 5 demandes par personnage et par jour, 60 pour tout le groupe. Elles repartent de zéro si le
  serveur redémarre.
- Clé lue sur le serveur dans `GEMINI_API_KEY` ; modèle dans `GEMINI_MODEL` (`gemini-flash-latest` par
  défaut, **nom non vérifié** auprès de Google). Sans clé, le guide sans demande marche comme avant.

**Dans l'application** (onglet Guides de la fiche)
- Choix de la spé quand il y en a plusieurs, champ de demande quand l'assistant est branché.
- Chaque guide gardé retient la spé, la demande et la réponse de Gemini : l'historique des 20 derniers guides
  se relit sans rien repayer.

## Vérifié, et pas vérifié

- 41 tests du serveur et 239 de l'application au vert, dont : contrôle de la réponse de l'assistant, dossier
  sans nom, limites par jour.
- **Pas vérifié** : un vrai appel à Gemini (forme de la requête écrite de mémoire), un vrai guide généré pour
  une autre classe que le paladin, l'onglet Guides à l'écran (le banc de captures n'a pas de Grimoire).

## Ce qui manque pour que ça serve aux amis

1. **L'accès.** Le Grimoire n'accepte qu'une clé personnelle, celle de Brice. Tant qu'un ami n'a pas d'accès
   (piste B4 : une clé par joueur, ou le code du groupe avec des relevés privés par défaut), il ne peut ni
   envoyer son relevé ni générer de guide. C'est un choix à faire par Brice.
2. **Les données d'équipement des autres classes.** Les classements viennent de GearQuest, ingérés classe par
   classe (`grimoire ingerer --classes …`). À lancer pour les classes du groupe ; ForeverDB peut compléter.
3. **La clé Gemini** dans `C:\ClesPrivees\gemini.env` (`GEMINI_API_KEY=…`), puis sur le serveur.
4. **Prévenir les amis** qu'une demande envoie leur classe, niveau et métiers à Google.
5. Un vrai fil de discussion (plusieurs échanges sur le même guide) : aujourd'hui, une demande donne un guide.
