# shellcheck shell=bash
# CAD container (build123d), sourced after rust.sh. Contract: bin/README.md.

sq_cad_image_tag() {  # sq_cad_image_tag <worktree>
    local dir=$1/hw/cad
    [ -f "$dir/Dockerfile" ] || { echo "no $dir/Dockerfile" >&2; return 2; }
    echo "melosik-cad:$(cat "$dir/Dockerfile" "$dir/requirements.txt" | sha256sum | cut -c1-12)"
}

sq_cad_image() {  # sq_cad_image <worktree>
    local dir=$1/hw/cad tag
    tag=$(sq_cad_image_tag "$1") || return 2
    if ! docker image inspect "$tag" >/dev/null 2>&1; then
        mkdir -p "$SCRATCH/cache"
        (
            flock 9
            docker image inspect "$tag" >/dev/null 2>&1 ||
                nice -n 19 docker build --label melosik.image=cad -t "$tag" "$dir" >&2
        ) 9>"$SCRATCH/cache/cad-image.lock" || return 2
    fi
    echo "$tag"
}

# The tree is read-only and the network off: a model file is data from a vendor.
sq_cad() {  # sq_cad <worktree> <output folder> <command> [args…]; the folder is mounted on /out
    local wt=$1 out=$2 tag name
    shift 2
    tag=$(sq_cad_image "$wt") || return 2
    name=$(basename "$wt")
    mkdir -p "$out"
    docker run --rm "${SQ_DOCKER_ARGS[@]}" -u "$(id -u):$(id -g)" --label "melosik.task=$name" \
        --name "melosik-$name-cad-$$-${SRANDOM:-$RANDOM}" --network none --cpus 4 \
        -v "$wt:/work:ro" -v "$out:/out" -w /work/hw/cad \
        -e HOME=/tmp -e PYTHONDONTWRITEBYTECODE=1 -e OMP_NUM_THREADS=4 \
        "$tag" nice -n 19 "$@"
}
