# Documentation de Calaos Squeeze

Radio-réveil réseau libre, client Lyrion Music Server, successeur de la Squeezebox Radio.
Pour une vue d'ensemble, commencer par la page concept : [concept/index.html](concept/index.html).
Pour travailler sur le projet : [../CLAUDE.md](../CLAUDE.md).

## Suivi du projet

| Fichier | Rôle |
|---|---|
| [BOARD.md](BOARD.md) | tâches actives ou à faire |
| [tasks/](tasks/) | une fiche par tâche, `SQ-<n>.md` |
| [REPRISE.md](REPRISE.md) | état courant en une page |
| [DECISIONS.md](DECISIONS.md) | décisions prises et leur raison |
| [PROPOSALS.md](PROPOSALS.md) | évolutions proposées pour l'outillage |
| [archive/](archive/) | fiches terminées |

## Matériel : [hardware/](hardware/README.md)

| Fichier | Sujet |
|---|---|
| [hardware/cpu-ecran.md](hardware/cpu-ecran.md) | cartes Luckfox, choix du CPU, écran 720×720 |
| [hardware/audio.md](hardware/audio.md) | amplis, haut-parleur, radiateur passif |
| [hardware/alimentation.md](hardware/alimentation.md) | module UPS 3S, batterie, rails, secteur, PoE |
| [hardware/boitier-a.md](hardware/boitier-a.md) | boîtier A : implantation, cotes, câblage, montage |
| [hardware/commandes.md](hardware/commandes.md) | molette, barre snooze, bouton veille, capteur |
| [hardware/nomenclature.md](hardware/nomenclature.md) | pièces à acheter, fournisseurs, prix relevés |

Projet matériel (générateur de plans, CAO, acoustique) : [../hw/](../hw/README.md).

## Logiciel : [software/](software/README.md)

| Fichier | Sujet |
|---|---|
| [software/architecture.md](software/architecture.md) | exigences, rôles de l'appli, crates, config, tests |
| [software/ui.md](software/ui.md) | interface Slint d'après la SPEC, adaptation à l'écran |
| [software/lms.md](software/lms.md) | contrôleur LMS : JSON-RPC, Cometd, SlimBrowse, identité du lecteur |
| [software/audio.md](software/audio.md) | lecteur intégré, ALSA, pilote de l'ampli, égalisation |
| [software/systeme.md](software/systeme.md) | Buildroot, device tree, rootfs, mise à jour RAUC |
| [software/reveil.md](software/reveil.md) | réveils LMS et réveil local de secours |

Code : [../src/](../src/README.md).

## Design de l'interface : [design/ui/](design/ui/SPEC.md)

- [design/ui/SPEC.md](design/ui/SPEC.md) : spec de passation, fait foi pour l'UI.
- [design/ui/current.html](design/ui/current.html) : les 60 écrans validés, à ouvrir dans un navigateur.
- [design/ui/DECISIONS.md](design/ui/DECISIONS.md) et [design/ui/BRIEF.md](design/ui/BRIEF.md) : choix des rounds et brief initial.

## Règles de travail : [rules/](rules/)

[tasks](rules/tasks.md) · [review](rules/review.md) · [merge](rules/merge.md) ·
[build](rules/build.md) · [routing](rules/routing.md) · [archi](rules/archi.md) ·
outils : [../bin/README.md](../bin/README.md).
