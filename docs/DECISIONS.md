# Decisions

One entry per decision, the most recent on top. "Proposed": direction chosen, not yet
confirmed by a test or by the human. Interface choices are in
[design/ui/DECISIONS.md](design/ui/DECISIONS.md).

## D-72 — Button boards ordered bare, wires soldered on them (2027-01-02): decided
The Standby and Snooze boards are made without assembly and without a connector. The human solders the
switches, which he has in stock, and two wires per board; the cable keeps its JST SH plug on the
bridge side only. Reason, the price: about €6 expected for ten of each, against €24 to 27 and €33 to
36 with the switches and the plug soldered, all of it estimated until his quote. Ten of each are to be ordered. Fifteen of each were ordered on 2027-01-02, €6.35 and €9.48.

Two wires on the Snooze board too: its switches are in parallel, and the third pin of its plug only
keeps it out of the Standby socket. Each wire passes through a relief hole before its pad, which needs
no cable tie. The slot of the Snooze board goes away with the plug, and with it the cable to measure
before the order. The bridge board and the printed parts do not change.
Replaces D-71 for the switches and the Snooze plug.

## D-71 — Button boards ordered with their switches, logo and repository on every board (2027-01-01): decided
JLCPCB solders the switches of the Standby and Snooze boards, so that they go into the printed bodies
with nothing to solder by hand. The plug of the Snooze board is on its upper face, with the other
parts: one face to assemble. The silkscreen of every board carries the Melosik logo and
`github.com/raoulh/melosik`.
Since D-72, only the silkscreen part holds.

