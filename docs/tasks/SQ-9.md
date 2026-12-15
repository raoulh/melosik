---
id: SQ-9
feature: prototype-a
repos: [melosik]
branch: sq-9-rauc
base: main
depends: [SQ-4]
agent: implementer
complexity: high
review: [reviewer, security-auditor]
skills: [luckfox-bsp, docker-builds]
mutation: false
status: todo
---

# SQ-9 — RAUC A/B update

## Context
Updates arrive over the network, with no cable. A bedside device must never be left without
a system that can boot. RAUC works like this:

- it installs a signed bundle into the inactive slot;
- it switches slots on reboot;
- it falls back to the old slot if the new one does not boot.

The eMMC already has its A and B slots, and `/data` (SQ-4).

## Contract
- eMMC layout, A/B slots, `/data`: `../software/system.md`.
- The "app alive" criterion that allows marking a slot as good:
  `../software/architecture.md`, section "Watchdog and "app alive"".

## Work
1. Add RAUC to the image: `system.conf`, slots A and B, keyring.
2. Hook RAUC into the SDK's U-Boot:
   - boot order and try counter in the U-Boot environment;
   - the counter goes down at each boot;
   - at zero, U-Boot boots the other slot.
3. Write a service that marks the slot as good once the app has started and is alive.
   The kernel booting alone is not enough.
4. Have `bin/build` produce the signed bundles.
   - The development key is generated in the scratch and is never versioned.
   - The production key stays with the human. The signing procedure is documented in
     `../software/system.md`.
5. Download in the background from a configured URL, without blocking the UI. Install as a
   stream if the RAUC version allows it. The signature is verified before any write.
6. Keep `/data` from one update to the next. Provide a versioned hook to migrate its format.

## Out of scope
- The update server, the update screen in the Réglages (Settings), delta updates.

## Done criteria
- `bin/build .wt/SQ-9-melosik` produces a bundle signed with the development key.
- Host checks: an unsigned bundle, or one signed by another key, is rejected at
  verification. The RAUC configuration is consistent with the partition table.
- Security points, reviewed by security-auditor:
  - no installation without a valid signature;
  - no private key in the repository or in the image;
  - HTTPS download with certificate verification;
  - no URL or file name injected into a shell command;
  - the update service runs with the least privileges RAUC allows.
- On-board validation, by the human ("waiting" state on the board). The protocol, written
  in the PR, checks:
  - installation from A to B, reboot into B, marking as good;
  - a deliberately broken bundle (app that does not start): automatic return to A after N
    tries;
  - a power cut during the write: the old system boots.

## Expected tests
- On the host, `rauc info` or the signature check is run in a container on valid, unsigned
  and wrongly signed bundles.
- Check of `system.conf` against the SQ-4 partition table.
- Command: `bin/test .wt/SQ-9-melosik`.

## References
- `../software/system.md`, `../software/architecture.md`
- RAUC documentation: https://rauc.readthedocs.io/
- Luckfox Pico SDK (U-Boot): https://github.com/LuckfoxTECH/luckfox-pico
- Skills `luckfox-bsp` and `docker-builds`
