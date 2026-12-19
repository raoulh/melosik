# shellcheck shell=bash
# Host RAUC container: signs the bundles of bin/build and checks them in bin/test.
# Contract: bin/README.md.

# Development signing key, shared by the worktrees and never versioned. The production key
# stays with the human: docs/software/system.md, "Signing".
SQ_RAUC_KEYS=$SCRATCH/keys/rauc-dev

sq_rauc_image_tag() {  # sq_rauc_image_tag <worktree>
    local df=$1/src/system/container/rauc/Dockerfile
    [ -f "$df" ] || { echo "no $df" >&2; return 2; }
    echo "melosik-rauc:$(sha256sum "$df" | cut -c1-12)"
}

sq_rauc_image() {  # sq_rauc_image <worktree>
    local dir=$1/src/system/container/rauc tag
    tag=$(sq_rauc_image_tag "$1") || return 2
    if ! docker image inspect "$tag" >/dev/null 2>&1; then
        mkdir -p "$SCRATCH/cache"
        (
            flock 9
            docker image inspect "$tag" >/dev/null 2>&1 ||
                nice -n 19 docker build --label melosik.image=rauc -t "$tag" "$dir" >&2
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
    docker run --rm -u "$(id -u):$(id -g)" --label "melosik.task=$name" \
        --name "melosik-$name-rauc-$$-${SRANDOM:-$RANDOM}" --network none \
        -v "$wt:/work:ro" -v "$SCRATCH/cache:/cache" "${mounts[@]}" -e HOME=/tmp \
        "$tag" "$@"
}

# The development key and certificate, created once; the certificate is copied where the
# SDK container can read it, the key never leaves /keys.
sq_rauc_keys() {  # sq_rauc_keys <worktree>
    mkdir -p "$SCRATCH/cache/rauc-dev"
    if [ ! -f "$SQ_RAUC_KEYS/cert.pem" ]; then
        sq_rauc "$1" rw sh -c 'umask 077 && openssl req -x509 -newkey rsa:4096 -nodes \
            -keyout /keys/key.pem -out /keys/cert.pem -days 3650 \
            -subj "/O=Melosik/CN=Melosik development" 2>/dev/null' || return 2
    fi
    cp "$SQ_RAUC_KEYS/cert.pem" "$SCRATCH/cache/rauc-dev/keyring.pem"
}
