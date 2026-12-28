# shellcheck shell=bash
# Check helper of the contract tests. The caller ends with a test of $failed.
# shellcheck disable=SC2034
failed=0

# expect <rc> <pattern or ''> <label> <cmd…>: the pattern must appear in the output.
expect() {
    local want=$1 pattern=$2 label=$3 out rc
    shift 3
    out=$("$@" 2>&1)
    rc=$?
    if [ "$rc" -eq "$want" ] && { [ -z "$pattern" ] || grep -q -E "$pattern" <<<"$out"; }; then
        echo "ok   $label (rc=$rc)"
    else
        echo "FAIL $label: rc=$rc, expected $want${pattern:+ and /$pattern/}"
        tail -20 <<<"$out"
        failed=1
    fi
}
