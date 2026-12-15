# Réveil

Le réveil est la fonction qui ne doit jamais manquer. Il est géré par LMS, comme sur la
Squeezebox Radio, et doublé d'un réveil local qui sonne même sans serveur, sans réseau ou
pendant une coupure de courant. Tâche : SQ-8. Où vit le réveil local (dans l'appli ou dans un
démon séparé) se tranche dans SQ-1 ([architecture.md](architecture.md)).

## Sources de vérité

- LMS fait foi pour la liste des réveils : heure, jours, source (playlist, radio, favori),
  volume, activation. L'UI les lit et les écrit par les commandes d'alarme du serveur
  ([lms.md](lms.md)).
- L'appli garde une copie locale de ces réveils dans ses réglages modifiables (partition de
  données sur la carte, `$XDG_DATA_HOME` sur un bureau), mise à jour à chaque changement reçu
  du serveur.
- Un réveil créé sans serveur (si l'UI le permet) est local seulement, et poussé au serveur à
  son retour. Règle de fusion à écrire dans SQ-8.

## Déroulé à l'heure du réveil

1. Serveur joignable : LMS déclenche le réveil et le lecteur intégré joue la source choisie.
   L'appli affiche l'écran « Réveil qui sonne ».
2. Le réveil local surveille : si aucune lecture n'a démarré quelques secondes après l'heure
   (délai à fixer), il joue la sonnerie embarquée.
3. Serveur ou réseau injoignable : la sonnerie embarquée part à l'heure, sans attendre.

La sonnerie embarquée est un fichier livré avec l'appli, joué par le moteur audio du lecteur
intégré avec une source locale au lieu du flux du serveur (D-17). Il n'y a pas de second
processus à qui disputer la sortie ALSA. Volume propre au réveil (réglage « volume du
réveil »), montée progressive (proposé). Si SQ-1 retient un démon de réveil séparé (option B),
la question du partage de la sortie revient : voir [architecture.md](architecture.md).

## Écran « Réveil qui sonne » (SPEC D8-A)

- Fond noir, heure en 200 px.
- En haut, Répéter (ambre), avec la durée et l'heure de reprise.
- En bas, Arrêter (blanc).
- Deux grands blocs empilés : un geste sûr à moitié réveillé.

## Commandes physiques

| Commande | Pendant un réveil | Hors réveil |
|---|---|---|
| Barre snooze (dessus) | Répéter | à définir (proposé : rien, ou bascule de l'écran de nuit) |
| Bouton veille | Arrêter (proposé) | veille ou réveil de l'écran |
| Molette | volume de la sonnerie | volume de lecture, clic = pause |

Chaque commande vient de la config (evdev ou ligne GPIO, D-15) ; une commande absente de la
config n'existe pas, et l'écran tactile reste la voie de secours. Sur un bureau, des touches
du clavier les remplacent.

La durée de répétition vient du serveur quand il répond (préférence d'alarme du lecteur), sinon
d'un réglage local (valeur par défaut à fixer).

## Heure et RTC

- NTP quand le réseau est là, RTC sinon. La RTC doit garder l'heure pendant les coupures : le
  module UPS 3S alimente la carte sur batterie ; source exacte de la RTC à confirmer
  ([systeme.md](systeme.md)).
- La RTC et la sortie de veille par alarme RTC se déclarent dans la config (D-15). Valeurs de
  la carte : SQ-17.
- Sans RTC de réveil dans la config, sur un bureau par exemple, le réveil local ne sonne que
  si l'appli tourne : il ne sort pas la machine de veille.
- Le prochain réveil local se programme à partir de l'heure système ; un changement d'heure
  (NTP qui corrige, passage à l'heure d'été) recalcule l'échéance. L'horloge est injectée dans
  la logique du réveil pour que ces cas se testent en CI.
- Au démarrage de l'appli (ou du démon), un réveil manqué depuis moins de quelques minutes se
  déclenche quand même (seuil à fixer).

## Batterie

- La jauge INA219 du module UPS dit si l'appareil est sur batterie et ce qu'il reste. L'UI peut
  l'afficher ; le réveil local continue de fonctionner. Sans jauge dans la config, pas
  d'indicateur.
- Sur batterie, proposé : rétroéclairage réduit, Wi-Fi gardé pour tenter le réveil LMS.
- Batterie basse avant un réveil : la sonnerie locale reste prioritaire sur tout le reste.

## Écran pendant la nuit

Mode nuit sur fond #000 (ambre, blanc atténué ou rouge sombre), basculé par le capteur de
lumière, ou par l'heure sans capteur. À l'heure du réveil, l'écran repasse en pleine luminosité
sur l'écran de sonnerie.

## Reste à concevoir

- Écran de sonnerie de secours sans serveur, suppression d'un réveil, choix du son : non
  maquettés (SQ-16).
- Touche Répéter ambre sur le thème de nuit rouge : garder ou teinter.

## Tests

- En CI : logique du réveil avec horloge simulée (changement d'heure, heure d'été, réveil
  manqué au redémarrage, fusion avec la liste du serveur), sonnerie jouée vers une sortie
  audio factice, serveur LMS en conteneur arrêté avant l'heure.
- Sur carte : protocole ci-dessous, exécuté par l'humain.

## Validation sur carte

1. Réveil LMS normal : la source choisie joue, l'écran de sonnerie s'affiche.
2. Serveur arrêté avant l'heure : la sonnerie embarquée part à l'heure.
3. Réseau coupé : idem.
4. Secteur débranché pendant la nuit : la sonnerie part sur batterie.
5. Snooze, Arrêter, volume à la molette pendant la sonnerie.
6. Redémarrage de l'appli juste avant l'heure : le réveil n'est pas perdu.
