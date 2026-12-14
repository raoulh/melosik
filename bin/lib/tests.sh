# shellcheck shell=bash
# Test registry for bin/test: one t_<name> function per test, run with the worktree as $1.

SQ_TESTS="hw_plan docs_links docs_html"

t_hw_plan()    { python3 -I "$1/hw/boitier-a/plan.py" --check; }
t_docs_links() { python3 -I "$SQ_LIB/check_links.py" "$1"; }
t_docs_html()  { python3 -I "$SQ_LIB/check_html.py" "$1/docs/concept/index.html"; }
