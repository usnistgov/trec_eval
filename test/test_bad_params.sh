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

# Shared small test fixtures for issue #142
printf '1 0 d1 1\n1 0 d2 0\n1 0 d3 2\n2 0 d1 0\n2 0 d2 1\n' >"$TMPDIR/five.qrels"
printf '1 Q0 d1 1 3 r\n1 Q0 d2 2 2 r\n1 Q0 d3 3 1 r\n2 Q0 d2 1 2 r\n2 Q0 d1 2 1 r\n' >"$TMPDIR/five.run"
printf '1 0 a 1\n1 0 b 0\n' >"$TMPDIR/one.qrels"
printf '1 Q0 a 1 2 r\n1 Q0 b 2 1 r\n' >"$TMPDIR/one.run"

# Item 2: Huge floating-point parameters must not trigger UB on conversion to long
out=$("$BIN" -q -m relstring.1e300 "$TMPDIR/five.qrels" "$TMPDIR/five.run")
echo "$out" | grep -q "1[[:space:]]*'102'" \
    || fail "relstring.1e300 topic 1 expected '102', got: $out"

out=$("$BIN" -m Rprec_mult.1e19 "$TMPDIR/five.qrels" "$TMPDIR/five.run")
echo "$out" | grep -q "0.0000" \
    || fail "Rprec_mult.1e19 expected 0.0000, got: $out"

out=$("$BIN" -m Rprec_mult.1e308 "$TMPDIR/five.qrels" "$TMPDIR/five.run")
echo "$out" | grep -q "0.0000" \
    || fail "Rprec_mult.1e308 expected 0.0000, got: $out"

out=$("$BIN" -R qrels_jg -m Rprec_mult_avgjg.1e19 "$TMPDIR/five.qrels" "$TMPDIR/five.run")
echo "$out" | grep -q "0.0000" \
    || fail "Rprec_mult_avgjg.1e19 expected 0.0000, got: $out"

# Item 3: utility must not overflow long when -N is close to LONG_MAX
out=$("$BIN" -N 9223372036854775807 -m utility.0,0,0,1 "$TMPDIR/one.qrels" "$TMPDIR/one.run")
echo "$out" | grep -q "9223372036854775808.0000" \
    || fail "utility with -N LONG_MAX expected 9223372036854775808.0000, got: $out"

# Item 5: 11pt_avg must not depend on the order of its recall points
out_asc=$("$BIN" -m 11pt_avg.0.5,1.0 "$TMPDIR/five.qrels" "$TMPDIR/five.run")
out_desc=$("$BIN" -m 11pt_avg.1.0,0.5 "$TMPDIR/five.qrels" "$TMPDIR/five.run")
echo "$out_asc" | grep -q "0.9167" \
    || fail "11pt_avg.0.5,1.0 expected 0.9167, got: $out_asc"
echo "$out_desc" | grep -q "0.9167" \
    || fail "11pt_avg.1.0,0.5 expected 0.9167, got: $out_desc"

val_ordered=$("$BIN" -m 11pt_avg.0.0,0.5,1.0 "$TMPDIR/five.qrels" "$TMPDIR/five.run" | awk '{print $3}')
val_shuffled=$("$BIN" -m 11pt_avg.1.0,0.0,0.5 "$TMPDIR/five.qrels" "$TMPDIR/five.run" | awk '{print $3}')
[ "$val_ordered" = "$val_shuffled" ] \
    || fail "11pt_avg.1.0,0.0,0.5 ($val_shuffled) != 11pt_avg.0.0,0.5,1.0 ($val_ordered)"

