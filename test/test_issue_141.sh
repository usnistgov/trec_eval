#!/bin/sh
# Regression tests for issue #141 (messages, exit statuses, default measures, help text).
set -eu

BIN="${1:-./trec_eval}"
TMPDIR=$(mktemp -d)
trap 'rm -rf "$TMPDIR"' EXIT

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

# Item 1: Default measures follow -R format when -m is omitted
"$BIN" -R qrels_jg test/qrels.123 test/results.test >"$TMPDIR/default_jg"
"$BIN" -R qrels_jg -m qrels_jg test/qrels.123 test/results.test >"$TMPDIR/explicit_jg"
diff -u "$TMPDIR/explicit_jg" "$TMPDIR/default_jg" || fail "default -R qrels_jg should match -m qrels_jg"

"$BIN" -R prefs test/prefs.test test/prefs.results.test >"$TMPDIR/default_prefs"
"$BIN" -R prefs -m prefs test/prefs.test test/prefs.results.test >"$TMPDIR/explicit_prefs"
diff -u "$TMPDIR/explicit_prefs" "$TMPDIR/default_prefs" || fail "default -R prefs should match -m prefs"

"$BIN" -R qrels_prefs test/qrels.test test/results.test >"$TMPDIR/default_qp"
"$BIN" -R qrels_prefs -m prefs test/qrels.test test/results.test >"$TMPDIR/explicit_qp"
diff -u "$TMPDIR/explicit_qp" "$TMPDIR/default_qp" || fail "default -R qrels_prefs should match -m prefs"

# Default qrels still matches -m official
"$BIN" test/qrels.test test/results.test >"$TMPDIR/default_qrels"
"$BIN" -m official test/qrels.test test/results.test >"$TMPDIR/explicit_qrels"
diff -u "$TMPDIR/explicit_qrels" "$TMPDIR/default_qrels" || fail "default qrels should match -m official"

# Items 2 & 3: Qrels topic missing from results without -c warns and skips
printf '1 0 d1 1\n1 0 d2 0\n2 0 d1 0\n2 0 d2 1\n3 0 d1 1\n3 0 d2 1\n' >"$TMPDIR/three.qrels"
printf '1 Q0 d1 1 2 r\n1 Q0 d2 2 1 r\n3 Q0 d2 1 2 r\n' >"$TMPDIR/gap.run"

"$BIN" -q -m num_q -m num_ret "$TMPDIR/three.qrels" "$TMPDIR/gap.run" >"$TMPDIR/gap_out" 2>"$TMPDIR/gap_err" \
    || fail "gap.run without -c should exit 0"
grep -q "qrels qid '2' not found in results" "$TMPDIR/gap_err" \
    || fail "expected missing-topic warning on stderr, got: $(cat "$TMPDIR/gap_err")"
grep -q "num_q.*all.*2" "$TMPDIR/gap_out" \
    || fail "expected num_q=2 on gap.run, got: $(cat "$TMPDIR/gap_out")"
grep -q "num_ret.*all.*3" "$TMPDIR/gap_out" \
    || fail "expected num_ret=3 on gap.run, got: $(cat "$TMPDIR/gap_out")"

# With -c, missing topic is evaluated with empty ranking and produces no warning
"$BIN" -c -m num_q -m num_ret "$TMPDIR/three.qrels" "$TMPDIR/gap.run" >"$TMPDIR/gap_c_out" 2>"$TMPDIR/gap_c_err" \
    || fail "gap.run with -c should exit 0"
[ ! -s "$TMPDIR/gap_c_err" ] || fail "expected no stderr with -c, got: $(cat "$TMPDIR/gap_c_err")"
grep -q "num_q.*all.*3" "$TMPDIR/gap_c_out" \
    || fail "expected num_q=3 with -c, got: $(cat "$TMPDIR/gap_c_out")"

# Run with no overlapping topics still exits 7
printf '99 Q0 d1 1 2 r\n' >"$TMPDIR/disjoint.run"
rc=0
"$BIN" -m num_ret "$TMPDIR/three.qrels" "$TMPDIR/disjoint.run" >"$TMPDIR/disjoint_out" 2>"$TMPDIR/disjoint_err" || rc=$?
[ "$rc" -eq 7 ] || fail "disjoint run expected exit 7, got $rc"

# Item 4: Unreadable or malformed zscores file exits 2 with Quit in file
printf '1 Q0 d1 1 2 r\n1 Q0 d2 2 1 r\n2 Q0 d2 1 2 r\n3 Q0 d2 1 2 r\n' >"$TMPDIR/three.run"

