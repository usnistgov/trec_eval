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

# Item 7: Bare CR must be rejected with exit 2 and location, while CRLF is allowed
printf '1 Q0 d1 1 3 r\r1 Q0 d2 2 2 r\r1 Q0 d3 3 1 r\r' >"$TMPDIR/cr.run"
printf '1 Q0 d1 1 3 r\n1 Q0 d2 2 2 r\r1 Q0 d3 3 1 r\n' >"$TMPDIR/mid.run"
printf '1 Q0 d1 1 3 r\r' >"$TMPDIR/eof-cr.run"
printf '1 0 d1 1\r1 0 d2 0\r1 0 d3 2\r' >"$TMPDIR/cr.qrels"
printf '1 A 0 d1 1\r1 A 0 d2 0\r1 A 0 d3 2\r' >"$TMPDIR/cr.prefs"
printf '1 map 0.5 0.25\r' >"$TMPDIR/cr.zscores"

expect_fail 2 "trec_eval.get_results: Bare CR character .* at line 1, column 14" \
    "$BIN" -m num_ret -m map "$TMPDIR/a.qrels" "$TMPDIR/cr.run"
expect_fail 2 "trec_eval.get_results: Bare CR character .* at line 2, column 14" \
    "$BIN" -m num_ret -m map "$TMPDIR/a.qrels" "$TMPDIR/mid.run"
expect_fail 2 "trec_eval.get_results: Bare CR character .* at line 1, column 14" \
    "$BIN" -m num_ret "$TMPDIR/a.qrels" "$TMPDIR/eof-cr.run"

expect_fail 2 "trec_eval.get_qrels: Bare CR character .* at line 1, column 9" \
    "$BIN" -m num_rel "$TMPDIR/cr.qrels" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_qrels_jg: Bare CR character .* at line 1, column 9" \
    "$BIN" -R qrels_jg -m map_avgjg "$TMPDIR/cr.qrels" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_qrels_prefs: Bare CR character .* at line 1, column 9" \
    "$BIN" -R qrels_prefs -m prefs_simp "$TMPDIR/cr.qrels" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_prefs: Bare CR character .* at line 1, column 11" \
    "$BIN" -R prefs -m prefs_simp "$TMPDIR/cr.prefs" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_zscores: Bare CR character .* at line 1, column 15" \
    "$BIN" -q -Z "$TMPDIR/cr.zscores" -m map "$TMPDIR/a.qrels" "$TMPDIR/a.run"

# CRLF files must still work across all six readers
printf '1 Q0 d1 1 3 r\r\n1 Q0 d2 2 2 r\r\n1 Q0 d3 3 1 r\r\n' >"$TMPDIR/crlf.run"
printf '1 0 d1 1\r\n1 0 d2 0\r\n1 0 d3 2\r\n' >"$TMPDIR/crlf.qrels"
printf '1 A 0 d1 1\r\n1 A 0 d2 0\r\n1 A 0 d3 2\r\n' >"$TMPDIR/crlf.prefs"
printf '1 map 0.5 0.25\r\n' >"$TMPDIR/crlf.zscores"

val=$("$BIN" -m map "$TMPDIR/crlf.qrels" "$TMPDIR/crlf.run" | awk '{print $3}')
[ "$val" = "0.8333" ] || fail "crlf qrels/run expected map 0.8333, got $val"
val=$("$BIN" -R qrels_jg -m map_avgjg "$TMPDIR/crlf.qrels" "$TMPDIR/crlf.run" | awk '{print $3}')
[ "$val" = "0.8333" ] || fail "crlf qrels_jg expected map_avgjg 0.8333, got $val"
val=$("$BIN" -R qrels_prefs -m prefs_num_prefs_poss "$TMPDIR/crlf.qrels" "$TMPDIR/crlf.run" | awk '{print $3}')
[ "$val" = "3" ] || fail "crlf qrels_prefs expected 3, got $val"
val=$("$BIN" -R prefs -m prefs_num_prefs_poss "$TMPDIR/crlf.prefs" "$TMPDIR/crlf.run" | awk '{print $3}')
[ "$val" = "3" ] || fail "crlf prefs expected 3, got $val"
val=$("$BIN" -q -Z "$TMPDIR/crlf.zscores" -m map "$TMPDIR/crlf.qrels" "$TMPDIR/crlf.run" | awk '$2 == "1" {print $3}')
[ "$val" = "1.3333" ] || fail "crlf zscores expected Zmap 1.3333, got $val"

# Item 8: Blank lines and indented '#' comments must be skipped across all readers
printf '1 0 d1 1\n1 0 d2 0\n\n   \n1 0 d3 2\n' >"$TMPDIR/blank.qrels"
printf '1 0 d1 1\n1 0 d2 0\n  # x y 1\n1 0 d3 2\n' >"$TMPDIR/indent.qrels"
printf '1 A 0 d1 1\n1 A 0 d2 0\n\n  # x y z 1\n1 A 0 d3 2\n' >"$TMPDIR/blank.prefs"
printf '\n  # comment\n1 map 0.5 0.25\n\n' >"$TMPDIR/blank.zscores"
printf '\n   \n  # only\n' >"$TMPDIR/blank-only"