# Item 6: Duplicate/unknown gain and rbp parameters must be rejected at init (exit 2)
for spec in \
    ndcg.1=5,1=2 \
    ndcg.1=5,+1=2 \
    ndcg.1=5,01=2 \
    ndcg.l=3 \
    ndcg.p=0.5 \
    ndcg.99999999999999999999=1 \
    dcg.1=5,1=2 \
    ideal_dcg.x=1 \
    ndcg_rel.x=1 \
    Rndcg.x=1 \
    G.x=1 \
    rbp.q=0.5 \
    rbp.p=0.5,p=0.8 \
    rbp.1=2,1=3 \
    rbp_resid.q=0.5 \
    rbp_resid.p=0.5,p=0.8 \
    rbp_resid.1=5
do
    rc=0
    "$BIN" -m "$spec" "$TMPDIR/five.qrels" "$TMPDIR/five.run" >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
    [ "$rc" -eq 2 ] || fail "$spec should exit 2, got $rc (stderr=$(cat "$TMPDIR/err"))"
done

# Valid gain and rbp parameter combinations should still succeed
"$BIN" -m rbp.p=0.5,1=3 "$TMPDIR/five.qrels" "$TMPDIR/five.run" >/dev/null
"$BIN" -m rbp_resid.p=0.5 "$TMPDIR/five.qrels" "$TMPDIR/five.run" >/dev/null
"$BIN" -m ndcg.-1=1,1=5 "$TMPDIR/five.qrels" "$TMPDIR/five.run" >/dev/null

# Item 10: Negative -l relevance level should exit 1, while -l 0 remains legal
for lvl in -1 -2; do
    rc=0
    "$BIN" -l "$lvl" -m map "$TMPDIR/one.qrels" "$TMPDIR/one.run" >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
    [ "$rc" -eq 1 ] || fail "-l $lvl should exit 1, got $rc"
    grep -q "Unusable relevance level" "$TMPDIR/err" \
        || fail "expected error message for -l $lvl, got: $(cat "$TMPDIR/err")"
done
"$BIN" -l 0 -m map "$TMPDIR/one.qrels" "$TMPDIR/one.run" >/dev/null

# Item 11: Measure parameters outside valid range must be rejected at init (exit 2)
for spec in \
    iprec_at_recall.-1,1.5 \
    iprec_at_recall.-0.01 \
    iprec_at_recall.1.01 \
    iprec_at_recall.1e300 \
    11pt_avg.-0.1,0.5 \
    11pt_avg.0.5,1.5 \
    11pt_avg.1e300 \
    Rprec_mult.0 \
    Rprec_mult.-1 \
    set_F.-0.5 \
    set_F.1,2 \
    relstring.-1 \
    relstring.-1e300 \
    relstring.5,10 \
    rbp.p=-0.5 \
    rbp.p=1.0 \
    rbp.p=1.5 \
    rbp_resid.p=-0.5 \
    rbp_resid.p=1.0 \
    rbp_resid.p=1.5
do
    rc=0
    "$BIN" -m "$spec" "$TMPDIR/five.qrels" "$TMPDIR/five.run" >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
    [ "$rc" -eq 2 ] || fail "$spec should exit 2, got $rc (stderr=$(cat "$TMPDIR/err"))"
done

for spec in Rprec_mult_avgjg.0 Rprec_mult_avgjg.-0.5; do
    rc=0
    "$BIN" -R qrels_jg -m "$spec" "$TMPDIR/five.qrels" "$TMPDIR/five.run" >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
    [ "$rc" -eq 2 ] || fail "$spec should exit 2, got $rc (stderr=$(cat "$TMPDIR/err"))"
done

# Valid boundary parameters should succeed
"$BIN" -m iprec_at_recall.0,1 "$TMPDIR/five.qrels" "$TMPDIR/five.run" >/dev/null
"$BIN" -m 11pt_avg.0,1 "$TMPDIR/five.qrels" "$TMPDIR/five.run" >/dev/null
"$BIN" -m Rprec_mult.0.01 "$TMPDIR/five.qrels" "$TMPDIR/five.run" >/dev/null
"$BIN" -R qrels_jg -m Rprec_mult_avgjg.0.01 "$TMPDIR/five.qrels" "$TMPDIR/five.run" >/dev/null
"$BIN" -m set_F.0 "$TMPDIR/five.qrels" "$TMPDIR/five.run" >/dev/null
"$BIN" -q -m relstring.0 "$TMPDIR/five.qrels" "$TMPDIR/five.run" >/dev/null
"$BIN" -m rbp.p=0 "$TMPDIR/five.qrels" "$TMPDIR/five.run" >/dev/null
"$BIN" -m rbp_resid.p=0 "$TMPDIR/five.qrels" "$TMPDIR/five.run" >/dev/null

