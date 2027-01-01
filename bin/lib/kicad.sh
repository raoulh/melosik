# shellcheck shell=bash
# KiCad container and the boards of hw/pcb, sourced after common.sh. Contract: bin/README.md.

SQ_KICAD_IMAGE=kicad/kicad:10.0.9-full@sha256:75ea7f8653b64b81df7c48a551b75fc5cc7bb5b477ebd3d7a5eff981763c9178

# The tree is read-only and the network off: a footprint or a 3D model is data from a vendor.
# bin/lib is mounted apart, on /tools: the worktree can be a test tree without bin/.
sq_kicad() {  # sq_kicad <worktree> <output folder> <command> [args…]; the folder is mounted on /out
    local wt=$1 out=$2 name
    shift 2
    name=$(basename "$wt")
    if ! docker image inspect "$SQ_KICAD_IMAGE" >/dev/null 2>&1; then
        docker pull -q "$SQ_KICAD_IMAGE" >&2 || return 2
    fi
    mkdir -p "$out"
    docker run --rm "${SQ_DOCKER_ARGS[@]}" -u "$(id -u):$(id -g)" --label "melosik.task=$name" \
        --name "melosik-$name-kicad-$$-${SRANDOM:-$RANDOM}" --network none --cpus 4 \
        -v "$wt:/work:ro" -v "$out:/out" -v "$SQ_LIB:/tools:ro" -w /work \
        -e HOME=/tmp \
        "$SQ_KICAD_IMAGE" nice -n 19 "$@"
}

# sq_pcb_export <check|build> <worktree> <output folder>: in <output folder>/<board>/, what
# kicad-cli makes of each board, then fab/, the files to order. Sets SQ_PCB_BOARDS. Every board
# is tried; 1 if one failed.
sq_pcb_export() {
    local mode=$1 wt=$2 out=$3 list name rc=0
    SQ_PCB_BOARDS=()
    list=$(python3 -I "$SQ_LIB/pcb.py" boards "$wt") || { echo "$list"; return 1; }
    [ -n "$list" ] || return 0
    mapfile -t SQ_PCB_BOARDS <<<"$list"
    rm -rf "$out"
    sq_kicad "$wt" "$out" bash /tools/kicad_export.sh "$mode" "${SQ_PCB_BOARDS[@]}" || rc=1
    SQ_PCB_BOARDS=("${SQ_PCB_BOARDS[@]%%/*}")
    for name in "${SQ_PCB_BOARDS[@]}"; do
        python3 -I "$SQ_LIB/pcb.py" fab "$name" "$out/$name" || rc=1
    done
    return $rc
}

sq_pcb_check() {  # sq_pcb_check <worktree>
    local wt=$1 out name rc=0
    out=$SCRATCH/cache/pcb/$(basename "$wt")
    python3 -I "$SQ_LIB/pcb.py" private "$wt" || rc=1
    sq_pcb_export check "$wt" "$out" || rc=1
    for name in "${SQ_PCB_BOARDS[@]}"; do
        python3 -I "$SQ_LIB/pcb.py" check "$wt" "$name" "$out/$name" || rc=1
    done
    if [ $rc -eq 0 ] && [ ${#SQ_PCB_BOARDS[@]} -eq 0 ]; then
        echo "summary: no board in hw/pcb, nothing to check"
    fi
    return $rc
}
