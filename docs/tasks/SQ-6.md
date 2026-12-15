---
id: SQ-6
feature: prototype-a
repos: [calaos-squeeze]
branch: sq-6-client-lms
base: main
depends: [SQ-2]
agent: implementer
complexity: high
review: [reviewer]
skills: [lms-client, rust-app, docker-builds]
mutation: true
status: todo
---

# SQ-6 — Client LMS sans UI

## Contexte
L'appli est à la fois le lecteur et le contrôleur, comme la Squeezebox Radio (D-17). Côté
contrôleur, elle pilote son propre lecteur à travers LMS. Le client se compose de trois
parties :

- l'état en temps réel, reçu par Cometd ;
- les commandes, envoyées en JSON-RPC ;
- les menus, fournis par le serveur (SlimBrowse). Les plugins Qobuz, Spotify ou radios
  apparaissent ainsi sans code spécifique.

Cette tâche livre le client seul, sans UI : la crate `lms-client`, testable sur l'hôte contre
un vrai LMS en conteneur. Le lecteur intégré arrive avec SQ-20. D'ici là, le banc utilise un
squeezelite de référence, pour les tests seulement.

## Contrat
- Protocoles, requêtes utilisées, format des menus : `../software/lms.md`.
- Frontières du client, modèle de fils, API exposée à l'UI, crates :
  `../software/architecture.md` (fixé par SQ-1).

En extrait :

- JSON-RPC : `POST /jsonrpc.js`, méthode `slim.request`, avec en paramètres l'identifiant du
  lecteur et la commande.
- Cometd : endpoint `/cometd`, abonnements par `/slim/subscribe`, au format de SqueezePlay.
- Identifiant du lecteur : l'adresse MAC annoncée par le lecteur intégré. Elle est lue dans
  la config (D-15). Le client la reçoit à la construction et ne la calcule pas.

## Travail attendu
1. Trouver le serveur par découverte UDP sur le port 3483 (format de SqueezePlay), ou par
   l'adresse donnée dans la config ou en option de lancement.
2. Gérer la session Cometd :
   - handshake, puis connect en long polling ;
   - abonnements à `serverstatus` et au statut du lecteur local ;
   - réabonnement après une coupure, avec un délai croissant.
3. Envoyer les commandes JSON-RPC :
   - lecture, pause, suivant, précédent ;
   - volume et position ;
   - file d'attente : lire, déplacer, supprimer ;
   - réveils (lister, créer, modifier, supprimer), qui serviront à SQ-8.
4. Naviguer dans SlimBrowse :
   - requête de menu du lecteur ;
   - actions `go`, `do`, `play`, `add`, `more`, avec fusion des actions de base ;
   - pagination et recherche par saisie ;
   - un modèle de données neutre, exposé à l'UI.
5. Télécharger les pochettes à la taille demandée au serveur, hors du fil appelant, avec un
   cache dans le dossier de données (`/data` sur la carte, `$XDG_DATA_HOME` sur un bureau).
6. Rendre toute l'API publique asynchrone (messages ou callbacks) : aucune méthode ne bloque
   l'appelant.
7. Monter un banc de test lancé par `bin/test`, dont les conteneurs portent un label de
   tâche :
   - LMS en conteneur (image `lmscommunity/lyrionmusicserver`) ;
   - un squeezelite de référence avec sortie nulle, MAC fixée par le test, jusqu'à ce que
     SQ-20 fournisse le lecteur intégré ; il n'entre jamais dans l'image ;
   - une petite bibliothèque de fichiers FLAC générés et tagués.

## Hors périmètre
- Le lecteur SlimProto (SQ-20), l'UI (SQ-7) et le réveil local (SQ-8).
- Plusieurs lecteurs, la synchronisation de groupes, les comptes mysqueezebox.

## Critères de fin
- `bin/test` lance deux séries de tests : les tests unitaires, sur des réponses enregistrées,
  et les tests d'intégration contre le LMS en conteneur. Les conteneurs sont ensuite
  nettoyés par label.
- Chaque invariant ci-dessous est couvert par au moins un test nommé.
- La couverture de la crate atteint le seuil fixé par SQ-1 ; `bin/verify` passe les mutants.
- `bin/build` compile le client pour l'hôte, aarch64 et armv7 hard-float.

## Tests attendus
- Unitaires :
  - décodage des réponses `status` et `menu` ;
  - fusion des actions SlimBrowse ;
  - appariement des identifiants de requête ;
  - calcul des délais de reconnexion ;
  - identifiant du lecteur pris dans la config, et refus d'une MAC mal formée.
- Intégration :
  - connexion ;
  - lecture d'un fichier ;
  - changement de volume reçu par Cometd ;
  - LMS relancé avec `docker restart`, puis reprise ;
  - menu racine non vide.
- Commandes : `bin/test .wt/SQ-6-calaos-squeeze`, ou
  `bin/test .wt/SQ-6-calaos-squeeze <test>` pour un seul test.

## Invariants à protéger
1. Après une coupure de la connexion Cometd (serveur relancé, ou réseau coupé puis rétabli),
   le client se réabonne. L'état publié redevient celui du serveur sans action de
   l'appelant.
2. Toute commande vise le lecteur local, identifié par la MAC configurée. Aucune ne part vers
   un autre lecteur. Aucune ne part sans identifiant quand la commande en exige un.
3. Aucun appel de l'API publique ne bloque : les entrées/sorties réseau tournent hors du fil
   appelant.
4. Une réponse qui arrive après l'annulation ou le remplacement de sa requête, par exemple
   pendant une navigation rapide dans les menus, ne modifie pas l'état courant.
5. Une entrée SlimBrowse inconnue ou mal formée est ignorée et journalisée. Le client ne
   s'arrête pas.
6. Les délais de reconnexion croissent jusqu'à un plafond, et repartent de zéro après un
   succès.

## Références
- `../software/lms.md`, `../software/architecture.md`, `../DECISIONS.md` (D-15, D-17, D-18)
- Skills `lms-client`, `rust-app`
- Documentation CLI de LMS, servie par le serveur : Aide, puis Informations techniques
- Image Docker : `lmscommunity/lyrionmusicserver`
