# shellcheck shell=bash
# Host RAUC container: signs the bundles of bin/build and checks them in bin/test.
# Contract: bin/README.md.

# Development signing key, shared by the worktrees and never versioned. The production key
# stays with the human: docs/software/system.md, "Signing".
SQ_RAUC_KEYS=${SQ_RAUC_KEYS:-$SCRATCH/keys/rauc-dev}

# A hash of every file the build reads: the Dockerfile and the BusyBox patches, if any, names
# included.
sq_rauc_image_tag() {  # sq_rauc_image_tag <worktree>
    local sys=$1/src/system sums
    [ -f "$sys/container/rauc/Dockerfile" ] ||
        { echo "no $sys/container/rauc/Dockerfile" >&2; return 2; }
    sums=$(
        cd "$sys" && LC_ALL=C || exit 2
        set -- container/rauc/Dockerfile
        for f in patches/busybox/*; do [ ! -e "$f" ] || set -- "$@" "$f"; done
        sha256sum "$@"
    ) || return 2
    echo "melosik-rauc:$(sha256sum <<<"$sums" | cut -c1-12)"
}

sq_rauc_image() {  # sq_rauc_image <worktree>
    local sys=$1/src/system tag
    tag=$(sq_rauc_image_tag "$1") || return 2
    if ! docker image inspect "$tag" >/dev/null 2>&1; then
        mkdir -p "$SCRATCH/cache"
        (
            flock 9
            docker image inspect "$tag" >/dev/null 2>&1 ||
                nice -n 19 docker build --label melosik.image=rauc -t "$tag" \
                    -f "$sys/container/rauc/Dockerfile" "$sys" >&2
        ) 9>"$SCRATCH/cache/rauc-image.lock" || return 2
    fi
    echo "$tag"
}

# sq_rauc <worktree> <keys mode: none|ro|rw> <cmd…>: worktree read-only at /work, caches at
# /cache; the signing key is mounted at /keys only when asked.
sq_rauc() {
    local wt=$1 keys=$2 tag name mounts=()
    shift 2
    tag=$(sq_rauc_image "$wt") || return 2
    name=$(basename "$wt")
    case $keys in
        none) ;;
        ro|rw) mkdir -p "$SQ_RAUC_KEYS"; chmod 700 "$SQ_RAUC_KEYS"; mounts=(-v "$SQ_RAUC_KEYS:/keys:$keys") ;;
        *) echo "sq_rauc: bad keys mode $keys" >&2; return 2 ;;
    esac
    docker run --rm "${SQ_DOCKER_ARGS[@]}" -u "$(id -u):$(id -g)" --label "melosik.task=$name" \
        --name "melosik-$name-rauc-$$-${SRANDOM:-$RANDOM}" --network none \
        -v "$wt:/work:ro" -v "$SCRATCH/cache:/cache" "${mounts[@]}" -e HOME=/tmp \
        "$tag" "$@"
}

# The development key and certificate, created once; the certificate is copied where the
# SDK container can read it, the key never leaves /keys.
sq_rauc_keys() {  # sq_rauc_keys <worktree> <keyring copy>
    mkdir -p "$(dirname "$2")"
    if [ ! -f "$SQ_RAUC_KEYS/cert.pem" ]; then
        sq_rauc "$1" rw sh -c 'umask 077 && openssl req -x509 -newkey rsa:4096 -nodes \
            -keyout /keys/key.pem -out /keys/cert.pem -days 3650 \
            -subj "/O=Melosik/CN=Melosik development" 2>/dev/null' || return 2
    fi
    cp "$SQ_RAUC_KEYS/cert.pem" "$2"
}
