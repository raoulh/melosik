---
id: SQ-8
feature: prototype-a
repos: [calaos-squeeze]
branch: sq-8-reveil-local
base: main
depends: [SQ-6, SQ-20, SQ-22]
agent: implementer
complexity: high
review: [reviewer]
skills: [lms-client, rust-app, luckfox-bsp]
mutation: true
status: todo
---

# SQ-8 — Réveil local

## Contexte
Un radio-réveil qui ne sonne pas a complètement échoué. Les réveils sont gérés par LMS, comme
sur la Radio. Mais à l'heure dite, le serveur ou le réseau peuvent manquer, y compris pendant
une coupure de courant, quand l'appareil tourne sur batterie.

Le lecteur garde donc une copie locale des réveils. Si LMS ne lance pas la lecture, il sonne
lui-même, avec une sonnerie embarquée.

Le lecteur est intégré à l'appli (D-17, SQ-20) : la sonnerie passe par son moteur audio, sans
second accès à ALSA. La RTC est décrite par la config et lue par `squeeze-hal` (D-15,
SQ-22). Le même code tourne sur un bureau, où l'absence de RTC limite le réveil à l'appli
lancée.

## Contrat
- Règles du réveil : `../software/reveil.md`. Il fixe le délai D, la durée de répétition, le
  rattrapage au redémarrage et la règle anti-double son.
- Processus qui porte le réveil (option A ou B) et partage de la sortie audio :
  `../software/architecture.md` (fixé par SQ-1).
- Section RTC de la config et interface de `squeeze-hal` : `../software/architecture.md`,
  fixées par SQ-1 et SQ-22.
- Écrans de référence : `../design/ui/SPEC.md`.
  - D7-B : édition par ▲▼.
  - D8-A : sur le réveil qui sonne, Répéter en haut et Arrêter en bas.

## Travail attendu
1. Tenir une copie locale des réveils LMS, persistée dans le dossier de données (`/data` sur
   la carte, `$XDG_DATA_HOME` sur un bureau). Le client SQ-6 la lit, puis la met à jour sur
   notification.
2. Écrire l'ordonnanceur, sur une horloge injectée. Il calcule la prochaine échéance en heure
   locale, en tenant compte du fuseau, du passage à l'heure d'été ou d'hiver, des jours de la
   semaine et des réveils ponctuels. Un changement de l'heure système recalcule l'échéance.
3. À l'échéance :
   - laisser LMS démarrer la lecture ;
   - si le lecteur local ne joue pas au bout du délai D, lancer la sonnerie locale ;
   - si LMS démarre ensuite, appliquer la règle anti-double son de `reveil.md`.
4. Jouer la sonnerie embarquée par le moteur audio de l'appli (SQ-20) :
   - fichier audio installé avec l'appli, chemin donné par la config ;
   - au volume du réveil, avec une montée progressive ;
   - arrêt automatique après une durée maximale.
5. Répéter et Arrêter, depuis trois sources : l'écran, la barre snooze et le bouton veille.
   Les deux boutons arrivent comme événements de `squeeze-hal`.
6. RTC :
   - si la config décrit une RTC avec alarme, y programmer la prochaine échéance par
     `squeeze-hal` ;
   - sans RTC dans la config, le réveil ne sonne que si l'appli tourne ; l'appli le
     journalise au démarrage ;
   - au redémarrage, rattraper une échéance manquée selon le seuil de `reveil.md`.

## Hors périmètre
- Les écrans d'édition des réveils. Leur maquette est en partie à faire (SQ-16) et leur
  implémentation viendra dans une tâche ultérieure.
- Le choix du son ou de la station (SQ-16).
- L'identification de la RTC de la carte, le réglage de l'heure système au démarrage et les
  valeurs de la config de la carte (SQ-17).
- Les adaptateurs Linux de la RTC et des boutons (SQ-22).

## Critères de fin
- Sur l'hôte, des tests avec une horloge injectée, un faux client LMS, une fausse RTC et une
  sortie audio factice couvrent chaque invariant ci-dessous.
- La couverture de `squeeze-alarm` atteint le seuil fixé par SQ-1 ; `bin/verify` passe les
  mutants.
- `bin/build` compile pour l'hôte, aarch64 et armv7 hard-float.
- Sur un bureau, avec une config sans RTC : un réveil à +2 minutes sonne par la sortie audio
  de la machine.
- Validation sur carte, par l'humain (état « en attente » au board), quand SQ-5 et SQ-17
  sont mergées. Le protocole, écrit dans la PR, règle un réveil à +2 minutes dans chacun de
  ces cas :
  - LMS joignable ;
  - LMS arrêté ;
  - réseau coupé ;
  - secteur débranché, sur batterie ;
  - après un redémarrage sans réseau (heure prise sur la RTC).

  Il vérifie aussi Répéter puis Arrêter depuis la barre snooze.

## Tests attendus
- Unitaires, avec une horloge injectée : échéances, changement d'heure, répétition, arrêt,
  repli, anti-double son, rattrapage au redémarrage.
- Config sans RTC : aucune programmation d'alarme, avertissement journalisé.
- Commandes : `bin/test .wt/SQ-8-calaos-squeeze`, ou
  `bin/test .wt/SQ-8-calaos-squeeze <test>`.

## Invariants à protéger
1. Si le lecteur local ne joue pas D secondes après l'échéance d'un réveil actif, la
   sonnerie locale démarre. Il n'y a jamais de réveil silencieux.
2. Un réveil désactivé ou supprimé ne sonne jamais, ni en local ni par repli.
3. Pas de double son. Si LMS joue au moment du repli, la sonnerie locale ne démarre pas. Si
   LMS démarre pendant la sonnerie locale, la règle de `reveil.md` s'applique, et un test la
   vérifie.
4. Répéter reprogramme la sonnerie à « maintenant + durée de répétition ». Arrêter l'annule
   jusqu'à la prochaine occurrence, sans désactiver le réveil.
5. Les jours de changement d'heure, un réveil réglé à 07:00 sonne à 07:00 heure locale, et
   une seule fois.
6. La sonnerie part au volume du réveil, même si le volume courant est à zéro.

## Références
- `../software/reveil.md`, `../software/architecture.md`, `../software/audio.md`,
  `../DECISIONS.md` (D-15, D-17)
- `../design/ui/SPEC.md`, sections 1 et 4
- `../hardware/cpu-ecran.md`, `../hardware/commandes.md`
- Skills `lms-client`, `rust-app`
