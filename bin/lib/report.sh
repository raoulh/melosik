# shellcheck shell=bash
# Tells GitHub the result of a full verification as a commit status, sourced after common.sh.
# The texts are public: constants only, never a path nor a host name.

# Not the name of a job of the workflow: GitHub requires both when a check and a status share it.
SQ_STATUS_CONTEXT=pc/verify

sq_github_slug() {  # sq_github_slug <worktree>
    local url
    url=$(git -C "$1" remote get-url origin 2>/dev/null) || return 1
    [[ $url =~ github\.com[:/]([A-Za-z0-9._-]+/[A-Za-z0-9._-]+)$ ]] || return 1
    echo "${BASH_REMATCH[1]%.git}"
}

# sq_check_pushed <slug> <full sha>: GitHub takes a status only for a commit it holds.
sq_check_pushed() {
    local out
    out=$(gh api "repos/$1/commits/$2" --jq .sha 2>&1) && [ "$out" = "$2" ] && return 0
    case $out in
        *'HTTP 404'* | *'HTTP 422'*)
            echo "commit $2 is not on GitHub: push the branch, then report" >&2 ;;
        *) echo "cannot ask GitHub about commit $2: $out" >&2 ;;
    esac
    return 1
}

# sq_post_status <slug> <full sha> <exit code> <1 if the LMS bench ran, else 0>
sq_post_status() {
    local state=failure text='bin/verify is red'
    if [ "$3" = 0 ]; then
        state=success
        text='bin/verify is green, LMS bench included'
        [ "$4" = 1 ] ||
            text='bin/verify is green; LMS bench not run, this change cannot affect it'
    fi
    gh api -X POST "repos/$1/statuses/$2" -f "state=$state" -f "context=$SQ_STATUS_CONTEXT" \
        -f "description=$text" --jq '"told GitHub: \(.context) \(.state), \(.description)"'
}
