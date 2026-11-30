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
