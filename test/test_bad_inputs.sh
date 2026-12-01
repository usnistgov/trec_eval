#!/bin/sh
# Regression tests for issue #143 (input file reader edge cases and malformed inputs).
set -eu

BIN="${1:-./trec_eval}"
TMPDIR=$(mktemp -d)
trap 'rm -rf "$TMPDIR"' EXIT

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

expect_fail() {
    expected_rc="$1"
    expected_pat="$2"
    shift 2
    rc=0
    "$@" >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
    [ "$rc" -eq "$expected_rc" ] \
        || fail "command ($*) expected exit $expected_rc, got $rc (stderr: $(cat "$TMPDIR/err"))"
    grep -q "$expected_pat" "$TMPDIR/err" \
        || fail "command ($*) expected stderr matching '$expected_pat', got: $(cat "$TMPDIR/err")"
}

# Shared valid fixtures
printf '1 0 d1 1\n1 0 d2 0\n1 0 d3 2\n' >"$TMPDIR/a.qrels"
printf '1 Q0 d1 1 3 r\n1 Q0 d2 2 2 r\n1 Q0 d3 3 1 r\n' >"$TMPDIR/a.run"

# Items 1 & 5: NUL bytes in judgments, results, and zscores files must exit 2 with location
printf '1 0 d1 1\n\000\n1 0 d3 2\n' >"$TMPDIR/nul-line.qrels"
printf '1 0 d1\000x 1\n' >"$TMPDIR/nul-field.qrels"
printf '1 A 0 d1 1\n\000\n1 A 0 d3 2\n' >"$TMPDIR/nul-line.prefs"
printf '1 A 0 d1\000x 1\n' >"$TMPDIR/nul-field.prefs"
printf '1 Q0 d1 1 3 r\n\000\n1 Q0 d3 3 1 r\n' >"$TMPDIR/nul-line.run"
printf '1 Q0 d1\000x 1 3 r\n' >"$TMPDIR/nul-field.run"
printf '1 map\000 0 1\n' >"$TMPDIR/nul.zscores"
printf '1 map 0.5 0.25\n\000\n' >"$TMPDIR/nul-end.zscores"

expect_fail 2 "trec_eval.get_qrels: NUL character .* at line 2, column 1" \
    "$BIN" -m num_rel "$TMPDIR/nul-line.qrels" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_qrels: NUL character .* at line 1, column 7" \
    "$BIN" -m num_rel "$TMPDIR/nul-field.qrels" "$TMPDIR/a.run"

expect_fail 2 "trec_eval.get_qrels_jg: NUL character .* at line 2, column 1" \
    "$BIN" -R qrels_jg -m map_avgjg "$TMPDIR/nul-line.qrels" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_qrels_jg: NUL character .* at line 1, column 7" \
    "$BIN" -R qrels_jg -m map_avgjg "$TMPDIR/nul-field.qrels" "$TMPDIR/a.run"

expect_fail 2 "trec_eval.get_qrels_prefs: NUL character .* at line 2, column 1" \
    "$BIN" -R qrels_prefs -m prefs_simp "$TMPDIR/nul-line.qrels" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_qrels_prefs: NUL character .* at line 1, column 7" \
    "$BIN" -R qrels_prefs -m prefs_simp "$TMPDIR/nul-field.qrels" "$TMPDIR/a.run"

expect_fail 2 "trec_eval.get_prefs: NUL character .* at line 2, column 1" \
    "$BIN" -R prefs -m prefs_simp "$TMPDIR/nul-line.prefs" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_prefs: NUL character .* at line 1, column 9" \
    "$BIN" -R prefs -m prefs_simp "$TMPDIR/nul-field.prefs" "$TMPDIR/a.run"

expect_fail 2 "trec_eval.get_results: NUL character .* at line 2, column 1" \
    "$BIN" -m num_ret "$TMPDIR/a.qrels" "$TMPDIR/nul-line.run"
expect_fail 2 "trec_eval.get_results: NUL character .* at line 1, column 8" \
    "$BIN" -m num_ret "$TMPDIR/a.qrels" "$TMPDIR/nul-field.run"

expect_fail 2 "trec_eval.get_zscores: NUL character .* at line 1, column 6" \
    "$BIN" -q -Z "$TMPDIR/nul.zscores" -m map "$TMPDIR/a.qrels" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_zscores: NUL character .* at line 2, column 1" \
    "$BIN" -q -Z "$TMPDIR/nul-end.zscores" -m map "$TMPDIR/a.qrels" "$TMPDIR/a.run"

echo "test_bad_inputs.sh passed"
