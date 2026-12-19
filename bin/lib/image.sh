# shellcheck shell=bash
# Board image container (Buildroot and the Luckfox SDK), sourced after rust.sh.
# Contract: bin/README.md.

# A Buildroot build saturates whatever it is given: it shares the host with timing benches.
SQ_IMAGE_JOBS=${SQ_IMAGE_JOBS:-16}

sq_sdk_image_tag() {  # sq_sdk_image_tag <worktree>
    local df=$1/src/system/container/Dockerfile
    [ -f "$df" ] || { echo "no $df" >&2; return 2; }
    echo "melosik-sdk:$(sha256sum "$df" | cut -c1-12)"
}

sq_sdk_image() {  # sq_sdk_image <worktree>
    local df=$1/src/system/container/Dockerfile tag
    tag=$(sq_sdk_image_tag "$1") || return 2
    if ! docker image inspect "$tag" >/dev/null 2>&1; then
        mkdir -p "$SCRATCH/cache"
        (
            flock 9
            docker image inspect "$tag" >/dev/null 2>&1 ||
                nice -n 19 docker build --label melosik.image=sdk -t "$tag" "$(dirname "$df")" >&2
        ) 9>"$SCRATCH/cache/sdk-image.lock" || return 2
    fi
    echo "$tag"
}

# sq_sdk <worktree> <cmd…>: runs in /work/src/system, output and caches in scratch/cache/.
sq_sdk() {
    local wt=$1 tag name
    shift
    tag=$(sq_sdk_image "$wt") || return 2
    name=$(basename "$wt")
    mkdir -p "$SCRATCH/cache/home" "$SCRATCH/cache/br-dl" "$SCRATCH/cache/ccache-sdk" \
        "$SCRATCH/cache/image/$name"
    docker run --rm -u "$(id -u):$(id -g)" --label "melosik.task=$name" \
        --name "melosik-$name-sdk-$$-${SRANDOM:-$RANDOM}" \
        -v "$wt:/work:ro" -w /work/src/system -v "$SCRATCH/cache:/cache" \
        -e HOME=/cache/home -e BR2_DL_DIR=/cache/br-dl -e BR_CACHE_DIR=/cache/ccache-sdk \
        -e MELOSIK_OUT="/cache/image/$name" -e MELOSIK_JOBS="$SQ_IMAGE_JOBS" \
        "$tag" nice -n 19 "$@"
}
