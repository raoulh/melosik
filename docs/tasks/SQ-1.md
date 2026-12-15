---
id: SQ-1
feature: prototype-a
repos: [calaos-squeeze]
branch: sq-1-contrat-logiciel
base: main
depends: []
agent: implementer
complexity: high
review: [reviewer]
skills: [rust-app, slint-ui, lms-client, luckfox-bsp]
mutation: false
status: todo
---

# SQ-1 — Contrat logiciel : crates, config, UI adaptable, tests

## Contexte
Il n'y a encore aucun code. L'humain a fixé cinq exigences (D-14 à D-18) :

- l'appli est en Rust ;
- elle tourne sur tout Linux, le spécifique à la carte passant par la config ;
- l'UI s'adapte à la taille de l'écran ;
- l'appli remplace squeezelite et Jive ;
- tout le code est testé en CI.

Toutes les tâches de code ont besoin du même découpage, des mêmes frontières et de la même
stratégie de test avant la première ligne. Ce sont la chaîne de build, le lecteur, le client
LMS, la couche matérielle, l'UI et le réveil. Le contrat doit tenir sur la Pico Ultra W
(RV1106G3, un cœur A7, 256 Mo), sur la Lyra Ultra W (RK3506B, trois cœurs, 512 Mo) et sur un
poste Linux de développement.

## Contrat
- Exigences : `../DECISIONS.md`, D-14 à D-18.
- Structure proposée et questions ouvertes : `../software/architecture.md`, que cette tâche
  transforme en contrat.
- Règles de rendu sans GPU : `../design/ui/SPEC.md`, section 5.

## Travail attendu
1. Réécrire `docs/software/architecture.md` en contrat. Chaque point de la section « À
   trancher dans SQ-1 » reçoit un choix et sa raison en une ligne. Le document fixe :
   - les crates, leurs dépendances autorisées (un graphe sans cycle, la logique ne dépendant
     d'aucun adaptateur) et l'API publique de chacune, en signatures ou en messages ;
   - le modèle de fils : fil UI, runtime réseau, fil audio, fil des pochettes, et les canaux
     entre eux ;
   - la frontière lecteur / contrôleur, et le partage de la sortie audio avec la sonnerie
     locale ;
   - les données persistantes : réglages, réveils locaux, identité du lecteur, cache des
     pochettes. Pour chacune, le format, l'emplacement sur la carte et sur un bureau, et
     l'écriture sûre en cas de coupure ;
   - la journalisation et les mesures : temps de démarrage, images par seconde, sous-débits
     audio.
2. Écrire `docs/software/config.md` : le schéma complet du fichier de config et des options de
   lancement, les valeurs par défaut, les emplacements, la règle « section absente, fonction
   désactivée », les messages d'erreur, et la correspondance avec les options de squeezelite
   reprises. Y joindre deux exemples, un bureau sans matériel et la carte du boîtier A
   (valeurs marquées « à relever par SQ-17 »).
3. Écrire `docs/software/tests.md` : les niveaux de test, ce que la CI lance et dans quel
   ordre, le seuil de couverture proposé et la liste des exclusions admises, les crates à
   mutants, et les tailles d'écran des captures.
4. Comparer en une page, dans `architecture.md`, les bibliothèques candidates pour le
   décodage, ALSA, HTTP, Cometd, evdev et GPIO. Critères : licence compatible avec celle de
   Slint retenue, maturité, support armv7, codecs couverts, taille. Ce qui n'est pas vérifié
   est marqué « à vérifier ».
5. Mettre à jour `../../src/README.md` avec l'arborescence retenue.
6. Dans la description de la PR, poser à l'humain des questions fermées :
   - réveil A ou B ;
   - égalisation dans le lecteur ou par CamillaDSP ;
   - seuil de couverture ;
   - options de squeezelite à reprendre ;
   - licence du projet.

   Après sa réponse, inscrire les décisions dans `docs/DECISIONS.md` : date, choix, raison.

## Hors périmètre
- Code, conteneurs, et toute modification de `bin/` : c'est SQ-2.
- Le format des requêtes LMS (SQ-6), les messages SlimProto (SQ-20), la logique du réveil
  (SQ-8). Le contrat fixe les frontières, pas les implémentations.
- Les maquettes d'une disposition bandeau : plus tard, par ui-designer.

## Critères de fin
- `architecture.md`, `config.md` et `tests.md` couvrent les points 1 à 4, et chaque choix a
  sa raison.
- Aucun élément du contrat n'impose du code propre à Rockchip hors de `src/system/` (D-15).
- Les tailles de l'UI passent toutes par le thème et l'échelle (D-16).
- Les décisions de l'humain sont inscrites dans `docs/DECISIONS.md`.
- Les fiches SQ-2, SQ-6, SQ-7, SQ-8, SQ-20 et SQ-22 restent cohérentes avec le contrat.
  Sinon, les écarts sont listés dans POINTS REMONTÉS.

## Tests attendus
Pas de code dans cette tâche. `bin/test .wt/SQ-1-calaos-squeeze` reste vert : liens de la
doc, page concept, plans de `hw/`.

## Références
- `../software/architecture.md`, `../software/README.md`, `../software/lms.md`,
  `../software/audio.md`, `../software/reveil.md`, `../software/systeme.md`,
  `../software/ui.md`
- `../design/ui/SPEC.md` ; boîtier B (bandeau 1280×400) : `../hardware/boitier-a.md`,
  section « Boîtiers B et C »
- Slint, backends et rendus :
  https://docs.slint.dev/latest/docs/slint/guide/backends-and-renderers/backends_and_renderers/
- Lecteur de référence : squeezelite, https://github.com/ralph-irving/squeezelite
- Protocole lecteur côté serveur : code de LMS, https://github.com/LMS-Community/slimserver
  (`Slim/Networking/Slimproto.pm`)
