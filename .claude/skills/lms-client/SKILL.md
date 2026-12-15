---
name: lms-client
description: Utiliser pour écrire, relire ou tester la partie LMS de l'appli Calaos Squeeze, lecteur et contrôleur (SlimProto, flux, JSON-RPC, Cometd, menus SlimBrowse, pochettes, réveils, identité du lecteur, découverte, LMS de test en conteneur, squeezelite de référence).
---

# Lecteur et contrôleur LMS : règles et pièges

Principe : l'appli remplace squeezelite et Jive (D-17). Elle est **lecteur** (SlimProto) et
**contrôleur** (JSON-RPC, Cometd), comme SqueezePlay sur la Radio. Tout se prouve sur l'hôte,
contre un vrai LMS en conteneur et par des échanges enregistrés ; la carte n'est pas nécessaire.

Références : [lms.md](../../../docs/software/lms.md), [audio.md](../../../docs/software/audio.md),
[architecture.md](../../../docs/software/architecture.md). Toute commande, tag ou message
utilisé est vérifié contre une source avant d'être codé, jamais de mémoire :
- contrôleur : la doc CLI servie par LMS (`/html/docs/cli-api.html`, chemin à vérifier) ;
- lecteur : `Slim/Networking/Slimproto.pm` dans les sources de LMS (côté serveur) et
  `slimproto.c` dans celles de squeezelite (côté lecteur). La version lue est notée dans la PR.

## Deux protocoles, deux rôles

| | Lecteur (SQ-20, SQ-21) | Contrôleur (SQ-6) |
|---|---|---|
| Protocole | SlimProto, TCP 3483, binaire | JSON-RPC et Cometd, HTTP 9000 |
| Données | flux audio en HTTP, demandé par le serveur | menus, état, pochettes, réveils |
| Crates proposées | `slimproto`, `squeeze-player` | `lms-client` |

- Le contrôleur ne pilote jamais le lecteur local en direct : il passe par LMS, qui pilote le
  lecteur par SlimProto. Seule exception, la sonnerie locale de secours (skill rust-app).
- Les deux rôles partagent le serveur découvert et le playerid ; ils ne partagent pas de
  connexion.

## SlimProto (lecteur)

- Le codage des messages vit dans une crate sans entrée/sortie : octets en entrée, messages
  typés en sortie, et l'inverse. Tests par trames enregistrées contre le conteneur.
- Noms, champs, tailles et ordre des octets : relevés dans `Slimproto.pm` et `slimproto.c`,
  avec un test par message. Un champ dont le sens n'est pas sûr est marqué « à vérifier ».
- La connexion SlimProto, le flux HTTP et le fil audio sont séparés : un serveur lent ne bloque
  jamais la sortie ALSA, et le tampon absorbe les à-coups du réseau.
- Perte de connexion : reconnexion avec délai croissant et plafonné ; ce que devient la lecture
  en cours se calque sur squeezelite, vérifié par un test.

## Contrôleur : transport et Cometd

- JSON-RPC : `POST /jsonrpc.js`, méthode `slim.request`, `params: [playerid, [commande, …]]`.
  Une erreur de commande ne lève pas toujours d'erreur HTTP : vérifier la forme du `result`.
- Cometd sur `/cometd`, en long polling : handshake, connect, abonnements par
  `/slim/subscribe`. Pas de client Cometd maintenu à reprendre : un client minimal, testé.
- Après un nouveau handshake, le `clientId` change et les abonnements sont perdus : se
  réabonner, puis relire l'état complet. Des événements ont été manqués.
- Un abonnement `status` renvoie l'état complet à chaque changement : comparer avant de pousser
  vers l'UI. Désabonner proprement à la fermeture.
- Timeout court sur chaque requête ; aucune requête réseau sur le fil UI.

## SlimBrowse et pochettes

- Menus du serveur (`menu` avec `direct:1`, à vérifier). Le client exécute les actions de chaque
  entrée (`go`, `play`, `add`…), y compris celles héritées du parent via `base`. Aucun plugin
  codé en dur. Tester avec au moins un plugin de radios en plus de la bibliothèque locale.
- Pagination `<début> <nombre>` au défilement ; jamais toute une liste.
- Pochettes réduites côté serveur (suffixe de redimensionnement, à vérifier) aux tailles de l'UI
  à l'échelle courante ; images des plugins par le proxy d'images de LMS (à vérifier). Pas de
  pochette : état `.cover.none` de la SPEC, pas une erreur.

## Identité et découverte

- Le playerid est la MAC annoncée par le lecteur intégré. Fixée par la config ou une option,
  ou dérivée au premier démarrage puis gardée : SQ-1 tranche. Jamais devinée à partir de
  l'interface réseau active à chaque lancement, sinon LMS voit un nouveau lecteur.
- Le nom vient de la config et peut changer depuis LMS : le lire, le garder, ne pas le figer.
- Découverte : diffusion UDP sur le port 3483, format de la réponse à vérifier dans
  `Slimproto.pm` ou le module de découverte de LMS. Une option peut imposer le serveur.

## Réveils et volume

- `alarms`, `alarm add|update|delete` et préférences d'alarme du lecteur, à vérifier sur le
  serveur de test. Chaque changement reçu est recopié vers le réveil local
  ([reveil.md](../../../docs/software/reveil.md)).
- La molette envoie `mixer volume +N` / `-N` ; regrouper les crans rapides. Le gain reçu par
  SlimProto est appliqué par le lecteur ; l'affichage suit la valeur de l'abonnement.

## Tests

- LMS en conteneur (image communautaire, nom exact à vérifier, par exemple
  `lmscommunity/lyrionmusicserver`), en `-u uid:gid`, données dans `scratch/<ID>/`, petite
  bibliothèque de fichiers libres en fixture. Conteneur arrêté par son id, jamais par image.
- Un lecteur doit exister : squeezelite de référence avec sortie nulle tant que SQ-20 n'est pas
  mergée, puis le lecteur de l'appli vers une sortie fichier. squeezelite reste la référence
  pour comparer le comportement et la synchro, jamais une dépendance de l'image.
- Échanges enregistrés (JSON, trames SlimProto) rejoués par les tests unitaires, sans conteneur.
- Cas obligatoires : serveur absent au démarrage, serveur qui disparaît puis revient, réponse
  partielle d'un plugin, liste vide, pochette absente, caractères non ASCII, flux qui s'arrête.