val=$("$BIN" -m num_rel "$TMPDIR/blank.qrels" "$TMPDIR/a.run" | awk '{print $3}')
[ "$val" = "2" ] || fail "blank.qrels expected num_rel 2, got $val"
val=$("$BIN" -m num_rel "$TMPDIR/indent.qrels" "$TMPDIR/a.run" | awk '{print $3}')
[ "$val" = "2" ] || fail "indent.qrels expected num_rel 2, got $val"
val=$("$BIN" -c -m map "$TMPDIR/indent.qrels" "$TMPDIR/a.run" | awk '{print $3}')
[ "$val" = "0.8333" ] || fail "indent.qrels -c expected map 0.8333, got $val"

val=$("$BIN" -R qrels_jg -m map_avgjg "$TMPDIR/blank.qrels" "$TMPDIR/a.run" | awk '{print $3}')
[ "$val" = "0.8333" ] || fail "blank.qrels qrels_jg expected 0.8333, got $val"
val=$("$BIN" -R qrels_jg -m map_avgjg "$TMPDIR/indent.qrels" "$TMPDIR/a.run" | awk '{print $3}')
[ "$val" = "0.8333" ] || fail "indent.qrels qrels_jg expected 0.8333, got $val"

val=$("$BIN" -R qrels_prefs -m prefs_num_prefs_poss "$TMPDIR/blank.qrels" "$TMPDIR/a.run" | awk '{print $3}')
[ "$val" = "3" ] || fail "blank.qrels qrels_prefs expected 3, got $val"
val=$("$BIN" -R qrels_prefs -m prefs_num_prefs_poss "$TMPDIR/indent.qrels" "$TMPDIR/a.run" | awk '{print $3}')
[ "$val" = "3" ] || fail "indent.qrels qrels_prefs expected 3, got $val"

val=$("$BIN" -R prefs -m prefs_num_prefs_poss "$TMPDIR/blank.prefs" "$TMPDIR/a.run" | awk '{print $3}')
[ "$val" = "3" ] || fail "blank.prefs expected 3, got $val"

val=$("$BIN" -q -Z "$TMPDIR/blank.zscores" -m map "$TMPDIR/a.qrels" "$TMPDIR/a.run" | awk '$2 == "1" {print $3}')
[ "$val" = "1.3333" ] || fail "blank.zscores expected Zmap 1.3333, got $val"

expect_fail 2 "trec_eval.get_qrels: No judgments in file" \
    "$BIN" -m num_rel "$TMPDIR/blank-only" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_qrels_jg: No judgments in file" \
    "$BIN" -R qrels_jg -m map_avgjg "$TMPDIR/blank-only" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_qrels_prefs: No prefs in file" \
    "$BIN" -R qrels_prefs -m prefs_simp "$TMPDIR/blank-only" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_prefs: No prefs in file" \
    "$BIN" -R prefs -m prefs_simp "$TMPDIR/blank-only" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_zscores: No zscores in file" \
    "$BIN" -q -Z "$TMPDIR/blank-only" -m map "$TMPDIR/a.qrels" "$TMPDIR/a.run"

# Item 10: Reading results from stdin ('-') must preserve bytes for NUL/CR checks
printf '1 Q0 d1 1 3 r\n1 Q0 d2\000x 2 2 r\n1 Q0 d3 3 1 r\n' >"$TMPDIR/nul-mid.run"
rc=0
"$BIN" -q -m num_ret -m relstring "$TMPDIR/a.qrels" - <"$TMPDIR/nul-mid.run" >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
[ "$rc" -eq 2 ] || fail "stdin nul-mid.run expected exit 2, got $rc"
grep -q "trec_eval.get_results: NUL character .* at line 2, column 8" "$TMPDIR/err" \
    || fail "stdin nul-mid.run expected NUL error at line 2, column 8, got: $(cat "$TMPDIR/err")"

rc=0
"$BIN" -q -m num_ret -m relstring "$TMPDIR/a.qrels" - <"$TMPDIR/nul-line.run" >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
[ "$rc" -eq 2 ] || fail "stdin nul-line.run expected exit 2, got $rc"
grep -q "trec_eval.get_results: NUL character .* at line 2, column 1" "$TMPDIR/err" \
    || fail "stdin nul-line.run expected NUL error at line 2, column 1, got: $(cat "$TMPDIR/err")"

out=$("$BIN" -q -m num_ret -m relstring "$TMPDIR/a.qrels" - <"$TMPDIR/a.run")
echo "$out" | grep -q "num_ret.*3" || fail "stdin a.run expected num_ret 3, got: $out"
echo "$out" | grep -q "'102'" || fail "stdin a.run expected relstring '102', got: $out"

# Also verify stdin larger than initial 4096-byte buffer grows cleanly
awk 'BEGIN { for (i = 1; i <= 300; i++) printf "1 Q0 d%d %d %d r\n", i, i, 1000 - i }' >"$TMPDIR/big-stdin.run"
val=$("$BIN" -m num_ret "$TMPDIR/a.qrels" - <"$TMPDIR/big-stdin.run" | awk '{print $3}')
[ "$val" = "300" ] || fail "stdin big-stdin.run expected num_ret 300, got $val"

