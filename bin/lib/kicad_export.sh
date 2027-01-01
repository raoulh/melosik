#!/usr/bin/env bash
# usage: kicad_export.sh <check|build> <board>/<project>…, run in the KiCad container.
# Writes to /out/<board>/. The boards are in /work/hw/pcb, read-only.
mode=$1
shift

# Without a table of the stock libraries, kicad-cli reports each of their parts as unknown; with
# all of them in it, ERC and DRC take half a minute to read them. So: those the boards name.
mkdir -p "$HOME/.config/kicad/10.0"
folders=("${@%%/*}")
folders=("${folders[@]/#//work/hw/pcb/}")
grep -rhoE --include='*.kicad_sch' --include='*.kicad_pcb' '"[^":]+:' "${folders[@]}" |
    sort -u | sed 's/^"\(.*\):$/(name "\1")/' >/tmp/libraries
for table in sym-lib-table fp-lib-table; do
    grep -F -e "(${table//-/_}" -e '(version ' -f /tmp/libraries \
        "/usr/share/kicad/template/$table" >"$HOME/.config/kicad/10.0/$table"
    echo ')' >>"$HOME/.config/kicad/10.0/$table"
done

# At its first start kicad-cli makes its folders. Started side by side, several try to make the
# same one, and those that lose can fail. So: all of them are made before, by one command, and the
# two that only the exports of the build make.
if ! kicad-cli version >/dev/null ||
    ! mkdir -p "$HOME/.cache/kicad/10.0/3d" "$HOME/.config/kicad/10.0/3d"; then
    echo "error: kicad-cli does not start, or its folders cannot be made"
    exit 1
fi

# kicad-cli leaves out, without a word, a layer that the board does not have.
layers=F.Cu,B.Cu,F.Mask,B.Mask,F.Paste,B.Paste,F.Silkscreen,B.Silkscreen,Edge.Cuts
for n in {1..30}; do layers+=,In$n.Cu; done

# run <step> <file expected> <cmd…>: the steps of a board run side by side.
run() {
    local log=$out/log/$1.log made=$out/$2 rc
    shift 2
    "$@" >"$log" 2>&1
    rc=$?
    # A missing 3D model fails the command, but the STEP file is there without that part.
    if [ $rc -eq 2 ] && [[ $made == *.step ]] && [ -s "$made" ]; then
        sed -n "s/^Could not add 3D model for /warning: $board: no 3D model for /p" "$log"
    elif [ $rc -ne 0 ] || [ ! -s "$made" ]; then
        echo "error: $board: $(basename "$log" .log) failed (rc=$rc)"
        tail -5 "$log"
        touch "$out/failed"
    fi
}

# When kicad-cli skips the comparison with the schematic, it ends with rc 0 and its report is that
# of a layout without a difference. Only this line says that it compared.
compared=$'(^|\n)Found [0-9]+ schematic parity issues(\n|$)'
drc() {
    local said rc
    said=$(kicad-cli pcb drc --format json --severity-all --schematic-parity --refill-zones "$@" 2>&1)
    rc=$?
    echo "$said"
    if ! [[ $said =~ $compared ]]; then
        echo "error: $board: the layout was not compared with its schematic"
        rc=1
    fi
    return $rc
}

failed=0
for arg in "$@"; do
    board=${arg%%/*}
    project=/work/hw/pcb/$arg
    stem=${arg#*/}
    out=/out/$board
    mkdir -p "$out/log" "$out/gerbers"
    run gerbers "gerbers/$stem-Edge_Cuts.gm1" kicad-cli pcb export gerbers --layers "$layers" --subtract-soldermask \
        --check-zones -o "$out/gerbers/" "$project.kicad_pcb" &
    run drill "gerbers/$stem-PTH.drl" kicad-cli pcb export drill --excellon-separate-th \
        -o "$out/gerbers/" "$project.kicad_pcb" &
    run placement placement.csv kicad-cli pcb export pos --format csv --units mm --exclude-dnp \
        -o "$out/placement.csv" "$project.kicad_pcb" &
    run parts parts.csv kicad-cli sch export bom --exclude-dnp \
        --fields Reference,Value,Footprint,LCSC --labels Reference,Value,Footprint,LCSC \
        -o "$out/parts.csv" "$project.kicad_sch" &
    if [ "$mode" = check ]; then
        run erc erc.json kicad-cli sch erc --format json --severity-all \
            -o "$out/erc.json" "$project.kicad_sch" &
        run drc drc.json drc -o "$out/drc.json" "$project.kicad_pcb" &
    else
        run schematic "$board-schematic.pdf" kicad-cli sch export pdf \
            -o "$out/$board-schematic.pdf" "$project.kicad_sch" &
        run step "$board.step" kicad-cli pcb export step --subst-models \
            -o "$out/$board.step" "$project.kicad_pcb" &
        for side in top bottom; do
            run "$side" "$board-$side.png" kicad-cli pcb render --side $side \
                -o "$out/$board-$side.png" "$project.kicad_pcb" &
        done
    fi
    wait
    [ ! -e "$out/failed" ] || failed=1
done
exit $failed