rc=0
"$BIN" -Z "$TMPDIR/missing.zscores" -m map "$TMPDIR/three.qrels" "$TMPDIR/three.run" >"$TMPDIR/z_out" 2>"$TMPDIR/z_err" || rc=$?
[ "$rc" -eq 2 ] || fail "missing zscores expected exit 2, got $rc"
grep -q "trec_eval: Quit in file '$TMPDIR/missing.zscores'" "$TMPDIR/z_err" \
    || fail "missing zscores expected Quit in file, got: $(cat "$TMPDIR/z_err")"

printf '1 map 0.5\n' >"$TMPDIR/bad.zscores"
rc=0
"$BIN" -Z "$TMPDIR/bad.zscores" -m map "$TMPDIR/three.qrels" "$TMPDIR/three.run" >"$TMPDIR/z_out" 2>"$TMPDIR/z_err" || rc=$?
[ "$rc" -eq 2 ] || fail "malformed zscores expected exit 2, got $rc"
grep -q "trec_eval.get_zscores: Malformed line 1" "$TMPDIR/z_err" \
    || fail "malformed zscores expected Malformed line 1, got: $(cat "$TMPDIR/z_err")"
grep -q "trec_eval: Quit in file '$TMPDIR/bad.zscores'" "$TMPDIR/z_err" \
    || fail "malformed zscores expected Quit in file, got: $(cat "$TMPDIR/z_err")"

# Item 5: Malformed line reports physical line number across comments/blanks
printf '# one\n1 0 d1 1\n# two\n1 0 d2\n' >"$TMPDIR/comment.qrels"

rc=0
"$BIN" -m num_rel "$TMPDIR/comment.qrels" "$TMPDIR/three.run" >"$TMPDIR/l_out" 2>"$TMPDIR/l_err" || rc=$?
[ "$rc" -eq 2 ] || fail "comment.qrels expected exit 2, got $rc"
grep -q "trec_eval.get_qrels: Malformed line 4" "$TMPDIR/l_err" \
    || fail "comment.qrels expected Malformed line 4, got: $(cat "$TMPDIR/l_err")"

rc=0
"$BIN" -R qrels_jg "$TMPDIR/comment.qrels" "$TMPDIR/three.run" >"$TMPDIR/l_out" 2>"$TMPDIR/l_err" || rc=$?
[ "$rc" -eq 2 ] || fail "comment.qrels (qrels_jg) expected exit 2, got $rc"
grep -q "trec_eval.get_qrels_jg: Malformed line 4" "$TMPDIR/l_err" \
    || fail "comment.qrels (qrels_jg) expected Malformed line 4, got: $(cat "$TMPDIR/l_err")"

rc=0
"$BIN" -R qrels_prefs "$TMPDIR/comment.qrels" "$TMPDIR/three.run" >"$TMPDIR/l_out" 2>"$TMPDIR/l_err" || rc=$?
[ "$rc" -eq 2 ] || fail "comment.qrels (qrels_prefs) expected exit 2, got $rc"
grep -q "trec_eval.get_qrels_prefs: Malformed line 4" "$TMPDIR/l_err" \
    || fail "comment.qrels (qrels_prefs) expected Malformed line 4, got: $(cat "$TMPDIR/l_err")"

printf '# one\n1 u1 s1 d1 1.0\n# two\n1 u1 s1 d2\n' >"$TMPDIR/comment.prefs"
rc=0
"$BIN" -R prefs "$TMPDIR/comment.prefs" "$TMPDIR/three.run" >"$TMPDIR/l_out" 2>"$TMPDIR/l_err" || rc=$?
[ "$rc" -eq 2 ] || fail "comment.prefs expected exit 2, got $rc"
grep -q "trec_eval.get_prefs: Malformed line 4" "$TMPDIR/l_err" \
    || fail "comment.prefs expected Malformed line 4, got: $(cat "$TMPDIR/l_err")"

printf '# one\n\n1 Q0 d1 1 2 r\n# two\n1 Q0 d2\n' >"$TMPDIR/comment.run"
rc=0
"$BIN" -m num_ret "$TMPDIR/three.qrels" "$TMPDIR/comment.run" >"$TMPDIR/l_out" 2>"$TMPDIR/l_err" || rc=$?
[ "$rc" -eq 2 ] || fail "comment.run expected exit 2, got $rc"
grep -q "trec_eval.get_results: Malformed line 5" "$TMPDIR/l_err" \
    || fail "comment.run expected Malformed line 5, got: $(cat "$TMPDIR/l_err")"

