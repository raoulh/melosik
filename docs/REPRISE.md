# Resume: prototype A

State as of 2026-12-15.

## Where the project stands
- Concept validated: page [concept/index.html](concept/index.html), published as an artifact.
- UI mocked up and validated on 60 screens: [design/ui/SPEC.md](design/ui/SPEC.md).
- Enclosure A dimensioned to scale by `hw/boitier-a/plan.py`; parts chosen, except the amp.
- No code, no parts ordered apart from the Luckfox Pico Ultra W, already in hand.
- Software requirements set on 2026-12-15 (D-14 to D-18):
  - app in Rust, portable to any Linux, hardware described by the config;
  - UI adaptable to the screen size;
  - replacement for squeezelite and Jive;
  - everything tested in CI.

  SQ-1 turns them into a contract. The player (SQ-20, SQ-21), the hardware layer (SQ-22) and
  the remote CI (SQ-23) are added to the board.
- Project renamed Melosik, published at github.com/raoulh/melosik (D-19); English language
  (D-20); license GPL-3.0-or-later (D-21). Docs, task files, skills and `bin/` are
  translated; the concept page, the UI mockups and the `hw/` generator text remain (SQ-24).

## Waiting on the human
- SQ-13: amp choice (Amp4 proposed; AMP Pro from 9 V; Louder cheaper).
- SQ-14: order, from [hardware/bom.md](hardware/bom.md).
- SQ-1, at its PR:
  - alarm A or B;
  - equalization in the player or via CamillaDSP;
  - coverage threshold;
  - squeezelite options carried over.

## In progress
SQ-1 and SQ-2, launched together on 2026-12-15 at the human's request; SQ-2 is merged after
SQ-1.

## Next launchable tasks
SQ-10, SQ-11, SQ-12, SQ-16 and SQ-24 have no dependency; SQ-24 does not run alongside SQ-10.

## Watch points
- Agents have no access to the physical board: any test on hardware is a protocol handed back to the human (⏸).
- Remote repository `origin` on GitHub, but every push needs the human's approval: local
  branches, ff-only merge by the merger agent, until the CI of SQ-23.
- `docs/concept/index.html`: generated `plan-a` blocks, page published only on request.
- The repository uses SHA-256 object IDs: git in a container must support them, and tools
  reading git metadata through libgit2 may not.
