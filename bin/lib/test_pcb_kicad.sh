#!/usr/bin/env bash
# usage: test_pcb_kicad.sh <worktree>: the checks of hw_pcb with the real KiCad, on copies of a
# small board, each with one defect.
# shellcheck source=common.sh
. "$(dirname "$(readlink -f "$0")")/common.sh"
# shellcheck source=expect.sh
. "$SQ_LIB/expect.sh"
# shellcheck source=kicad.sh
. "$SQ_LIB/kicad.sh"

FX=$SCRATCH/tmp/pcb-kicad-$(basename "$1")
pcb=$FX/hw/pcb
rm -rf "$FX"
trap 'rm -rf "$FX" "$SCRATCH/cache/pcb/$(basename "$FX")"{,.lock} "$SCRATCH/cache/target/$(basename "$FX")"' EXIT
mkdir -p "$pcb/good"
cp "$SQ_LIB/testdata/pcb/"* "$pcb/good/"

expect 0 'no board in hw/pcb' "no board" sq_pcb_check "$SQ_LIB/testdata"
expect 1 'error: good: fab/good-gerbers.zip not found' "a board without fab/" sq_pcb_check "$FX"
mkdir "$pcb/good/fab"
cp "$SCRATCH/cache/pcb/$(basename "$FX")/good/fab/"* "$pcb/good/fab/"
expect 0 'good: 0 ERC and DRC errors; fab/ up to date' "a good board" sq_pcb_check "$FX"

# copy <board> <file extension> <sed script>: the good board with one change, its fab/ included.
# On a board already there, one change more.
copy() {
    local f
    if [ ! -d "$pcb/$1" ]; then
        cp -r "$pcb/good" "$pcb/$1"
        for f in "$pcb/$1/fab/"*; do mv "$f" "${f/good-/$1-}"; done
    fi
    sed -i -z -E "$3" "$pcb/$1/sample.$2"
    if cmp -s "$pcb/good/sample.$2" "$pcb/$1/sample.$2"; then
        echo "FAIL fixture $1: the board has not changed"
        failed=1
    fi
}
# From one pad of the resistor to the other: KiCad gives a track that touches no pad the net it
# crosses, which is no defect.
short='s/\n\t\(segment/\n\t(segment (start 113.825 106) (end 112.175 106) (width 0.3) (layer "F.Cu") (net "\/GND") (uuid "5b0c2a6e-0d52-4c35-8f0e-6a6a1c6f4a11"))&/'
copy short kicad_pcb "$short"
copy quiet-rule kicad_pcb "$short"
echo '(version 1) (rule "quiet" (severity ignore) (constraint clearance (min 0.2mm)))' >"$pcb/quiet-rule/sample.kicad_dru"
copy open-pin kicad_sch 's/\(label "IN"\n\t\t\(at 76\.2 46\.99/(label "IN"\n\t\t(at 86.36 46.99/'
copy swapped kicad_sch 's/(\(label ")IN("\n\t\t\(at 76\.2 46\.99)/\1GND\2/; s/(\(label ")GND("\n\t\t\(at 76\.2 54\.61)/\1IN\2/'
copy old-fab kicad_pcb 's/\(width 0\.3\)/(width 0.35)/g'
copy home-path kicad_pcb 's/\$\{KICAD10_3DMODEL_DIR\}/\/home\/someone\/models/'

copy broken kicad_sch 's/\n\t\(symbol\n.*/\n/'
no_tracks='s/\n\t\(segment\n[^\n]*\n[^\n]*\n[^\n]*\n[^\n]*\n[^\n]*\n[^\n]*\n\t\)//g'
settings() { echo "s/\n\}/,\n  \"board\": {\"design_settings\": {$1}}\n}/"; }
copy short-warning kicad_pcb "$short"
copy short-warning kicad_pro "$(settings '"rule_severities": {"shorting_items": "warning"}')"
copy ignored kicad_pcb "$no_tracks"
copy ignored kicad_pro "$(settings '"rule_severities": {"unconnected_items": "ignore"}')"
copy excluded kicad_pcb "$no_tracks"
copy excluded kicad_pro "$(settings '"drc_exclusions": [["unconnected_items|105000000|105000000|e3a56d21-4179-494b-8487-0e796a775c8a|bf051ee8-1a09-475d-a370-d33189d6aec0", "wired by hand"]]')"

report=$(sq_pcb_check "$FX" 2>&1)
red=$?
echo "$report"
expect 1 '' "one defect is enough" sh -c "exit $red"
errors() { grep -E "^error: (hw/pcb/)?$1[:/]" <<<"$report"; }
expect 1 '' "the good board stays green beside them" errors good
expect 0 'DRC shorting_items' "a DRC error" errors short
expect 0 'DRC shorting_items' "a short lowered to a warning in the project" errors short-warning
expect 0 'ERC pin_not_connected' "an ERC error" errors open-pin
expect 0 'DRC net_conflict' "a layout that does not follow its schematic" errors swapped
expect 0 'fab/old-fab-gerbers.zip is out of date \(sample-F_Cu.gtl\)' "fab/ out of date" errors old-fab
expect 0 'sample.kicad_pcb:[0-9]+: path of a home folder' "a private path" errors home-path
expect 0 'broken: the layout was not compared' "a schematic that the DRC cannot read" errors broken
expect 0 'quiet-rule: ignored check: sample.kicad_dru' "a custom rule that hides a short" errors quiet-rule
expect 0 'ignored check: DRC unconnected_items' "unconnected items ignored in the project" errors ignored
expect 1 '' "and no other sign of them" grep -E 'ignored: DRC unconnected_items' <<<"$report"
expect 0 'wired by hand' "an excluded violation, with its reason" \
    grep -E '^excluded: excluded: DRC unconnected_items' <<<"$report"

rm -rf "$pcb"/{short,short-warning,quiet-rule,open-pin,swapped,old-fab,home-path,broken,ignored,excluded}
expect 0 'good-gerbers.zip: [0-9]+ bytes' "build" "$SQ_BIN/build" "$FX" --target pcb
made=$SCRATCH/cache/target/$(basename "$FX")/pcb/good
for f in good-schematic.pdf good.step good-top.png good-bottom.png fab/good-bom.csv fab/good-cpl.csv; do
    expect 0 '' "build: $f" test -s "$made/$f"
done
# --target pcb and hw_pcb run in two images: what the first makes has to pass the second.
rm -rf "$pcb/good/fab"
cp -r "$made/fab" "$pcb/good/fab"
expect 0 'good: 0 ERC and DRC errors; fab/ up to date' "the fab/ of the build passes the check" \
    sq_pcb_check "$FX"

# with_fake <shell script>: the check of the good board, the script in place of kicad-cli.
with_fake() (
    printf '#!/bin/bash\n%s\n' "$1" >"$FX/kicad-cli"
    chmod +x "$FX/kicad-cli"
    SQ_DOCKER_ARGS+=(-v "$FX/kicad-cli:/usr/local/bin/kicad-cli:ro")
    sq_pcb_check "$FX"
)
real='/usr/bin/kicad-cli "$@"'
expect 0 'good: 0 ERC and DRC errors; fab/ up to date' "a fake kicad-cli that changes nothing" \
    with_fake "$real"
expect 1 'error: good: the layout was not compared' "a comparison skipped without a word" \
    with_fake "$real | grep -v 'schematic parity'; exit 0"
expect 1 'error: kicad-cli does not start' "a kicad-cli that does not start" \
    with_fake "[ \"\$1\" != version ] || exit 1; $real"
exit $failed