## D-69 — Bridge board assembled by JLCPCB, its socket soldered by hand (2027-01-01): decided
Five boards of `hw/pcb/bridge/` are ordered with every part soldered by JLCPCB but the 40-pin socket,
which is bought apart and soldered by hand. Reason: the socket is on the other face than the parts,
and two faces cost about $154 for five, in a panel still to be drawn, against $80 this way, $16 a
board. Forty joints at 2.54 mm are easy by hand. Two boards assembled out of five would still cost
$66. The order waited for the measurements of the Amp4: made on 2027-01-01 and 2027-01-02, none of them holds it
([list](../hw/pcb/bridge/README.md#before-ordering)).

No board is made for the light sensor nor for the encoder. Five sensor boards would cost about $24,
$4.8 each, while the GY-302 module costs €2.40, is in hand and works. Five encoder boards would cost
about $16 with a plug alone, $34 to 37 with the encoder soldered; the encoder is in hand, €3.00, and
its cable is soldered on its five pins. The Standby and Snooze buttons have
boards of their own, $21 to 24 and $25 to 28 for five of each with the switches soldered (ordered
bare since D-72): ordered together, all the boards share the shipping.

Prices computed from the rates of JLCPCB read on 2027-01-01, without shipping nor VAT: only its
quote is final.

Note of 2027-01-02: ten boards were ordered, not five, €97.43 of assembly and €5.87 of bare boards
([order](hardware/bom.md#order-of-2027-01-02-jlcpcb)). Their sockets are still to order.

## D-68 — Radios without a battery, second amp, ordered circuits (2027-01-01): decided
- **Supply without a battery**: 12 V goes to the amp, and the amp feeds the Luckfox, the screen
  and the bridge by the 5 V of its 40-pin header. One conversion, the amp's own. The makers of
  both amps write that they feed a Raspberry Pi this way; neither publishes the current, which is
  measured on the first unit. What is lost: no alarm during a power cut, and the time comes back
  with the network.
- **12 V jack Same Sky PJ-005A, adapter Mean Well GST36E12-P1J, no fuse.** The jack carries 5 A. The adapter
  gives 3 A and limits itself at 110 to 150 % of that, 4.5 A at most: a short circuit never asks the jack
  for more than it carries (both datasheets, [power.md](hardware/power.md#no-fuse)). Another adapter
  only if its datasheet states a limit of 5 A at most.
- **PoE** goes inside the enclosure only if a small module fits cleanly; the drawer then opens on
  the network socket. Otherwise that version waits.
- **The HiFiBerry Amp4 is a second amp of the project**, with its drawer, beside the AMP Pro.
- **Circuits are ordered, not wired by hand**: the bridge and the circuits of the buttons become
  boards ordered at JLCPCB with their parts soldered (the buttons bare since D-72), from files kept
  in the repository. Wires end in JST SH plugs, 1.0 mm pitch, each with its own number of pins. Boards for the light sensor and the
  encoder wait for their price. Reason: the board built by hand took long, takes room, and nobody
  else could make it again.
- **One bridge board for both amps.** It plugs on the pins that both have on top, with the numbering
  of a Raspberry Pi, and takes the place of the board built by hand. The RP2040 itself is on it, no
  module. Its USB goes to the Luckfox by a JST SH plug of 4 pins or by soldered wires; a USB-C socket
  on the same lines serves to flash it from a computer, one of the two at a time.
- **Next radio built**: Amp4, mains, light sensor, Standby button; no Snooze button, no battery, no
  PoE.

Still open: a board on which the Luckfox and the amp both plug, so that hardly any wire is left.

## D-67 — The radio comes in versions, all its files in the repository (2027-01-01): decided
One chooses a supply (battery module, mains adapter alone, or PoE) and two options, each on its
own: the Snooze button and the light sensor. PoE depends on a small module that fits cleanly inside
the enclosure; without one, that version waits. For each version the repository holds what it takes
to build it: choice guide, bill of materials, wiring, assembly plan, and the STL and 3MF files,
which were not tracked until now. Reason: not everyone needs a radio that plays without mains, and
the battery module is the heaviest and the least simple part to wire.

How the versions without a battery are powered, the condition on PoE, and the second amp one can
choose, are in D-68.

## D-66 — HE-AAC is decoded by our own copy of ruaac (2026-12-31): decided
symphonia keeps AAC-LC. HE-AAC v1 and v2 go to a copy of the crate `ruaac` 0.2.0 (MIT) kept in
`src/app/vendor/`, whose six `unsafe` blocks are replaced by checked accesses. Reasons: compared
with ffmpeg on six web radios, it differs only while the stereo of three of them starts, for 50
ms; it allocates nothing while it plays, survives damaged streams better than the others, and
takes 5 % of the core of the RV1106. Left out: libfdk-aac (its license is not compatible with the
GPL), the ports of FFmpeg without its notices, and the decoders that need 60 to 90 % of the core.

Prices accepted: the crate is young and has one author, so we maintain the copy; its parametric
stereo is the baseline one, so the stereo image is approximate on a stream with 34 bands or phases.

## D-65 — A known version gives its tries back as soon as it runs (2026-12-31): decided
A version confirmed once on a device is confirmed again a few seconds after the app runs, instead of
one minute after its start (D-37, D-59). Reason: each start uses a try of its slot, and three power
cuts within a minute sent a good version back to the older one, which was found on the board. A new
version still has to hold its minute. In return, a known version that starts to crash in a loop
after those seconds is no longer left by itself: the way back is by hand, as in D-59.

## D-64 — A one-shot alarm rung here is turned off on the server (2026-12-31): decided
When the server is away at the due time, the device rings a one-shot alarm by itself; at the return
of the server it turns that alarm off there, as LMS does when it rings one. Reason: without it the
alarm set "Once" rang again at the next checked day. Only the alarm that rang is concerned,
unchanged since, and within 12 h: later somebody may count on it for the next day, and an alarm
must never be missed (D-55).

## D-63 — The board stays off Wi-Fi 6 (2026-12-29): decided
The Wi-Fi driver of the Pico Ultra W is loaded with `he_on=0`: the link is Wi-Fi 4, 65 to 78 Mbit/s
instead of 114. Reason: in Wi-Fi 6 the firmware of the chip sometimes sends a frame again with a
field it does not announce; the access point then drops all that follows, until the board joins
again. Seen in a capture on 2026-12-29. A FLAC stream needs about 1 Mbit/s: the slower rate is not
heard. To look at again with a new firmware of the chip.

## D-62 — What the hardware adds or reports is a key of its config (2026-12-29): decided
The delay after the sound card (`audio.output_delay_ms`), the port where the bridge reports the
state of the amplifier (`audio.status_port`) and the marker of a repaired data partition
(`paths.data_repaired`) are optional keys, absent by default (D-15, D-50). Reason: the delay belongs
to the device, while the `playDelay` of LMS is lost with a new server or a player reset. The app
reads the status of the amplifier and tells it in the log only: it never acts on the amplifier, the
bridge does (D-43).

## D-61 — The knob sets the volume of a ring, never under 10 % (2026-12-29): decided
While an alarm rings, the knob moves the volume of what is heard, the stream of LMS or the built-in
sound, and works without a server. The choice holds for this ring and the ones after its snoozes; the
volume saved in the alarm stays. It never goes under 10 %, like the volume set on the screen (D-48).

Reason: the built-in sound covers a silent server at the volume of the alarm, and nothing on the
device could change it. A knob turned to zero by a sleeper would be a missed alarm (D-55). Task:
SQ-186.

## D-60 — A missing sound card holds the music, ten seconds at most (2026-12-29): decided
When the audio device cannot be opened or goes away, the player keeps the track and tells LMS
nothing, as squeezelite does. After ten seconds the app asks LMS to pause, and says on the screen
that the sound output is not found. In a sync group there is no pause: the track is read in
silence at the pace of the group, because a held master would stop the other rooms. A ring is
never paused.

Reason: until now the player answered that it could not play, so LMS skipped through the whole
queue, the one of the other rooms of the group included. The limit is there so that a card plugged
back hours later does not start the music by itself. Task: SQ-185.

## D-59 — A version that worked once is judged on the app alone (2026-12-29): decided
A slot is confirmed when the app runs with its sound and its screen (D-37). Once a version has been
confirmed on a device, its next starts only ask that the app runs: a missing sound card or screen
is told in the log and does not lead to a reboot any more. Reason: the rollback protects against a
bad release, and going back repairs no hardware. Without its bridge the radio restarted every five
minutes until its slot had spent its tries, then fell back to an older version, both known to be
good. A version never confirmed still needs everything. In return, a known version that has turned
bad but still runs is no longer left by itself: the way back is by hand.

## D-57 — The board image carries the firmware of the bridge (2026-12-27): decided
The firmware of the RP2040 travels in the board image with its version, and the Luckfox flashes it
over USB when the bridge does not run that one, a way back by RAUC included. Reason: asked by the
human, since flashing by hand means taking the amp and the bridge out of the radio.

## D-58 — The PC verifies before the merge, GitHub after it (2026-12-27): decided
Amends D-32 (P-13). `main` still moves only through a PR, but what makes a PR green is one result,
given either by `bin/verify` run on its exact commit on the PC of the human, or by the full CI
when the PC is off or the PR comes from someone else. The CI of GitHub runs everything on `main`
after each merge; red there, nothing is merged until it is fixed. The LMS bench runs before the
merge only when the PR can change what it checks. No self-hosted runner: the repository is public,
and nothing that comes from GitHub may run on the PC. The rest of D-32 stands. Reason: the human's
choice; the runner of GitHub has 4 cores, the PC 64, and each merge makes every open PR run again.

## D-56 — Buttons and encoder on the RP2040 of the bridge (2026-12-27): decided
The encoder, the snooze pad and the standby button are wired to the RP2040-Zero of the bridge, with
its internal pull-ups, through a header that unplugs; the board sees them as a USB HID device.
Reason: the human wants no resistor and a simple connector. On the Luckfox the two top buttons share
an analog input that needs one and sends presses by itself while nothing is wired. In return, no
bridge means no buttons: the touch screen still does everything.

## D-55 — An alarm may ring once too often, never be missed (2026-12-27): decided
The time can now be set by hand, one step at a time. Moved past an alarm, the clock rings it by
catch-up; moved back, the alarm was taken as already rung and stayed silent at its real time, while
the screen and the RTC still announced it. From now on a clock set by hand to before the last ring
forgets that ring. Set back otherwise, it no longer counts the last ring once that ring is more than
the catch-up window (10 minutes) ahead. A smaller correction, that of the network time, does not
ring an answered alarm again. The first network time after its switch on the screen counts as set by
hand. Reason: between a ring too many and a morning without an alarm, the first is
the lesser harm. Decided by the session during the review of SQ-139; the human may change it.

## D-54 — The off view, and the player that turns itself off (2026-12-26): decided
Off, the Clock grows, the next alarm goes small at the very bottom and the menu key disappears. A
touch turns the player on and shows the normal Clock. When nothing plays for a while, the player
turns itself off again; Settings says after how long. The look, day or night, stays that of the
hour (D-52). Reason: the human's own design, in place of the variants of round 11. Off is the power
of the player in LMS: turning it on by touch does not start the music again, turning itself off
never cuts something that plays, and an alarm rings from there as before. This replaces the point
of SQ-134 where a touch leaves the power as it is.

Chosen on round 14 the same day: the key "Turn off" at the top left of the menu, and the delay in
Settings, from 1 minute to "Never", 5 minutes at first. LMS is told when the player turns itself
off, as when a person does it. Turning on is animated: the time slides to its place on the normal
Clock while the other elements slide and fade in or out. Reason: the human wants some life there.

## D-53 — The screen shows the battery when there is one (2026-12-26): decided
The app reads the charge of the backup battery but shows it nowhere. The human wants an indicator,
present only when the battery module answers or when the TOML says there is one: a device without a
battery shows nothing about it (D-50). The mockup comes first (round 13, SQ-133), then the code.

Chosen on the mockups: on battery only, an icon and a word on the Clock, the icon alone in the
corner of every other page; a percentage or a bar, as Settings says; low from 20 %, and the light
goes down only then. Measured on the board the same day: the charge deduced from the voltage loses
about 20 points as the charger leaves, so no level shows while charging and the smoothing starts
again when the source changes.

## D-52 — Standby shows the Clock of the hour (2026-12-26): decided
When LMS powers the player off, or when the standby button does, the screen shows the Clock: the day
one by day, the night one at night. The hours of the night are set in Settings. Reason: choice of
the human, in place of the night Clock at any hour. The screens for the hours come from SQ-133.

## D-51 — A real layout for wide screens (2026-12-26): decided
On a screen that is not nearly square, 1024×600 for example, the app shows a square in the middle.
The human wants it to use the whole width. The mockups come first (SQ-136), then the code, one
family of screens after the other. This ends the "only one implemented for now" of D-16; the models
still ignore the size of the screen.

## D-50 — The settings of a device come from its config (2026-12-26): decided
Settings gets what belongs to the hardware: brightness, light sensor and what comes later. The app
does not know the device it runs on, so whoever makes a platform says in the TOML which of these
settings exist, and the screen shows only those. Reason: requested by the human, Melosik must stay
independent of the hardware (D-15). The screens and the keys of the config come from SQ-133.

## D-49 — A patched copy of Slint's LinuxKMS backend in our tree (2026-12-25): decided
On the board Slint draws the whole page at every frame, in slow memory: 56 ms to move the time and
the bar, against 2 ms in ordinary memory. Version 1.19.1 is the newest and its development branch
has the same code, so the fix lives here: the published crate in `src/app/vendor/`, with as few
lines changed as possible and the list of them next to it (SQ-128). A platform layer of our own was
ruled out: much more code to keep for the same result. The copy goes away with the first Slint that
has the fix.

## D-48 — Behaviour of the alarms and of the queue on the screen (2026-12-24): decided
Answered by the human on a list of proposals:
- **Minimum volume of an alarm**: 10 % on the screen, for one alarm and for the default one, by the
  keys and by the knob. A lower value set in LMS is shown and rings as it is.
- **Two servers and the automatic search**: when the usual server goes away and another one is
  found, the alarms of the usual one are kept and ring with the built-in sound. Only a server
  changed by hand replaces them (SQ-113).
- **Stop during a snooze**: a key on the Clock ends it. Drawn first (SQ-114).
- **"Current playlist"** becomes an entry of "Pick a source", so that an alarm can go back to it.
  Drawn in the same round.
- **The player's switch of LMS is off**: turning an alarm on turns the switch on again, and the
  other enabled alarms come back with it. If LMS refuses, the banner "Alarm saved, but off" stays.
  Both as built.
- **Moving a track in the queue**: the dashed frames of the places it can go are kept.

## D-47 — Enclosure A: the parts nobody sees, and the bridge board (2026-12-24): decided
Chosen by the human on the proposals of SQ-110:
- standby cap printed, flush with the top, instead of the B32-1610 cap that stands 1.5 mm proud;
- rear cap held by eight more magnets Ø6 × 2, so that it comes off without a tool;
- four stick-on feet, bought: the air enters through the floor;
- back of the chamber as a separate plate, screwed and sealed: the body prints either way and the
  chamber keeps its volume;
- switch of the UPS module behind the rear cap (X 216.5, Z 58): the cap comes off to use it;
- USB link of the bridge: wires soldered under the Luckfox, on the pads of its USB-A port. That port is
  closed off at the rear and not usable: the Luckfox has one USB host, and the bridge takes it;
- bridge board built on a prototyping board, not ordered from a PCB maker, and held by its 40-pin
  header alone: it is light. No printed support, no holes for screws.

Refused: the cable out through the niche and back in through a hole of the drawer plate, a starter
`.kicad_pcb`, the printed support of the bridge board.

Amended by the Hublot form (D-45) and this decision:
- D-9: the 210 × 120 × 125 mm box becomes the Hublot form, with a removable rear cap split at Y 125, a
  separate face and a plinth. The radiator on the left and the three-level drawer stay;
- D-10: the hinged snooze bar becomes a pad on four leaves, and the standby cap a printed one. The
  switches, the encoder and the knob stay;
- D-41: the window of the light sensor at (136, 90) becomes a Ø3.5 mm hole at (117, 102), the sensor
  3.0 mm under the surface. The place of the chip on its module and the lux test stay open.

Still open at that date: the way up of the parts on the bed and the length of the screen ribbon, both
decided since: [enclosure-a.md](hardware/enclosure-a.md).

## D-46 — Enclosure A: finish, rear cap and printer (2026-12-23): decided
Chosen by the human on the round 2 page of SQ-99:
- face printed in matt black, left as printed: the glass melts into it;
- ring with a pewter look (metallic wax on black) in the end, in the colour of the body on the
  first prototype;
- rear cap with a field of small holes in front of the passive radiator: 16 cm² of opening, air
  under 7 m/s by calculation;
- sand body. The first prototype is printed in matt PLA and left as printed; paint is decided
  after seeing it;
- printer: Bambu Lab H2D, 325 × 320 × 325 mm with one nozzle, 300 mm wide with two
  (<https://bambulab.com/es/h2d/tech-specs>, read on 2026-12-23): the body is printed in one part.

Measured by the human: 3.34 mm for the whole screen, 1.35 mm at the rim of the glass with the tape
already on it. The model assumed 6 mm and 1.3 mm.

Matt PLA is for the prototype only: it softens from 52 to 58 °C (heat deflection in Bambu Lab's
data sheet), which a radio left in the sun or a warm amp can reach. The final material is still
open, PETG or ASA. The tape of the screen stays the only thing that keeps the glass from leaving
by the front: this was told to the human, who has not answered on it.

## D-45 — Enclosure A takes the Hublot form (2026-12-23): decided
Chosen by the human among the three directions of SQ-99, whose starting point was the refusal of
the box of D-9 (square, visible screws, proud speaker guard): a pill-shaped face that gets squarer
towards the back, a bare speaker behind a clean ring that hides its screws, no fabric (the human
does not know how to make it), a snooze pad hollowed along its length. Asked with it:
- the glass of the screen flush with the front panel, held by its own tape;
- the passive radiator less visible at the back;
- parts printed for the most part, then finished by hand; nothing that needs a machine shop.

The colour is still open. The outer size grows to about 245 × 152 × 146 mm; the 9° tilt, the
chamber of about 1.1 L and the drawer that leaves from the back stay. D-10 and D-41 will be
amended with the final form.

## D-44 — The RP2040-Zero is soldered under the bridge board (2026-12-23): decided
Chosen by the human over the two ways to keep it on top (thin spacer, or cut-out in the
board): on top there are 6 mm, under the wing 22 mm. An ordinary 2.54 mm pin strip fits, no
part is added and the ground plane stays whole. The whole module stays past the edge of the
amp, like the wing (SQ-100).

## D-43 — The bridge drives the control lines of the amp (2026-12-23): decided
Asked by the human for the board that replaces the jumper wires: the RP2040 drives the booster,
/ENABLE and /MUTE of the AMP Pro and reads /ERROR, in the order and with the delays of the Linux
driver (`ma120x0p.c`, `merus-amp` overlay): booster, then enable, then mute released only while
playing. /ENABLE goes through a transistor, its 4.2 V being over what an RP2040 pin stands. Every
line falls to its safe state while the bridge is in reset or without power. Schematic:
`hw/bridge-board/` (SQ-100); firmware: SQ-101.

## D-42 — Back returns to the screen one came from, the menu included (2026-12-23): decided
Asked by the human after using the app: Menu > Alarms > back led to Now playing. Back always
undoes the last step: a page chosen in the menu goes back to the menu, a page opened by a link
goes back to the page that holds the link, a level of Browse to the level above at the row left.
D-40 stands: a page chosen in the menu may show the menu key instead of back, both lead to the
menu.

## D-41 — Light sensor under the top, behind the snooze bar (2026-12-22): decided
The light sensor sits under the top of enclosure A, window centred on X 136, Y 90: behind the
snooze bar, left of the knob. Reason: the human's choice among the three free places, and the
one with the most room around the module (7.8 mm against 2.8 mm); the front panel has no free
place. Still to do before the window is drilled: measure where the chip sits on the module, and
run the lux test, which can still refuse the place. Details:
[hardware/enclosure-a.md](hardware/enclosure-a.md#places-for-the-light-sensor).

## D-40 — Browse root header: Menu key (2026-12-20): decided
At the root of Browse the header shows the Menu key, as on every other first-level screen;
the Back arrow appears from the second level. Reason: the human's choice, which follows the
navigation rule that a page opened from the menu shows the Menu key; the mockup draws the
Back arrow at the root too.

## D-39 — Alarm screen font sizes as glyph subsets (2026-12-20): decided
Exception to D-38. The alarm screens add three font sizes that carry only the glyphs they
draw: 56 px (alarm list times) and 120 px (alarm editor digits) with the digits and ":", 48 px
(Snooze and Stop) with the EN and FR catalogue labels, texts that never come from LMS. The
ringing time keeps the 200 px clock size of the SPEC (the mockup draws 190). Reason: the
human's choice (option B), against reusing the 36 and 80 px sizes or adding the new sizes
with every glyph; the subsets are estimated at under 0.5 MB of binary, not measured yet. A
host test checks that each subset covers the catalogue strings drawn at its size.

## D-38 — Glyph set kept whole at every size (2026-12-20): decided
Completes D-36. Every embedded glyph (Latin-1, Latin Extended-A and B, Greek, Cyrillic) is
kept at every font size and every screen side, clock digit sizes included: the armv7 binary is
199.6 MB stripped, 22.6 MB in the zstd squashfs, and `rootfs.img` goes from 17.2 to 29.4 MiB,
well inside the 512 MiB slots of D-34. Reason: the human's choice (option a of the table in
[software/ui.md](software/ui.md)), against dropping the 1080 px side or the largest digit
sizes; the glyphs are demand-paged `.rodata`, so RAM holds only the pages drawn. Dropping the
sides a product does not ship stays the lever if the flash or the page cache gets tight.

## D-37 — A/B update: U-Boot environment and boot tries (2026-12-19): decided
Approved by the human for SQ-9. The U-Boot environment keeps its 32 KiB partition as two
16 KiB copies, so a power cut during a write always leaves one valid copy. Each slot has three
boot tries; when no slot in the boot order has any left, the counters go back to three.
Bundles older than the running system are refused: going back means rebuilding the old
version with a higher number, or reflashing. The first flash with this layout is a full
reflash. Reason: nothing is on the board yet, so the layout costs nothing to change now.
Also approved: a fresh flash boots with `BOOT_ORDER=A` only; both bootargs carry `panic=5`;
five minutes after boot, an unconfirmed slot reboots only when another slot of the order has
tries left; bundles carry the compatible `melosik-pico-ultra-w`. Details:
[software/system.md](software/system.md#pico-ultra-w-image).

## D-36 — Glyphs beyond Latin-1 (2026-12-19): decided
Amends D-27. The embedded glyphs add Latin Extended-A and B, Greek and Cyrillic, as far as
the embedded font covers them; the binary grows. CJK, Arabic, Hebrew and emoji still show
blanks. Reason: the human's choice, against a visible substitute or run-time rendering, which
costs RAM and CPU on the Cortex-A7 (SQ-54).

## D-35 — Images published with the Wi-Fi firmware (2026-12-19): decided
Images are published with the AIC8800DC Wi-Fi firmware as the Luckfox SDK ships it, without a
license file. Reason: the human's choice; the board has no other network.

## D-34 — Board image: app built outside Buildroot, eMMC layout (2026-12-19): decided
The app is cross-built for armv7 in the Rust container, as `bin/build` does for CI, and the
Buildroot package only installs the binary. The image's glibc toolchain is built by Buildroot
and must stay at or above the glibc the binary is limited to (`SQ_ARMV7_GLIBC_MAX`). eMMC
layout: boot A and B 32 MiB each, rootfs A and B 512 MiB each (squashfs), `/data` ext4 the
rest; changing it later erases `/data`. The only image is the development one (dropbear,
root without password on the serial console); a release image drops both. Reason: one Rust
toolchain and one set of checks for CI and the image; the 17 MB rootfs leaves RAUC room in
512 MiB slots on the 8 GB eMMC.

## D-33 — Bridge firmware in Rust on embassy (2026-12-19): decided
The RP2040 bridge of D-30 runs a Rust firmware on embassy-rp and embassy-usb: a USB Audio
Class 1 device written on embassy-usb's isochronous endpoints, with an asynchronous feedback
endpoint, I2S through PIO, and the amp set up over I2C. What needs no hardware (feedback,
format table, volume, amp register sequences, supervision) is a `core` crate tested on the
host with blocking coverage; `bin/build` and `bin/test` build and test the bridge in CI.
VID:PID `1209:0001` is the pid.codes test pair, not for a product. Reason: the human's order
(Rust if embassy carries the contract, else C with the Pico SDK and TinyUSB); the stack spike
found no blocker, and one language keeps one toolchain and one CI for the app and the bridge.
C stays the fallback if the bench shows a blocker.

## D-32 — `main` moves only through a PR with a green CI (2026-12-19): decided, amended by D-58
Amends D-31. Nothing is pushed directly to `main`, board commits included: every change
reaches it through a PR whose CI (`bin/verify`) is green on its head, and the session merges
it with `gh pr merge --merge` once the review approves. A merge commit rather than a squash:
the local `main` then follows `origin/main` by fast-forward. The closing commit of a task
(board, `REPRISE.md`, archived task file) is the last commit of its PR; other board updates
travel with the next PR. `main` is protected on GitHub: the `verify` check is required (and
`lms-bench` since P-12), the branch must contain the latest `main`, no direct or force push,
administrators included. The local `bin/verify` is no longer a merge
condition. A task with a board protocol is merged once
everything is green on the host and stays ⏸ with its protocol; after three review cycles the
session chooses between a short fourth round and a follow-up task, and tells the human. Still
with the human: force push, tags, branches outside `sq-*`, other GitHub settings, the concept
page, purchases, product and hardware choices. Reason: the human's choice; a PR exists to run
the CI and keep `main` green, and the session merges on its own.

## D-31 — Task branches pushed by the session, merged locally (2026-12-19): decided
Once the CI of SQ-23 is on `origin/main`, the session pushes the task branches
`sq-<n>-<word>` and opens a draft PR for each without asking each time, so that the CI runs on
every task. A task is merged locally with `--ff-only` once its CI is green and its review
approves; the human pushes `main`, and GitHub marks the PR merged when `main` contains it.
Every other push still needs the human's approval: `main`, a tag, a force push, a branch
outside `sq-*`. Reason: the human's choice; the CI has to run on the branches while `main`
stays in the human's hands.

## D-30 — Audio through a USB to I2S bridge on an RP2040 (2026-12-19): decided
The RGB screen of the Pico Ultra W takes the pins of its I2S0 bus, so the board cannot have
the screen and I2S at the same time. This is the human's reading of the pinouts; the pin list
is still to be cited in `hardware/cpu-display.md`. The audio therefore leaves the Luckfox
over USB: an RP2040 board on its USB-A port shows up as a standard USB audio card and drives
the amp in I2S, and sets it up over I2C. The board image needs only `snd-usb-audio`, and
neither I2S in the device tree nor an amp driver. The app sees an ALSA card like any other
(D-15). The human has the RP2040 boards in hand: a Raspberry Pi Pico for the bench, and for
the enclosure an AYWHP RP2040-Zero, a clone of the Waveshare RP2040-Zero; its LED takes the
standard GRB order (measured 2026-12-19). The firmware is in Rust if embassy can carry a USB
audio device with feedback, in C with TinyUSB otherwise; SQ-42 settles it in its first step.
The bridge firmware is SQ-42, the board side SQ-5.

## D-29 — On-screen language (2026-12-19): decided
The device shows English by default, with a complete French translation. Every on-screen
string goes through the translation catalogue, and a UI task ships both languages. The HTML
mockups show the English labels.

## D-28 — Amp (2026-12-19): decided
Both boards are in hand for prototype A: the Innomaker AMP Pro already, the HiFiBerry Amp4
ordered. The prototype starts with the AMP Pro (MA12070P), specified from 9 V; the Amp4
(TAS5756M) is tried when it arrives, on the battery down to 9 V. The human chose this order
on the same day, reversing a first draft that started with the Amp4. Both are driven by the
RP2040 bridge (D-30), so no Linux driver is ported. The Louder is not bought. Replaces D-6.

## D-27 — Pre-rendered glyphs (2026-12-17): decided
The UI draws its text from glyphs pre-rendered at build time (`EmbedForSoftwareRenderer`,
sizes in `SLINT_FONT_SIZES`), not rasterized at run time. Reason: on the board, under audio
load, `list` runs at 44.9 fps against 40.6, p95 31 ms against 35; the 14 MB they add to the
binary fit in the 8 GB of eMMC, and peak RSS is 1.6 MB lower. Consequence: every size and
scale is listed at build time; a scale that is not listed (another screen, `--diagonal-mm`)
uses the nearest size, with slightly fuzzy text. Results:
[software/ui.md](software/ui.md#board-results).

## D-26 — RV1106 kept, Slint software rendering confirmed (2026-12-17): decided
The Pico Ultra W (RV1106G3) stays the prototype board: no fallback to RK3566 (D-2), and D-3
is confirmed. Reason: the SQ-3 bench, 720×720 over DRM, stays above the 40 fps threshold
idle and while the app plays a FLAC: 48.4 to 50.2 fps on `slide` and `grid`, 40.6 to 48.5
on `list`; the panel refreshes at 48.9 Hz. Limit: scrolling saturates the single core under
audio load and shows small hitches (p95 up to 35 ms). The real screens must redraw less
than the bench; the RK3506 of the probable target (D-2) has three cores. Results:
[software/ui.md](software/ui.md#board-results).

## D-25 — squeezelite options carried over (2026-12-15): decided
The app accepts the squeezelite options `-n -m -s -o -a -b -r -p -V -C -l -u -R` where they mean
the same thing (`-a` only as `<ms>:<periods>`, `-r` without its `:<delay>` part); the others are
refused, each with its reason in [software/config.md](software/config.md#command-line-options).
Amended 2026-12-18: `-u` and `-R` are accepted without a recipe and mean `audio.resample = "auto"`: only the rates missing from `rates` are converted, with one fixed quality; a recipe is refused.
Reason: squeezelite users keep their command lines for what the app does; the other options
cover features it does not have or sets elsewhere.

## D-24 — Coverage threshold 90 % of lines (2026-12-15): decided
Line coverage of the whole `src/app` workspace, measured by cargo-llvm-cov, blocking at 90 % in
`bin/test` and in CI; the threshold never decreases. Exclusions are listed with their reason in
`src/app/coverage-exclude.txt`. Details: [software/tests.md](software/tests.md). Reason: the
logic does no input/output and is tested on the host; only thin adapters and the entry point
are left out.

## D-23 — Equalization in the player (2026-12-15): decided
Speaker correction, high-pass and limiter run as biquad filters and a limiter on the audio
thread of the app; no CamillaDSP. Reason: no ALSA loopback and no second process on the
single core, and the same config on every machine. Built by SQ-18; see
[software/audio.md](software/audio.md#equalization).

## D-22 — Local alarm in the app, option A (2026-12-15): decided
The local alarm lives in the app, with a supervisor that restarts it, an internal watchdog and
catch-up at start; no separate alarm daemon. Reason: the player is built in (D-17), so a daemon
would need a second or a shared audio output; a restart within seconds plus catch-up covers a
crash. Rules: [software/alarm.md](software/alarm.md) and
[software/architecture.md](software/architecture.md#player-and-controller). Built by SQ-8.

## D-21 — License GPL-3.0-or-later (2026-12-15): decided
The whole repository is under GPL-3.0-or-later (`LICENSE`). Reason: on embedded targets, Slint
is usable without a commercial license only under GPLv3, since its royalty-free license
excludes embedded; squeezelite, the reference player, is also GPLv3. Dependencies must be
compatible; CI checks it (SQ-2). Slint is GPL-3.0-only, so the `melosik` binary, which links
it, is in effect distributed under GPL-3.0; GPL-3.0-or-later allows it.

## D-20 — Project language: English (2026-12-15): decided
Code, docs, task files, board, skills and agents are in English. The concept page, the HTML
mockups and the text of the `hw/` generators move to English in SQ-24. Exchanges
with the human stay in French. Reason: project published on GitHub, open to contributions.

## D-19 — Name Melosik, repository github.com/raoulh/melosik (2026-12-15): decided
The project is called Melosik; it is published on GitHub, public repository `raoulh/melosik`,
logo in `logo/`. Identifiers: crates `melosik-*`, binary `melosik`, config in `/etc/melosik/`
and `$XDG_CONFIG_HOME/melosik/`, worktrees `.wt/SQ-<n>-melosik`. Tasks keep the SQ prefix; the
local folder keeps its name until the human renames it. The repository uses SHA-256 object
IDs, the format of the GitHub repository. Reason: the human's choice.

## D-18 — All app code is tested in CI (2026-12-15): decided
Every change goes through a blocking CI: format, lint without warnings, unit and integration
tests, measured coverage with a blocking threshold, cross builds. Code that touches the
hardware is reduced to thin adapters behind traits, tested with fakes; what can only be proven
on the board has a validation protocol. The remote CI runs the same commands as `bin/verify`,
in the same container image. Reason: requested by the human. Coverage threshold: D-24. Forge:
GitHub (D-19); remote CI: SQ-23.

## D-17 — The app replaces squeezelite and Jive (2026-12-15): decided
A single app holds both roles of SqueezePlay on the Squeezebox Radio. As an LMS player, it
handles SlimProto, the stream, decoding, audio output and sync. As a controller, it handles the
UI, Cometd, JSON-RPC and SlimBrowse. squeezelite and CamillaDSP are no longer planned in the
image: squeezelite remains only the reference player of the tests, and where equalization
lives is decided in SQ-1. Reason: requested by the human. A single process also shares the
RV1106's single core, and the audio output with the local alarm sound.
Consequence: the "squeezelite runs as is" reason of D-1 falls, and the player has to be
written (SQ-20, SQ-21).

## D-16 — UI adaptable to the screen size (2026-12-15): decided
The UI derives its dimensions from the size and density of the screen, and picks a layout
according to its shape. The 720×720 of the SPEC is the first layout and the only one
implemented for now. The 1280×400 strip of enclosure B, or another format, is added as a new
layout, without touching the models or the logic. No size in pixels is written outside the
theme tokens. Reason: requested by the human.

## D-15 — App portable to any Linux, hardware configured (2026-12-15): decided
The app depends neither on Rockchip nor on Luckfox. It builds and runs on any Linux (x86_64,
aarch64, armv7), full-screen KMS on the board or in a window on a desktop. Anything specific to
a board is set by a config file and command-line options, without recompiling: GPIO lines or
input devices of the controls, backlight, light sensor, battery gauge, RTC, ALSA output,
screen. A function absent from the config is disabled. Rockchip-specific code stays in
`src/system/` (Buildroot, device tree). Reason: requested by the human; a single base for the
prototype, the Lyra, an RK3566 and a development machine.

## D-14 — App in Rust (2026-12-15): decided
Reason: requested by the human. Slint is native to Rust. The uClibc toolchain of the RV1106 SDK
is not a common Rust target: the image toolchain is chosen in SQ-2 and SQ-4 (glibc or musl
proposed).

## D-13 — Repository organization (2026-12-14): decided
Monorepo. Board, task files, rules and decisions in `docs/`; hardware in `hw/`; code in
`src/`; tools in `bin/`. Driven by `claude --agent orchestrator` and typed agents.
Reason: requested by the human; a single project, no `pilot/` folder.
SQ-2 (build of `src/`) and SQ-10 (CAD generation) may extend `bin/` within their scope;
any other change to `bin/` goes through `docs/PROPOSALS.md`.

## D-12 — Local fallback alarm (2026-12): decided
Alarms are managed by LMS and backed up by a local alarm on the RTC, with an embedded alarm
sound, when the server or the network does not answer. Reason: a radio alarm clock that does
not ring during a network or mains outage is unusable. See
[software/alarm.md](software/alarm.md).

## D-11 — System (2026-12): proposed
Buildroot on the Luckfox SDK kernel, read-only rootfs, data partition, RAUC A/B update.
Reason: fast boot, reproducible image, automatic rollback.

## D-10 — Controls of enclosure A (2026-12): decided
Bourns PEC11R rotary encoder with 24 detents and Ø35 aluminum knob (Audiophonics 12121 and
18638), snooze bar hinged on two Omron D2F-01F, Omron B3F-4055 standby button and B32-1610
cap. All above the electronics compartment. Reason: the chamber is pierced only for the
speaker wires. See [hardware/controls.md](hardware/controls.md).

## D-9 — Enclosure A first (2026-12): decided
210 × 120 × 125 mm, front panel tilted 9°, closed chamber of about 1.1 L net with the passive
radiator on the left, three-level electronics drawer removable from the back on the right.
Depth raised from 100 to 125 mm: at 100, the speaker magnet touched the passive radiator.
Reason: the simplest to print and to tune. B and C wait. See
[hardware/enclosure-a.md](hardware/enclosure-a.md).

## D-8 — Speaker and passive radiator (2026-12): decided
Dayton RS100-4 (the planned ND91-4 is out of stock; the TCP115-4 stops at 5 kHz) and Dayton
DMA105-PR passive radiator. Reason: full range up to 20 kHz, in stock at Audiophonics; the
radiator lowers the tuning to about 68 Hz, against 128 Hz for the same chamber sealed (computed,
see [hardware/audio.md](hardware/audio.md#tuning)).

## D-7 — Power supply on a 3S battery (2026-12): proposed
UPS Module 3S (Waveshare, or the same at LAFVIN) and three 18650 cells: regulated 5 V for the
board and the screen, 9 to 12.6 V for the amp, seamless switchover, INA219 gauge. PoE only in a
version without battery. Reason: an amp on 5 V tops out around 3 W into 4 Ω.

## D-6 — Amp (2026-12): proposed, replaced by D-28
HiFiBerry Amp4 (TAS5756M, proven pcm512x driver). Alternatives: Innomaker AMP Pro (from 9 V,
driver to port, 48 kHz max), Louder Raspberry HAT (TAS5805M, cheaper, outside France).
See [hardware/audio.md](hardware/audio.md).

## D-5 — Interface (2026-12): decided
Blurred cover-art background and white text style, Cantarell, 88 px targets, three-color night
mode, rendering rules without GPU. Details: [design/ui/SPEC.md](design/ui/SPEC.md).

## D-4 — Prototype screen (2026-12): decided
Luckfox LF40-720720-ARK, 4″ IPS 720×720 on parallel RGB, GT911 touch. The Lyra Ultra W has
only DSI: a DSI screen has to be found (SQ-12).

## D-3 — UI in Slint (2026-12): decided
Slint on LinuxKMS in software rendering, without a compositor. Reason: same UI in software
rendering on RV1106 and RK3506, and on GPU on RK3566 if needed. To be confirmed by the SQ-3
benchmark; GPLv3 license chosen by D-21. Since D-15, the Slint backend is chosen at launch:
linuxkms on the board, winit on a desktop. Confirmed on the board on 2026-12-17 (D-26).

## D-2 — Luckfox boards (2026-12): decided for the prototype
Prototype on Luckfox Pico Ultra W (RV1106G3, 256 MB), probable target Lyra Ultra W (RK3506B,
512 MB), same form factor. Fallback to an RK3566 module if the benchmark gives less than about
40 fps: not needed, the benchmark gives 40.6 fps or more (D-26).

## D-1 — Linux on Cortex-A7 rather than ESP32-P4 (2026-12): decided
Reason: upstream squeezelite runs as is (codecs, sync, gapless); RAM integrated in the chip;
on the P4, Slint and LVGL both render in software in PSRAM, with no gain in smoothness.
Reviewed on 2026-12-15: the squeezelite reason falls with D-17; the other two hold.
