# Intentional Differences from C `trec_eval`

`te-rust` is designed to produce numerically identical evaluation scores to reference C `trec_eval` (10.0-rc4) on valid inputs and standard command-line usage. Where `te-rust` deliberately diverges from C `trec_eval`, it does so either to reject malformed or ambiguous parameters that C `trec_eval` still accepts, or to add backward-compatible usability features.

This page catalogs those intentional differences across the CLI, Rust library, and Python API.

---

## 1. Stricter Measure Parameter Validation

Where `te-rust` rejects a parameter that C `trec_eval` accepts, the CLI exits with status **`2`** (matching C's convention for invalid measure parameters) and Python (`trec-eval`) raises `ValueError`:

- **`11pt_avg` duplicate recall levels:** `te-rust` rejects duplicate recall levels in `11pt_avg` (e.g., `11pt_avg.0.5,0.5`) rather than silently double-weighting the repeated point. C `trec_eval` (via `get_double_params`) accepts duplicates and exits `0`.
- **Trailing non-numeric characters:** Numeric measure parameters with trailing junk (e.g., `set_F.0.5x`, `P.1.5`, `ndcg.1=2x`) are rejected, whereas C `trec_eval` warns and parses the leading numeric prefix via `strtol`/`strtod`.
- **Parameters on parameterless measures:** Passing parameters to a measure that takes none (e.g., `-m map.5`) is rejected, whereas C `trec_eval` ignores the parameters and exits `0`.
- **Collection size (`-N` / `num_docs_in_coll`):** C `trec_eval` parses `-N` as a signed `long` (`0..=i64::MAX`), rejecting larger values. `te-rust` stores `num_docs_in_coll` as `usize` (`0..=u64::MAX` on 64-bit platforms) and computes `utility`'s non-retrieved non-relevant document count in `i128`, so values in `(i64::MAX, usize::MAX]` are accepted without overflow. I don't expect this to have any effect in normal use, it just makes parameter handling robust.

---

## 2. Additional Measure Specification Syntax

In addition to standard `trec_eval` `.params` syntax, `te-rust` accepts:

- `@` cutoff aliases: `ndcg@10`, `map@100`, `P@5,10`, `recall@10`, etc.
- Measure name aliases: `mrr` / `rr` for `recip_rank`, `precision` for `P`.
- Underscore cutoff shorthands: `P_5,10`, `ndcg_cut_10`, `map_cut_100`, `recall_10`, `success_5`, `unj_10`, `P_avgjg_10`.

Empty suffixes on these shorthands (`P_`, `P@`, as well as standard `P.`) are rejected with exit status `1`.

---

## 3. Stricter Run Score Validation

- **Trailing junk and non-finite similarity scores:** Run files (and Python in-memory run inputs) containing trailing non-numeric characters (such as `1.5x`) or `Infinity` (`inf`, `-inf`, or overflowing literals like `1e400`) are rejected with an error. C `trec_eval` 10.0-rc4 accepts literal `inf`/`-inf` silently and accepts `1.5x` and `1e400` with a warning on `stderr`.

---

## 4. Granular Help Output

In C `trec_eval`, `-h` prints full descriptions for every measure in a single long dump. In `te-rust`:

- `-h` / `--help` prints concise CLI usage and option flags.
- `--help-measures` lists available measures with their lifecycle status and short descriptions.
- `--help-measure <name>` prints the detailed explanation and parameter usage for a single measure.

---

## 5. Measure Lifecycle Status

Measures in `te-rust` carry an explicit lifecycle status (`Production`, `Experimental`, or `Obsolete`) displayed by `--help-measures` and `--help-measure`. Experimental measures (currently `yaap`) are excluded from predefined measure groups (`official`, `all_trec`, `set`, `qrels_jg`) while remaining explicitly requestable with `-m <name>`.
