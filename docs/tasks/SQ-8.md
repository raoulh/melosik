---
id: SQ-8
feature: prototype-a
repos: [calaos-squeeze]
branch: sq-8-reveil-local
base: main
depends: [SQ-5, SQ-6]
agent: implementer
complexity: high
review: [reviewer]
skills: [lms-client, luckfox-bsp]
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

## Contrat
- Règles du réveil : `../software/reveil.md`. Il fixe le délai D, la durée de répétition et la
  règle anti-double son.
- Processus qui porte le réveil et partage de la sortie audio :
  `../software/architecture.md` (fixé par SQ-1).
- Écrans de référence : `../design/ui/SPEC.md`.
  - D7-B : édition par ▲▼.
  - D8-A : sur le réveil qui sonne, Répéter en haut et Arrêter en bas.

## Travail attendu
1. Tenir une copie locale des réveils LMS, persistée sur `/data`. Le client SQ-6 la lit, puis
   la met à jour sur notification.
2. Écrire l'ordonnanceur. Il calcule la prochaine échéance en heure locale, en tenant compte
   du fuseau, du passage à l'heure d'été ou d'hiver, des jours de la semaine et des réveils
   ponctuels.
3. À l'échéance :
   - laisser LMS démarrer la lecture ;
   - si le lecteur local ne joue pas au bout du délai D, lancer la sonnerie locale ;
   - si LMS démarre ensuite, appliquer la règle anti-double son de `reveil.md`.
4. Jouer la sonnerie embarquée :
   - fichier audio stocké dans le rootfs, joué par ALSA ;
   - au volume du réveil, avec une montée progressive ;
   - arrêt automatique après une durée maximale.
5. Répéter et Arrêter, depuis trois sources : l'écran, la barre snooze et le bouton veille.
6. Régler l'heure au démarrage : lue sur la RTC avant le réseau, puis corrigée par NTP, qui
   réécrit la RTC. Identifier la RTC de la carte (RTC du RV1106 avec sauvegarde, sinon un
   module I2C) et la noter dans `../hardware/cpu-ecran.md`.

## Hors périmètre
- Les écrans d'édition des réveils. Leur maquette est en partie à faire (SQ-16) et leur
  implémentation viendra dans une tâche ultérieure.
- Le choix du son ou de la station (SQ-16).

## Critères de fin
- Sur l'hôte, des tests avec une horloge simulée et un faux client LMS couvrent chaque
  invariant ci-dessous.
- `bin/build` compile pour armhf.
- Validation sur carte, par l'humain (état « en attente » au board). Le protocole, écrit dans la PR, règle un
  réveil à +2 minutes dans chacun de ces cas :
  - LMS joignable ;
  - LMS arrêté ;
  - réseau coupé ;
  - secteur débranché, sur batterie ;
  - après un redémarrage sans réseau (heure prise sur la RTC).

  Il vérifie aussi Répéter puis Arrêter depuis la barre snooze.

## Tests attendus
- Unitaires, avec une horloge simulée : échéances, changement d'heure, répétition, arrêt,
  repli, anti-double son.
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
- `../software/reveil.md`, `../software/architecture.md`, `../software/audio.md`
- `../design/ui/SPEC.md`, sections 1 et 4
- `../hardware/cpu-ecran.md`, `../hardware/commandes.md`
- Skill `lms-client`
