#!/bin/sh
# Regression tests for issue #142 (proper handling of bogus parameters).
set -eu

BIN="${1:-./trec_eval}"
TMPDIR=$(mktemp -d)
trap 'rm -rf "$TMPDIR"' EXIT

fail() {
    echo "FAIL: $*" >&2
    exit 1
}

# Item 1: Negative -M parameter should exit 1 with error message
"$BIN" -M -1 test/qrels.123 test/results.test >"$TMPDIR/negM_out" 2>"$TMPDIR/negM_err" || rc=$?
[ "$rc" -eq 1 ] || fail "negative -M should exit 1, got $rc"
grep -q "Invalid maximum number of documents per topic" "$TMPDIR/negM_err" \
    || fail "expected error message for negative -M, got: $(cat "$TMPDIR/negM_err")"