# Item 12: Integer cutoffs differing by >= 2^31 must sort correctly
out=$("$BIN" -m P.4294967297,1 "$TMPDIR/five.qrels" "$TMPDIR/five.run")
first=$(echo "$out" | sed -n '1p')
second=$(echo "$out" | sed -n '2p')
echo "$first" | grep -q "^P_1[[:space:]].*1.0000$" \
    || fail "P.4294967297,1 first line expected P_1 1.0000, got: $out"
echo "$second" | grep -q "^P_4294967297[[:space:]].*0.0000$" \
    || fail "P.4294967297,1 second line expected P_4294967297 0.0000, got: $out"

# Item 13: Negative -N should exit 1, while -N 0 remains legal
rc=0
"$BIN" -N -1 -m utility.1,-1,0,1 "$TMPDIR/five.qrels" "$TMPDIR/five.run" >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
[ "$rc" -eq 1 ] || fail "negative -N should exit 1, got $rc"
grep -q "Invalid number of documents in collection" "$TMPDIR/err" \
    || fail "expected error message for negative -N, got: $(cat "$TMPDIR/err")"
"$BIN" -N 0 -m utility.1,-1,0,1 "$TMPDIR/five.qrels" "$TMPDIR/five.run" >/dev/null

# Item 14: Floating-point cutoff row names must not be truncated to 8 chars
out=$("$BIN" -m Rprec_mult.100000000 "$TMPDIR/five.qrels" "$TMPDIR/five.run")
echo "$out" | grep -q "^Rprec_mult_100000000\.00[[:space:]]" \
    || fail "Rprec_mult.100000000 expected full row name, got: $out"

out=$("$BIN" -m Rprec_mult.100000.01,100000.02 "$TMPDIR/five.qrels" "$TMPDIR/five.run")
echo "$out" | grep -q "^Rprec_mult_100000\.01[[:space:]]" \
    || fail "Rprec_mult.100000.01 expected full row name, got: $out"
echo "$out" | grep -q "^Rprec_mult_100000\.02[[:space:]]" \
    || fail "Rprec_mult.100000.02 expected full row name, got: $out"

# Item 15: Float cutoffs that format to the same row name must be rejected (exit 2)
for spec in \
    Rprec_mult.0.999,1.001 \
    iprec_at_recall.0.101,0.104
do
    rc=0
    "$BIN" -m "$spec" "$TMPDIR/five.qrels" "$TMPDIR/five.run" >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
    [ "$rc" -eq 2 ] || fail "$spec should exit 2, got $rc (stderr=$(cat "$TMPDIR/err"))"
    grep -q "both give the name" "$TMPDIR/err" \
        || fail "expected name-collision message for $spec, got: $(cat "$TMPDIR/err")"
done

# Item 16: utility with wrong number of coefficients must fail at init (exit 2)
for spec in utility.1,2 utility.1,2,3,4,5; do
    rc=0
    "$BIN" -m "$spec" "$TMPDIR/five.qrels" "$TMPDIR/five.run" >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
    [ "$rc" -eq 2 ] || fail "$spec should exit 2, got $rc (stderr=$(cat "$TMPDIR/err"))"
    grep -q "4 coefficients" "$TMPDIR/err" \
        || fail "expected coefficient count message for $spec, got: $(cat "$TMPDIR/err")"
done
"$BIN" -m utility.1,-1,0,0 "$TMPDIR/five.qrels" "$TMPDIR/five.run" >/dev/null
