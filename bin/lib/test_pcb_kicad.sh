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
trap 'rm -rf "$FX" "$SCRATCH/cache/pcb/$(basename "$FX")" "$SCRATCH/cache/target/$(basename "$FX")"' EXIT
mkdir -p "$pcb/good"
cp "$SQ_LIB/testdata/pcb/"* "$pcb/good/"

expect 0 'no board in hw/pcb' "no board" sq_pcb_check "$SQ_LIB/testdata"
expect 1 'error: good: fab/good-gerbers.zip not found' "a board without fab/" sq_pcb_check "$FX"
mkdir "$pcb/good/fab"
cp "$SCRATCH/cache/pcb/$(basename "$FX")/good/fab/"* "$pcb/good/fab/"
expect 0 'good: 0 ERC and DRC errors; fab/ up to date' "a good board" sq_pcb_check "$FX"

# copy <board> <file extension> <sed script>: the good board with one change, its fab/ included.
copy() {
    local f
    cp -r "$pcb/good" "$pcb/$1"
    for f in "$pcb/$1/fab/"*; do mv "$f" "${f/good-/$1-}"; done
    sed -i -z -E "$3" "$pcb/$1/sample.$2"
    if cmp -s "$pcb/good/sample.$2" "$pcb/$1/sample.$2"; then
        echo "FAIL fixture $1: the board has not changed"
        failed=1
    fi
}
# From one pad of the resistor to the other: KiCad gives a track that touches no pad the net it
# crosses, which is no defect.
copy short kicad_pcb 's/\n\t\(segment/\n\t(segment (start 113.825 106) (end 112.175 106) (width 0.3) (layer "F.Cu") (net "\/GND") (uuid "5b0c2a6e-0d52-4c35-8f0e-6a6a1c6f4a11"))&/'
copy open-pin kicad_sch 's/\(label "IN"\n\t\t\(at 76\.2 46\.99/(label "IN"\n\t\t(at 86.36 46.99/'
copy swapped kicad_sch 's/(\(label ")IN("\n\t\t\(at 76\.2 46\.99)/\1GND\2/; s/(\(label ")GND("\n\t\t\(at 76\.2 54\.61)/\1IN\2/'
copy old-fab kicad_pcb 's/\(width 0\.3\)/(width 0.35)/g'
copy home-path kicad_pcb 's/\$\{KICAD10_3DMODEL_DIR\}/\/home\/someone\/models/'

report=$(sq_pcb_check "$FX" 2>&1)
red=$?
echo "$report"
expect 1 '' "one defect is enough" sh -c "exit $red"
errors() { grep -E "^error: (hw/pcb/)?$1[:/]" <<<"$report"; }
expect 1 '' "the good board stays green beside them" errors good
expect 0 'DRC shorting_items' "a DRC error" errors short
expect 0 'ERC pin_not_connected' "an ERC error" errors open-pin
expect 0 'DRC net_conflict' "a layout that does not follow its schematic" errors swapped
expect 0 'fab/old-fab-gerbers.zip is out of date \(sample-F_Cu.gtl\)' "fab/ out of date" errors old-fab
expect 0 'sample.kicad_pcb:[0-9]+: path of a home folder' "a private path" errors home-path

rm -rf "$pcb"/{short,open-pin,swapped,old-fab,home-path}
expect 0 'good-gerbers.zip: [0-9]+ bytes' "build" "$SQ_BIN/build" "$FX" --target pcb
made=$SCRATCH/cache/target/$(basename "$FX")/pcb/good
for f in good-schematic.pdf good.step good-top.png good-bottom.png fab/good-bom.csv fab/good-cpl.csv; do
    expect 0 '' "build: $f" test -s "$made/$f"
done
exit $failed
