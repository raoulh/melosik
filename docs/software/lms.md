# Client LMS

squeeze-app est une télécommande de Lyrion Music Server (LMS, ex-Logitech Media Server),
comme l'était la Squeezebox Radio : elle ne parle jamais directement à squeezelite. Le
serveur fait foi pour l'état de lecture, la file d'attente, le volume et les réveils.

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

- squeezelite sait trouver un serveur seul (diffusion UDP sur le port 3483) ou le prend par
  `-s <ip[:port]>`.
- squeeze-app doit connaître le même serveur que squeezelite. Proposé : l'appli découvre les
  serveurs (même diffusion UDP, réponse avec le nom et le port HTTP, format à vérifier),
  propose le choix dans les réglages, l'enregistre sur la partition de données, puis lance
  squeezelite avec `-s`.

## Identité du lecteur

- Le playerid LMS est l'adresse MAC annoncée par squeezelite. On la fixe avec `-m` pour qu'elle
  ne change pas entre Ethernet et Wi-Fi : proposé, la MAC Ethernet de la carte, ou une adresse
  générée au premier démarrage et gardée sur /data.
- Le nom vient de `-n`, ou d'un fichier avec `-N` pour que le renommage depuis LMS persiste.
- squeeze-app utilise ce même identifiant dans chaque commande.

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
  (`cover_<L>x<H>_o`, à vérifier) pour ne pas décoder de grandes images sur la carte. Images
  externes des plugins : par le proxy d'images de LMS (`/imageproxy/…`, à vérifier).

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
  exemple `lmscommunity/lyrionmusicserver`), une petite bibliothèque de fichiers libres en
  fixture, et un squeezelite hôte qui sort vers un fichier ou `-o -` pour qu'un lecteur existe.
- Tests de contrat : réponses JSON enregistrées depuis ce serveur et rejouées, pour que les
  tests unitaires ne dépendent pas du conteneur.
- Sur carte : protocole manuel (lecture, pause, volume, menu d'un plugin, perte et retour du
  réseau), décrit dans la fiche de la tâche.
