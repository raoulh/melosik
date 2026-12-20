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

## Notes at merge
- Merged by PR #20 on 2026-12-20, after SQ-53 (slot confirmation) and SQ-56 (`/data`
  guard). Boot and update choices: D-37, approved by the human on 2026-12-19.
- As merged (`../software/system.md`, "A/B update"):
  - RAUC 1.15 without its D-Bus service, slots A and B, try counter in a redundant U-Boot
    environment (2 × 16 KiB);
  - bundles signed by `bin/build` with a development key generated in the scratch;
  - `min-bundle-version` is the image's own version, and the update service installs only a
    strictly newer bundle, streamed from the configured HTTPS URL, once the booted slot is
    confirmed, never while `/data` is a tmpfs stand-in, and never reboots by itself;
  - the app confirms the slot through `system.healthy_command`
    (`["/usr/bin/rauc", "status", "mark-good"]`), and a confirm guard reboots a slot that
    stays unconfirmed;
  - `/data` is kept across updates, with a versioned migration hook.
- Reviews: reviewer and security-auditor, in `scratch/SQ-9/`. Last reviewer pass on the
  merge of `main` (`1d387bc`) approved; its tmpfs remark is fixed in `28db8a5`.
- Sizes at merge: `boot.img` 3820 KiB, `rootfs.img` 26076 KiB, `melosik.raucb` 29951 KiB.
- The hardware watchdog is not armed (new task to open); the other debts are on the board,
  under "RAUC update, left out of SQ-9".
- Status stays `todo` until the human runs the on-board protocol in `scratch/SQ-9/notes.md`
  (sections 0 to 7, with 5b) on an image built from `main`.
