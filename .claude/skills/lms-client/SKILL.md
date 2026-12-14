---
name: lms-client
description: Utiliser pour écrire, relire ou tester le client Lyrion Music Server de Calaos Squeeze (JSON-RPC, Cometd, menus SlimBrowse, pochettes, réveils, identité du lecteur squeezelite, LMS de test en conteneur).
---

# Client LMS : règles et pièges

Principe : le client se prouve sur l'hôte, contre un vrai LMS en conteneur et par des réponses
enregistrées. La carte n'est pas nécessaire ; ce qui en dépend (réseau Wi-Fi, charge CPU) est
livré avec un protocole de validation pour l'humain.

Référence : [docs/software/lms.md](../../../docs/software/lms.md). La documentation de la CLI
est servie par LMS lui-même (chemin `/html/docs/cli-api.html`, à vérifier) : la lire sur le
serveur de test plutôt que de se fier à sa mémoire. Toute commande ou tag utilisé est vérifié
contre ce serveur avant d'être codé.

## Transport

- JSON-RPC : `POST /jsonrpc.js` sur le port HTTP du serveur (9000 par défaut), méthode
  `slim.request`, `params: [playerid, [commande, arguments…]]`. Une erreur de commande ne lève
  pas toujours d'erreur HTTP : vérifier la forme du `result`.
- Cometd sur `/cometd`, en long polling : handshake, connect, abonnements par
  `/slim/subscribe`. Pas de client Cometd maintenu à reprendre : un client minimal, testé.
- Délais : chaque requête a un timeout court ; aucune requête réseau sur le fil UI.

## Pièges Cometd

- Après une coupure ou un nouveau handshake, le `clientId` change et les abonnements sont
  perdus : se réabonner, puis relire l'état complet par JSON-RPC. Des événements ont été manqués.
- Reconnexion avec délai croissant et plafonné, et retour à zéro après succès. Jamais de boucle
  serrée sur un serveur absent.
- Un abonnement `status` renvoie l'état complet à chaque changement, pas un delta : comparer
  avant de pousser vers l'UI pour ne pas tout redessiner.
- Désabonner proprement à la fermeture, sinon le serveur garde des abonnements morts.

## SlimBrowse

- Les menus viennent du serveur (`menu` avec `direct:1`, à vérifier). Le client exécute les
  actions décrites par chaque entrée (`go`, `play`, `add`…), y compris celles héritées du
  parent via `base`. Il ne code pas les plugins en dur.
- Les plugins renvoient des menus dynamiques : champs optionnels absents, saisie de texte
  (recherche), entrées sans pochette. Tester avec au moins un plugin de radios en plus de la
  bibliothèque locale.
- Pagination `<début> <nombre>` : charger au défilement, ne jamais demander toute une liste.
- Garder l'identifiant de chaque niveau pour revenir en arrière sans recharger.

## Pochettes

- `/music/<coverid>/cover.jpg` ; demander une taille réduite côté serveur (suffixe de
  redimensionnement, à vérifier) aux tailles exactes de l'UI.
- Images des plugins : URL externes, à passer par le proxy d'images de LMS (à vérifier) pour
  obtenir la même réduction.
- Pas de pochette : état `.cover.none` de la SPEC, pas une erreur.

## Identité du lecteur

- Le playerid est la MAC annoncée par squeezelite (`-m`). Elle est fixée par le système et lue
  par l'appli ; le client ne la devine pas à partir de l'interface réseau active.
- Le nom (`-n`, ou fichier `-N`) peut changer depuis LMS : le lire, ne pas le figer.
- Découverte du serveur : diffusion UDP sur le port 3483, format de la réponse à vérifier.

## Réveils

- Commandes `alarms` et `alarm add|update|delete` et préférences d'alarme du lecteur, à vérifier
  sur le serveur de test (noms des champs, format des jours et de l'heure).
- Chaque changement reçu du serveur est recopié vers le réveil local
  ([docs/software/reveil.md](../../../docs/software/reveil.md)).

## Volume

- La molette envoie `mixer volume +N` / `-N` à chaque cran ; regrouper les crans rapides en une
  requête pour ne pas saturer le serveur. L'affichage suit la valeur renvoyée par l'abonnement.

## Tests

- LMS en conteneur (image communautaire, nom exact à vérifier, par exemple
  `lmscommunity/lyrionmusicserver`), en `-u uid:gid`, label de tâche, données dans
  `scratch/<ID>/`. Une petite bibliothèque de fichiers libres comme fixture.
- Un squeezelite sur l'hôte pour qu'un lecteur existe (sortie vers stdout avec `-o -`, jetée).
- Réponses JSON enregistrées depuis ce serveur et rejouées par les tests unitaires : ils ne
  dépendent pas du conteneur. Le test d'intégration, lui, tourne contre le conteneur.
- Cas obligatoires : serveur absent au démarrage, serveur qui disparaît puis revient, réponse
  partielle d'un plugin, liste vide, pochette absente, caractères non ASCII.
- Conteneur lancé par l'agent : noter son id et l'arrêter par cet id, jamais par image.