# Item 11: Only "-" itself reads stdin; paths starting with '-' must open as files
ABS_BIN="$(cd "$(dirname "$BIN")" && pwd)/$(basename "$BIN")"
printf '1 Q0 d3 1 3 r\n1 Q0 d2 2 2 r\n1 Q0 d1 3 1 r\n' >"$TMPDIR/-dash.run"
out=$(cd "$TMPDIR" && "$ABS_BIN" -q -m relstring -- a.qrels -dash.run <a.run)
echo "$out" | grep -q "'201'" || fail "-dash.run expected relstring '201', got: $out"

rc=0
(cd "$TMPDIR" && "$ABS_BIN" -q -m relstring -- a.qrels -missing.run <a.run) >"$TMPDIR/out" 2>"$TMPDIR/err" || rc=$?
[ "$rc" -eq 2 ] || fail "-missing.run expected exit 2, got $rc"
grep -q "Cannot read results file '-missing.run'" "$TMPDIR/err" \
    || fail "-missing.run expected Cannot read error, got: $(cat "$TMPDIR/err")"

# Item 12: zscores reader must reject non-numeric, NaN, and negative stddev (while allowing 0)
printf '1 map abc 1\n' >"$TMPDIR/abc.zscores"
printf '1 map nan 1\n' >"$TMPDIR/nan.zscores"
printf '1 map 0.5 -0.25\n' >"$TMPDIR/neg.zscores"
printf '1 map 0.8333 0.0\n' >"$TMPDIR/zero.zscores"

expect_fail 2 "trec_eval.get_zscores: Unusable mean 'abc' on line 1" \
    "$BIN" -q -Z "$TMPDIR/abc.zscores" -m map "$TMPDIR/a.qrels" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_zscores: Unusable mean 'nan' on line 1" \
    "$BIN" -q -Z "$TMPDIR/nan.zscores" -m map "$TMPDIR/a.qrels" "$TMPDIR/a.run"
expect_fail 2 "trec_eval.get_zscores: Negative stddev '-0.25' on line 1" \
    "$BIN" -q -Z "$TMPDIR/neg.zscores" -m map "$TMPDIR/a.qrels" "$TMPDIR/a.run"

# stddev == 0.0 is valid (e.g. constant measure across reference runs)
"$BIN" -q -Z "$TMPDIR/zero.zscores" -m map "$TMPDIR/a.qrels" "$TMPDIR/a.run" >"$TMPDIR/out" 2>"$TMPDIR/err" \
    || fail "zero.zscores should exit 0, stderr: $(cat "$TMPDIR/err")"

# Item 13: Overflow and underflow to zero must warn; non-zero subnormals stay silent
printf '1 Q0 d1 1 1e401 r\n1 Q0 d2 2 1e400 r\n1 Q0 d3 3 -1e400 r\n' >"$TMPDIR/over.run"
printf '1 Q0 d1 1 2e-400 r\n1 Q0 d2 2 1e-400 r\n1 Q0 d3 3 -1e-400 r\n' >"$TMPDIR/under.run"
printf '1 Q0 d1 1 3e-310 r\n1 Q0 d2 2 2e-310 r\n1 Q0 d3 3 1e-310 r\n' >"$TMPDIR/subnormal.run"

"$BIN" -q -m relstring "$TMPDIR/a.qrels" "$TMPDIR/over.run" >"$TMPDIR/out" 2>"$TMPDIR/err" \
    || fail "over.run should exit 0"
grep -q "Warning.*1e401.*overflowed" "$TMPDIR/err" || fail "over.run expected 1e401 overflow warning, got: $(cat "$TMPDIR/err")"
grep -q "Warning.*-1e400.*overflowed" "$TMPDIR/err" || fail "over.run expected -1e400 overflow warning, got: $(cat "$TMPDIR/err")"

"$BIN" -q -m relstring "$TMPDIR/a.qrels" "$TMPDIR/under.run" >"$TMPDIR/out" 2>"$TMPDIR/err" \
    || fail "under.run should exit 0"
grep -q "Warning.*2e-400.*underflowed" "$TMPDIR/err" || fail "under.run expected 2e-400 underflow warning, got: $(cat "$TMPDIR/err")"
grep -q "Warning.*-1e-400.*underflowed" "$TMPDIR/err" || fail "under.run expected -1e-400 underflow warning, got: $(cat "$TMPDIR/err")"

"$BIN" -q -m relstring "$TMPDIR/a.qrels" "$TMPDIR/subnormal.run" >"$TMPDIR/out" 2>"$TMPDIR/err" \
    || fail "subnormal.run should exit 0"
grep -q "'102'" "$TMPDIR/out" || fail "subnormal.run expected '102', got: $(cat "$TMPDIR/out")"
[ ! -s "$TMPDIR/err" ] || fail "subnormal.run expected no warnings, got: $(cat "$TMPDIR/err")"

echo "test_bad_inputs.sh passed"
