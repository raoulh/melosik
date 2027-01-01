# shellcheck shell=bash
# KiCad container and the boards of hw/pcb, sourced after common.sh. Contract: bin/README.md.

# The same KiCad and libraries; the full image adds the 3D models, for the STEP and the pictures.
SQ_KICAD_IMAGE=kicad/kicad:10.0.9@sha256:a76312572fee46b01e877c387935de542c5715d5c538ae7a6b3557663e92cc10
SQ_KICAD_IMAGE_FULL=kicad/kicad:10.0.9-full@sha256:75ea7f8653b64b81df7c48a551b75fc5cc7bb5b477ebd3d7a5eff981763c9178

# The tree is read-only and the network off: a footprint or a 3D model is data from a vendor.
# bin/lib is mounted apart, on /tools: the worktree can be a test tree without bin/.
# sq_kicad <image> <worktree> <output folder> <command> [args…]; the folder is mounted on /out
sq_kicad() {
    local image=$1 wt=$2 out=$3 name
    shift 3
    name=$(basename "$wt")
    if ! docker image inspect "$image" >/dev/null 2>&1; then
        mkdir -p "$SCRATCH/cache"
        (
            flock 9
            docker image inspect "$image" >/dev/null 2>&1 || docker pull -q "$image" >&2
        ) 9>"$SCRATCH/cache/kicad-image.lock" || return 2
    fi
    mkdir -p "$out"
    docker run --rm "${SQ_DOCKER_ARGS[@]}" -u "$(id -u):$(id -g)" --label "melosik.task=$name" \
        --name "melosik-$name-kicad-$$-${SRANDOM:-$RANDOM}" --network none --cpus 4 \
        -v "$wt:/work:ro" -v "$out:/out" -v "$SQ_LIB:/tools:ro" -w /work \
        -e HOME=/tmp \
        "$image" nice -n 19 "$@"
}

# sq_pcb_export <check|build> <worktree> <output folder>: in <output folder>/<board>/, what
# kicad-cli makes of each board, then fab/, the files to order. Sets SQ_PCB_BOARDS. Every board
# is tried; 1 if one failed.
sq_pcb_export() {
    local mode=$1 wt=$2 out=$3 image=$SQ_KICAD_IMAGE list name rc=0
    [ "$mode" = check ] || image=$SQ_KICAD_IMAGE_FULL
    SQ_PCB_BOARDS=()
    list=$(python3 -I "$SQ_LIB/pcb.py" boards "$wt") || { echo "$list"; return 1; }
    [ -n "$list" ] || return 0
    mapfile -t SQ_PCB_BOARDS <<<"$list"
    rm -rf "$out"
    sq_kicad "$image" "$wt" "$out" bash /tools/kicad_export.sh "$mode" "${SQ_PCB_BOARDS[@]}" || rc=1
    SQ_PCB_BOARDS=("${SQ_PCB_BOARDS[@]%%/*}")
    for name in "${SQ_PCB_BOARDS[@]}"; do
        python3 -I "$SQ_LIB/pcb.py" fab "$name" "$out/$name" || rc=1
    done
    return $rc
}

# Locked: two runs on the same worktree write to the same folder.
sq_pcb_check() {  # sq_pcb_check <worktree>
    local out
    out=$SCRATCH/cache/pcb/$(basename "$1")
    mkdir -p "$(dirname "$out")"
    (
        flock 9
        sq_pcb_check_in "$1" "$out"
    ) 9>"$out.lock"
}

sq_pcb_check_in() {  # sq_pcb_check_in <worktree> <output folder>
    local wt=$1 out=$2 name rc=0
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
