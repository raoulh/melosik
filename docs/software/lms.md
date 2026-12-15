# Contrôleur LMS

L'appli joue les deux rôles de SqueezePlay sur la Squeezebox Radio (D-17) :

- **lecteur**, qui parle SlimProto au serveur et joue le flux ([audio.md](audio.md)) ;
- **contrôleur**, qui pilote ce lecteur à travers Lyrion Music Server (LMS, ex-Logitech Media
  Server) en JSON-RPC et Cometd. Ce document décrit ce rôle.

Le contrôleur ne commande pas le lecteur local en direct : il passe par le serveur, qui fait
foi pour l'état de lecture, la file d'attente, le volume et les réveils. Seule exception, la
sonnerie locale quand le serveur ne répond pas ([reveil.md](reveil.md)).

Les commandes et formats ci-dessous sont à vérifier contre la documentation CLI que LMS sert
lui-même (Aide > Documentation technique > interface en ligne de commande, chemin
`/html/docs/cli-api.html`, à vérifier) et contre un serveur réel en conteneur.

## Transport

- **JSON-RPC** : `POST http://<serveur>:9000/jsonrpc.js`, corps
  `{"id":1,"method":"slim.request","params":["<playerid>",["<cmd>","<arg>",…]]}`. Le résultat
  est l'objet `result`. Le playerid vaut `""` ou `"-"` pour une commande serveur (à vérifier).
- **Cometd** (Bayeux en long polling) sur `/cometd` : handshake, connect, puis abonnements via
  le canal `/slim/subscribe`. C'est ainsi que la Radio recevait l'état du lecteur sans
  interroger le serveur en boucle (à vérifier sur le code de SqueezePlay et de LMS).
- Aucune bibliothèque Cometd maintenue n'est retenue : un client minimal (handshake, connect,
  subscribe, reconnexion) est à écrire et à tester contre le conteneur.

## Découverte du serveur

- Proposé : l'appli découvre les serveurs par diffusion UDP sur le port 3483 (réponse avec le
  nom et le port HTTP, format à vérifier), propose le choix dans les réglages et l'enregistre
  dans les réglages modifiables. Une option de lancement ou la config peut l'imposer.
- Le lecteur et le contrôleur utilisent le même serveur : il n'y a plus de squeezelite à qui
  passer l'adresse.

## Identité du lecteur

- Le playerid LMS est l'adresse MAC que le lecteur intégré annonce au serveur. Elle ne doit pas
  changer entre Ethernet et Wi-Fi. Deux voies, à trancher dans SQ-1 : fixée par la config ou
  une option de lancement, ou dérivée au premier démarrage puis gardée avec les réglages.
- Le nom du lecteur vient de la config, et un renommage depuis LMS doit persister.
- Le contrôleur utilise ce même identifiant dans chaque commande : il vise toujours le lecteur
  local.

## Menus SlimBrowse

Les menus viennent du serveur, comme sur la Radio : les plugins (radios, Qobuz, Spotify…)
apparaissent sans code spécifique.

- Menu d'accueil : commande `menu` avec `direct:1` (à vérifier). Chaque entrée porte ses
  actions (`go`, `play`, `add`…) avec la commande et les paramètres à envoyer ; une entrée
  peut renvoyer aux actions de base de son parent.
- Le client suit ces actions sans connaître les plugins. Il ne code en dur que l'accès aux
  réveils, aux réglages et à la file.
- Listes longues : pagination par `<début> <nombre>`, chargée au défilement.
- Pochettes : `/music/<coverid>/cover.jpg`, avec un suffixe de redimensionnement côté serveur
  (`cover_<L>x<H>_o`, à vérifier) pour ne pas décoder de grandes images sur la carte. La
  taille demandée suit l'échelle de l'UI ([ui.md](ui.md)). Images externes des plugins : par
  le proxy d'images de LMS (`/imageproxy/…`, à vérifier).

## Commandes par écran (à vérifier)

| Écran | Commandes |
|---|---|
| Horloge | `status` du lecteur (mode, titre en cours) ; `alarms` pour le prochain réveil |
| Lecture | abonnement à `status` ; `pause`, `play`, `playlist index +1` / `-1`, `time` |
| Volume | `mixer volume +N` / `-N` à chaque cran ; valeur reçue par l'abonnement |
| Parcourir | `menu`, puis les actions des entrées SlimBrowse |
| File d'attente | `status <début> <nombre>` avec les tags de titre, artiste et pochette ; `playlist index <n>` |
| Réveils | `alarms`, `alarm add`, `alarm update id:<id>`, `alarm delete id:<id>` ; préférences d'alarme du lecteur |
| Réglages | `serverstatus`, `players`, `playerpref`, renommage du lecteur |

Les tags demandés dans `status` doivent rester courts : chaque champ inutile coûte du réseau
et du CPU au décodage JSON.

## Comportement attendu

- Au démarrage : afficher l'horloge sans attendre le serveur, puis se connecter.
- Serveur injoignable : états de la SPEC (plein écran « Réessayer », ou bandeau si l'écran est
  rempli). Reconnexion avec délai croissant et plafonné.
- Après une reconnexion Cometd, se réabonner et relire l'état complet : des événements ont pu
  être perdus.
- Les réveils lus sur le serveur sont recopiés vers le réveil local ([reveil.md](reveil.md)).

## Tests

- Sur l'hôte, sans carte : LMS en conteneur (image communautaire, nom exact à vérifier, par
  exemple `lmscommunity/lyrionmusicserver`) et une petite bibliothèque de fichiers libres en
  fixture. Il faut un lecteur connecté : en attendant SQ-20, un squeezelite de référence avec
  sortie nulle ; ensuite, le lecteur de l'appli, squeezelite restant pour les tests de synchro.
- Tests de contrat : réponses JSON enregistrées depuis ce serveur et rejouées, pour que les
  tests unitaires ne dépendent pas du conteneur.
- Sur carte : protocole manuel (lecture, pause, volume, menu d'un plugin, perte et retour du
  réseau), décrit dans la fiche de la tâche.
