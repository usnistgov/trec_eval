#!/bin/sh
# Regression tests for issue #144 (buffer overruns and interger overflows).
set -eu

BIN="${1:-./trec_eval}"
TMPDIR=$(mktemp -d)
trap 'rm -rf "$TMPDIR"' EXIT

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

run_eval() {
    desc="$1"; shift
    if ! "$@" >"$TMPDIR/out" 2>"$TMPDIR/err"; then
        fail "$desc: expected exit 0, got $? (stderr=$(cat "$TMPDIR/err"))"
    fi
}

assert_val() {
    desc="$1"
    meas="$2"
    qid="$3"
    expected="$4"
    actual=$(awk -v m="$meas" -v q="$qid" '$1 == m && $2 == q { print $3 }' "$TMPDIR/out")
    [ "$actual" = "$expected" ] || fail "$desc: $meas $qid expected '$expected', got '$actual'"
}

# Item 1: -Z reads one entry past its tables, and can convert a value with another topic's mean.
printf '1 0 d1 1\n
1 0 d2 0\n
2 0 d1 1\n
3 0 d1 1\n
' > "$TMPDIR/z.qrels"
printf '1 Q0 d1 1 2 r\n
1 Q0 d2 2 1 r\n
2 Q0 d1 1 1 r\n
3 Q0 d1 1 1 r\n
' > "$TMPDIR/z.run"
printf '1 num_rel 1.0 1.0\n
2 num_ret 0.0 1.0\n
' > "$TMPDIR/z.zscores"
run_eval "overflow Znum_ret" "$BIN" -q -n -Z "$TMPDIR/z.zscores" -m num_ret -m num_rel "$TMPDIR/z.qrels" "$TMPDIR/z.run"
assert_val "neg-first Znum_ret" Znum_ret 1 -1000000.0000

rc=0
cc -g -I. -Wall -Wno-macro-redefined -Wno-deprecated-non-prototype -Wno-unused-but-set-variable -fsanitize=address,undefined -DVERSIONID=\"test\" -o "$TMPDIR/trec_eval_asan" *.c -lm
"$TMPDIR/trec_eval_asan" -q -n -Z "$TMPDIR/z.zscores" -m num_ret -m num_rel "$TMPDIR/z.qrels" "$TMPDIR/z.run" >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
[ "$rc" -eq 0 ] || fail "$spec should exit 0, got $rc (stderr=$(cat "$TMPDIR/err"))"

# Item 4: Two rank comparators in form_prefs_counts.c return a long difference as an int.
cat <<EOF >"$TMPDIR/cmp.c"
/* cmp.c: cc -w -I. -o cmp cmp.c utility_pool.c && ./cmp */
#include "form_prefs_counts.c"
int main(void) {
    DOCNO_RESULTS a = {0}, b = {0};
    long pairs[][2] = {{-1, 2147483648L}, {4294967297L, 1}, {1, 2}};
    for (int i = 0; i < 3; i++) {
        a.rank = pairs[i][0]; b.rank = pairs[i][1];
        printf("comp_results_inc_rank(rank %ld, rank %ld) = %d\n",
               a.rank, b.rank, comp_results_inc_rank(&a, &b));
    }
    return 0;
}
EOF
gcc -w -I. -o "$TMPDIR/cmp_test" "$TMPDIR/cmp.c" utility_pool.c
out=$("$TMPDIR/cmp_test")
echo "$out" | grep -q "2147483647" && fail "comp_results_inc_rank should not return 2147483647, got: $out"

echo "test_overruns.sh: all tests passed"
