# Réveil

Le réveil est la fonction qui ne doit jamais manquer. Il est géré par LMS, comme sur la
Squeezebox Radio, et doublé d'un réveil local qui sonne même sans serveur, sans réseau ou
pendant une coupure de courant. Tâche : SQ-7. Où vit le réveil local (dans squeeze-app ou dans
un démon séparé) se tranche dans SQ-1 ([architecture.md](architecture.md)).

## Sources de vérité

- LMS fait foi pour la liste des réveils : heure, jours, source (playlist, radio, favori),
  volume, activation. L'UI les lit et les écrit par les commandes d'alarme du serveur
  ([lms.md](lms.md)).
- Le lecteur garde une copie locale de ces réveils sur la partition de données, mise à jour à
  chaque changement reçu du serveur.
- Un réveil créé sans serveur (si l'UI le permet) est local seulement, et poussé au serveur à
  son retour. Règle de fusion à écrire dans SQ-7.

## Déroulé à l'heure du réveil

1. Serveur joignable : LMS déclenche le réveil et lance la source choisie. Le lecteur affiche
   l'écran « Réveil qui sonne ».
2. Le réveil local surveille : si aucune lecture n'a démarré quelques secondes après l'heure
   (délai à fixer), il joue la sonnerie embarquée.
3. Serveur ou réseau injoignable : la sonnerie embarquée part à l'heure, sans attendre.

La sonnerie embarquée est un fichier du rootfs, joué directement sur ALSA, à un volume propre au
réveil (réglage « volume du réveil »). Elle monte progressivement (proposé). Si squeezelite tient
la sortie ALSA, il faut l'arrêter ou passer par un mixeur : à régler dans SQ-7.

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

La durée de répétition vient du serveur quand il répond (préférence d'alarme du lecteur), sinon
d'un réglage local (valeur par défaut à fixer).

## Heure et RTC

- NTP quand le réseau est là, RTC sinon. La RTC doit garder l'heure pendant les coupures : le
  module UPS 3S alimente la carte sur batterie ; source exacte de la RTC à confirmer
  ([systeme.md](systeme.md)).
- Le prochain réveil local se programme à partir de l'heure système ; un changement d'heure
  (NTP qui corrige, passage à l'heure d'été) recalcule l'échéance.
- Au démarrage de l'appli (ou du démon), un réveil manqué depuis moins de quelques minutes se
  déclenche quand même (seuil à fixer).

## Batterie

- La jauge INA219 du module UPS dit si l'appareil est sur batterie et ce qu'il reste. L'UI peut
  l'afficher ; le réveil local continue de fonctionner.
- Sur batterie, proposé : rétroéclairage réduit, Wi-Fi gardé pour tenter le réveil LMS.
- Batterie basse avant un réveil : la sonnerie locale reste prioritaire sur tout le reste.

## Écran pendant la nuit

Mode nuit sur fond #000 (ambre, blanc atténué ou rouge sombre), basculé par le capteur de
lumière. À l'heure du réveil, l'écran repasse en pleine luminosité sur l'écran de sonnerie.

## Reste à concevoir

- Écran de sonnerie de secours sans serveur, suppression d'un réveil, choix du son : non
  maquettés (SQ-15).
- Touche Répéter ambre sur le thème de nuit rouge : garder ou teinter.

## Validation sur carte

1. Réveil LMS normal : la source choisie joue, l'écran de sonnerie s'affiche.
2. Serveur arrêté avant l'heure : la sonnerie embarquée part à l'heure.
3. Réseau coupé : idem.
4. Secteur débranché pendant la nuit : la sonnerie part sur batterie.
5. Snooze, Arrêter, volume à la molette pendant la sonnerie.
6. Redémarrage de l'appli juste avant l'heure : le réveil n'est pas perdu.
