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

# Item 2: Comment lines (trailing, consecutive, field-like, comment-only) in judgments files
printf '1 0 d1 1\n1 0 d2 0\n1 0 d3 2\n# end\n' >"$TMPDIR/end.qrels"
printf '# one\n# two\n1 0 d1 1\n1 0 d2 0\n1 0 d3 2\n' >"$TMPDIR/two.qrels"
printf '# one\n# a b 7\n1 0 d1 1\n1 0 d2 0\n1 0 d3 2\n' >"$TMPDIR/fields.qrels"
printf '# only\n' >"$TMPDIR/only.qrels"
printf '# one\n# two\n' >"$TMPDIR/only2.qrels"

printf '1 A 0 d1 1\n1 A 0 d2 0\n1 A 0 d3 2\n# end\n' >"$TMPDIR/end.prefs"
printf '# one\n# two\n1 A 0 d1 1\n1 A 0 d2 0\n1 A 0 d3 2\n' >"$TMPDIR/two.prefs"
printf '# one\n# a b c 7\n1 A 0 d1 1\n1 A 0 d2 0\n1 A 0 d3 2\n' >"$TMPDIR/fields.prefs"

for f in end.qrels two.qrels fields.qrels; do
    val=$("$BIN" -m num_rel "$TMPDIR/$f" "$TMPDIR/a.run" | awk '{print $3}')
    [ "$val" = "2" ] || fail "qrels $f expected num_rel 2, got $val"
    val=$("$BIN" -R qrels_jg -m map_avgjg "$TMPDIR/$f" "$TMPDIR/a.run" | awk '{print $3}')
    [ "$val" = "0.8333" ] || fail "qrels_jg $f expected map_avgjg 0.8333, got $val"
    val=$("$BIN" -R qrels_prefs -m prefs_num_prefs_poss "$TMPDIR/$f" "$TMPDIR/a.run" | awk '{print $3}')
    [ "$val" = "3" ] || fail "qrels_prefs $f expected prefs_num_prefs_poss 3, got $val"
done

for f in end.prefs two.prefs fields.prefs; do
    val=$("$BIN" -R prefs -m prefs_num_prefs_poss "$TMPDIR/$f" "$TMPDIR/a.run" | awk '{print $3}')
    [ "$val" = "3" ] || fail "prefs $f expected prefs_num_prefs_poss 3, got $val"
done

for f in only.qrels only2.qrels; do
    expect_fail 2 "trec_eval.get_qrels: No judgments in file" \
        "$BIN" -m num_rel "$TMPDIR/$f" "$TMPDIR/a.run"
    expect_fail 2 "trec_eval.get_qrels_jg: No judgments in file" \
        "$BIN" -R qrels_jg -m map_avgjg "$TMPDIR/$f" "$TMPDIR/a.run"
    expect_fail 2 "trec_eval.get_qrels_prefs: No prefs in file" \
        "$BIN" -R qrels_prefs -m prefs_simp "$TMPDIR/$f" "$TMPDIR/a.run"
    expect_fail 2 "trec_eval.get_prefs: No prefs in file" \
        "$BIN" -R prefs -m prefs_simp "$TMPDIR/$f" "$TMPDIR/a.run"
done

# Item 6: Leading UTF-8 BOM must be skipped in all six readers
printf '\357\273\2771 Q0 d1 1 3 r\n1 Q0 d2 2 2 r\n1 Q0 d3 3 1 r\n' >"$TMPDIR/bom.run"
printf '\357\273\2771 0 d1 1\n1 0 d2 0\n1 0 d3 2\n' >"$TMPDIR/bom.qrels"
printf '\357\273\277# comment\n1 0 d1 1\n1 0 d2 0\n1 0 d3 2\n' >"$TMPDIR/bomc.qrels"
printf '\357\273\2771 A 0 d1 1\n1 A 0 d2 0\n1 A 0 d3 2\n' >"$TMPDIR/bom.prefs"
printf '\357\273\2771 map 0.5 0.25\n' >"$TMPDIR/bom.zscores"
printf '\357\273\277' >"$TMPDIR/bom-only"

out=$("$BIN" -m num_ret -m map "$TMPDIR/a.qrels" "$TMPDIR/bom.run")
echo "$out" | grep -q "num_ret.*3" || fail "bom.run expected num_ret 3, got: $out"
echo "$out" | grep -q "map.*0.8333" || fail "bom.run expected map 0.8333, got: $out"

val=$("$BIN" -m num_rel "$TMPDIR/bom.qrels" "$TMPDIR/a.run" | awk '{print $3}')
[ "$val" = "2" ] || fail "bom.qrels expected num_rel 2, got $val"
val=$("$BIN" -c -m num_q "$TMPDIR/bom.qrels" "$TMPDIR/a.run" | awk '{print $3}')
[ "$val" = "1" ] || fail "bom.qrels -c expected num_q 1, got $val"
val=$("$BIN" -m num_rel "$TMPDIR/bomc.qrels" "$TMPDIR/a.run" | awk '{print $3}')
[ "$val" = "2" ] || fail "bomc.qrels expected num_rel 2, got $val"

val=$("$BIN" -R qrels_jg -m map_avgjg "$TMPDIR/bom.qrels" "$TMPDIR/a.run" | awk '{print $3}')
[ "$val" = "0.8333" ] || fail "bom.qrels qrels_jg expected 0.8333, got $val"
val=$("$BIN" -R qrels_prefs -m prefs_num_prefs_poss "$TMPDIR/bom.qrels" "$TMPDIR/a.run" | awk '{print $3}')
[ "$val" = "3" ] || fail "bom.qrels qrels_prefs expected 3, got $val"
val=$("$BIN" -R prefs -m prefs_num_prefs_poss "$TMPDIR/bom.prefs" "$TMPDIR/a.run" | awk '{print $3}')
[ "$val" = "3" ] || fail "bom.prefs expected 3, got $val"

val=$("$BIN" -q -Z "$TMPDIR/bom.zscores" -m map "$TMPDIR/a.qrels" "$TMPDIR/a.run" | awk '$2 == "1" {print $3}')
[ "$val" = "1.3333" ] || fail "bom.zscores expected Zmap 1.3333, got $val"

expect_fail 2 "trec_eval.get_qrels: No judgments in file" \
    "$BIN" -m num_rel "$TMPDIR/bom-only" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_qrels_jg: No judgments in file" \
    "$BIN" -R qrels_jg -m map_avgjg "$TMPDIR/bom-only" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_prefs: No prefs in file" \
    "$BIN" -R prefs -m prefs_simp "$TMPDIR/bom-only" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_qrels_prefs: No prefs in file" \
    "$BIN" -R qrels_prefs -m prefs_simp "$TMPDIR/bom-only" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_results: No results in file" \
    "$BIN" -m num_ret "$TMPDIR/a.qrels" "$TMPDIR/bom-only"
expect_fail 2 "trec_eval.get_zscores: No zscores in file" \
    "$BIN" -q -Z "$TMPDIR/bom-only" -m map "$TMPDIR/a.qrels" "$TMPDIR/a.run"

echo "test_bad_inputs.sh passed"
