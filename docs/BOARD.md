# Board : prototype A

Format et états : [rules/tasks.md](rules/tasks.md). Une tâche mergée sort du board et sa fiche
part dans `archive/tasks/`.

| ID | Tâche | Branche / PR | Dépend de | Agent (modèle) | Review | État | Prochaine action |
|---|---|---|---|---|---|---|---|
| [SQ-1](tasks/SQ-1.md) | Contrat logiciel : crates, config, UI adaptable, tests | sq-1-contrat-logiciel | — | implementer | reviewer | 📋 | lancer |
| [SQ-2](tasks/SQ-2.md) | Chaîne Rust portable : conteneur, workspace, bin/, couverture | sq-2-chaine-build | SQ-1 | implementer | reviewer | 📋 | attendre SQ-1 |
| [SQ-22](tasks/SQ-22.md) | Config et couche matérielle portable | sq-22-config-materiel | SQ-2 | implementer | reviewer, embedded-reviewer | 📋 | attendre SQ-2 |
| [SQ-20](tasks/SQ-20.md) | Lecteur SlimProto de base | sq-20-lecteur | SQ-2 | implementer | reviewer, embedded-reviewer | 📋 | attendre SQ-2 |
| [SQ-21](tasks/SQ-21.md) | Lecteur : parité avec squeezelite, à découper | à découper | SQ-20 | implementer | reviewer, embedded-reviewer | 📋 | découper quand SQ-20 est mergée |
| [SQ-6](tasks/SQ-6.md) | Client LMS sans UI, testé contre un LMS en conteneur | sq-6-client-lms | SQ-2 | implementer | reviewer | 📋 | attendre SQ-2 |
| [SQ-3](tasks/SQ-3.md) | Banc Slint 720×720 sur Pico Ultra W | sq-3-banc-slint | SQ-2 | implementer | reviewer | 📋 | attendre SQ-2 |
| [SQ-7](tasks/SQ-7.md) | UI : horloge et lecture en cours | sq-7-ui-horloge-lecture | SQ-3, SQ-6, SQ-22 | implementer | reviewer, ui-reviewer | 📋 | attendre SQ-3, SQ-6 et SQ-22 |
| [SQ-8](tasks/SQ-8.md) | Réveil local sur la RTC | sq-8-reveil-local | SQ-6, SQ-20, SQ-22 | implementer | reviewer | 📋 | attendre SQ-6, SQ-20 et SQ-22 |
| [SQ-19](tasks/SQ-19.md) | UI : écrans restants, à découper | à découper | SQ-7, SQ-16 | implementer | reviewer, ui-reviewer | 📋 | découper quand SQ-7 et SQ-16 sont mergées |
| [SQ-23](tasks/SQ-23.md) | Forge, dépôt distant et CI | sq-23-ci | SQ-2 | humain, puis implementer-light | reviewer | 🧑 | décision : forge (GitHub proposé) et accord de push |
| [SQ-4](tasks/SQ-4.md) | Arbre externe Buildroot Pico Ultra W | sq-4-buildroot | SQ-2 | implementer | reviewer | 📋 | attendre SQ-2 |
| [SQ-17](tasks/SQ-17.md) | Commandes et capteurs de la carte : broches, DT, config | sq-17-entrees-capteurs | SQ-4, SQ-22 | implementer | reviewer, embedded-reviewer | 📋 | attendre SQ-4 et SQ-22 |
| [SQ-5](tasks/SQ-5.md) | Audio : I2S0, pilote de l'ampli, ALSA | sq-5-audio | SQ-4, SQ-13, SQ-17 | implementer | reviewer, embedded-reviewer | 📋 | attendre SQ-13 et SQ-17 |
| [SQ-9](tasks/SQ-9.md) | Mise à jour RAUC A/B | sq-9-rauc | SQ-4 | implementer | reviewer, security-auditor | 📋 | attendre SQ-4 |
| [SQ-18](tasks/SQ-18.md) | Égalisation du haut-parleur | sq-18-egalisation | SQ-11, SQ-20 | implementer | reviewer, embedded-reviewer | 📋 | attendre SQ-11 et SQ-20 |
| [SQ-10](tasks/SQ-10.md) | CAO paramétrique du boîtier A | sq-10-cao-boitier-a | — | hw-designer | hw-reviewer | 📋 | lancer |
| [SQ-11](tasks/SQ-11.md) | Simulation acoustique RS100-4 + DMA105-PR | sq-11-simulation-acoustique | — | hw-designer | hw-reviewer | 📋 | lancer |
| [SQ-12](tasks/SQ-12.md) | Écran 720×720 DSI pour la Lyra | sq-12-ecran-dsi-lyra | — | hw-designer | hw-reviewer | 📋 | lancer |
| [SQ-13](tasks/SQ-13.md) | Choix de l'ampli | — | — | humain | — | 🧑 | décision : Amp4, AMP Pro ou Louder |
| [SQ-14](tasks/SQ-14.md) | Commande des pièces | — | SQ-13 | humain | — | 🧑 | commander après SQ-13 |
| [SQ-15](tasks/SQ-15.md) | Mesures à réception, report dans plan.py | sq-15-cotes-mesurees | SQ-14 | humain, puis hw-designer | hw-reviewer | 💤 | attendre les pièces |
| [SQ-16](tasks/SQ-16.md) | Écrans UI restants : maquettes | — | — | ui-designer | humain | 📋 | lancer le round 1 |

SQ-10, SQ-11 et SQ-12 peuvent tourner ensemble : SQ-10 seule modifie `hw/boitier-a/`, la page
concept, `boitier-a.md`, `commandes.md` et `nomenclature.md` ; SQ-11 écrit `audio.md` et
`hw/acoustique/` ; SQ-12 écrit `cpu-ecran.md`.

Après SQ-2, SQ-6, SQ-20 et SQ-22 peuvent tourner ensemble : chacune écrit ses propres crates.
Les fichiers partagés du workspace (`Cargo.toml` racine, verrou) se fusionnent au merge.

## Suivis notés

(aucun)
