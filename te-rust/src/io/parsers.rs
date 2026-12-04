#![allow(dead_code)]
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    EmptyFile,
    NulByte { line_num: usize, column: usize },
    BareCarriageReturn { line_num: usize, column: usize },
    InvalidFieldCount { line_num: usize, expected: usize, found: usize },
    InvalidInteger { line_num: usize, field: String, value: String },
    InvalidFloat { line_num: usize, field: String, value: String },
    DuplicateDocument { line_num: usize, qid: String, docno: String },
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::EmptyFile => write!(f, "File is empty"),
            ParseError::NulByte { line_num, column } => {
                write!(f, "NUL character at line {}, column {}", line_num, column)
            }
            ParseError::BareCarriageReturn { line_num, column } => {
                write!(f, "Bare CR character at line {}, column {}", line_num, column)
            }
            ParseError::InvalidFieldCount { line_num, expected, found } => {
                write!(f, "Line {}: expected at least {} fields, found {}", line_num, expected, found)
            }
            ParseError::InvalidInteger { line_num, field, value } => {
                write!(f, "Line {}: invalid integer for field '{}': '{}'", line_num, field, value)
            }
            ParseError::InvalidFloat { line_num, field, value } => {
                write!(f, "Line {}: invalid float for field '{}': '{}'", line_num, field, value)
            }
            ParseError::DuplicateDocument { line_num, qid, docno } => {
                write!(f, "Line {}: duplicate document '{}' for query '{}'", line_num, docno, qid)
            }
        }
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug)]
pub enum IOError {
    FileReadError(io::Error),
    FormatError(ParseError),
}

impl std::fmt::Display for IOError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IOError::FileReadError(e) => write!(f, "I/O Error: {}", e),
            IOError::FormatError(e) => write!(f, "Format Error: {}", e),
        }
    }
}

impl std::error::Error for IOError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrelsRecord {
    pub docno: String,
    pub rel: i64,
}

#[derive(Debug, Clone)]
pub struct QrelsQuery {
    pub qid: String,
    pub records: Vec<QrelsRecord>,
}

#[derive(Debug, Clone)]
pub struct QrelsData {
    pub queries: Vec<QrelsQuery>,
    pub comments: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrelsJGGroup {
    pub jg: String,
    pub records: Vec<QrelsRecord>,
}

#[derive(Debug, Clone)]
pub struct QrelsJGQuery {
    pub qid: String,
    pub groups: Vec<QrelsJGGroup>,
}

#[derive(Debug, Clone)]
pub struct QrelsJGData {
    pub queries: Vec<QrelsJGQuery>,
    pub comments: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunRecord {

    pub docno: String,
    pub sim: f64,
}

#[derive(Debug, Clone)]
pub struct RunQuery {
    pub qid: String,
    pub records: Vec<RunRecord>,
}

#[derive(Debug, Clone)]
pub struct RunData {
    pub run_id: String,
    pub queries: Vec<RunQuery>,
    pub comments: Vec<String>,
}

struct RawQrels {
    qid: String,
    docno: String,
    rel: i64,
    line_num: usize,
}

struct RawRun {
    qid: String,
    docno: String,
    sim: f64,
    run_id: String,
    line_num: usize,
}

/// Read the next physical line from `reader`, rejecting embedded NUL bytes and
/// bare CR characters, stripping a leading UTF-8 BOM on line 1, and accepting
/// LF or CRLF line endings. Returns `Ok(None)` at EOF.
fn read_validated_line<'a, R: BufRead>(
    reader: &mut R,
    raw_buf: &'a mut Vec<u8>,
    line_num: usize,
) -> Result<Option<&'a str>, IOError> {
    raw_buf.clear();
    let n = reader.read_until(b'\n', raw_buf).map_err(IOError::FileReadError)?;
    if n == 0 {
        return Ok(None);
    }

    if let Some(idx) = raw_buf.iter().position(|&b| b == b'\0') {
        return Err(IOError::FormatError(ParseError::NulByte {
            line_num,
            column: idx + 1,
        }));
    }

    let mut slice = raw_buf.as_slice();
    if line_num == 1 && slice.starts_with(&[0xEF, 0xBB, 0xBF]) {
        slice = &slice[3..];
    }

    let content = if let Some(stripped) = slice.strip_suffix(b"\r\n") {
        stripped
    } else if let Some(stripped) = slice.strip_suffix(b"\n") {
        stripped
    } else {
        slice
    };

    if let Some(idx) = content.iter().position(|&b| b == b'\r') {
        return Err(IOError::FormatError(ParseError::BareCarriageReturn {
            line_num,
            column: idx + 1,
        }));
    }

    let line_str = std::str::from_utf8(content).map_err(|e| {
        IOError::FileReadError(io::Error::new(io::ErrorKind::InvalidData, e))
    })?;

    Ok(Some(line_str))
}

/// Parses standard qrels relevance judgments file format.
pub fn parse_trec_qrels<P: AsRef<Path>>(path: P) -> Result<QrelsData, IOError> {
    let file = File::open(path).map_err(IOError::FileReadError)?;
    let mut reader = BufReader::new(file);
    let mut raw_records = Vec::new();
    let mut comments = Vec::new();
    let mut raw_buf = Vec::new();
    let mut line_num = 0;

    while let Some(line) = {
        line_num += 1;
        read_validated_line(&mut reader, &mut raw_buf, line_num)?
    } {
        let trimmed = line.trim();

        if trimmed.is_empty() {
            continue;
        }

        if trimmed.starts_with('#') {
            comments.push(trimmed[1..].to_string());
            continue;
        }

        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() != 4 {
            return Err(IOError::FormatError(ParseError::InvalidFieldCount {
                line_num,
                expected: 4,
                found: parts.len(),
            }));
        }

        let qid = parts[0].to_string();
        let docno = parts[2].to_string();
        let rel_str = parts[3];

        let rel = rel_str.parse::<i64>().map_err(|_| {
            IOError::FormatError(ParseError::InvalidInteger {
                line_num,
                field: "rel".to_string(),
                value: rel_str.to_string(),
            })
        })?;

        raw_records.push(RawQrels {
            qid,
            docno,
            rel,
            line_num,
        });
    }

    if raw_records.is_empty() {
        return Err(IOError::FormatError(ParseError::EmptyFile));
    }

    // Sort by qid first, then docno lexicographically ascending
    raw_records.sort_by(|a, b| {
        match a.qid.cmp(&b.qid) {
            std::cmp::Ordering::Equal => a.docno.cmp(&b.docno),
            other => mt_cmp_order(other),
        }
    });

    // Validate duplicate documents under same query
    for i in 1..raw_records.len() {
        if raw_records[i].qid == raw_records[i - 1].qid && raw_records[i].docno == raw_records[i - 1].docno {
            return Err(IOError::FormatError(ParseError::DuplicateDocument {
                line_num: raw_records[i].line_num,
                qid: raw_records[i].qid.clone(),
                docno: raw_records[i].docno.clone(),
            }));
        }
    }

    // Group into QrelsQuery records in a linear pass
    let mut queries = Vec::new();
    let mut current_query = QrelsQuery {
        qid: raw_records[0].qid.clone(),
        records: vec![QrelsRecord {
            docno: raw_records[0].docno.clone(),
            rel: raw_records[0].rel,
        }],
    };

    for raw in raw_records.into_iter().skip(1) {
        if raw.qid == current_query.qid {
            current_query.records.push(QrelsRecord {
                docno: raw.docno,
                rel: raw.rel,
            });
        } else {
            queries.push(current_query);
            current_query = QrelsQuery {
                qid: raw.qid,
                records: vec![QrelsRecord {
                    docno: raw.docno,
                    rel: raw.rel,
                }],
            };
        }
    }
    queries.push(current_query);

    Ok(QrelsData { queries, comments })
}

struct RawQrelsJG {
    qid: String,
    jg: String,
    docno: String,
    rel: i64,
    line_num: usize,
}

/// Parses judgment groups qrels format (qid  jg  docno  rel).
pub fn parse_trec_qrels_jg<P: AsRef<Path>>(path: P) -> Result<QrelsJGData, IOError> {
    let file = File::open(path).map_err(IOError::FileReadError)?;
    let mut reader = BufReader::new(file);
    let mut raw_records = Vec::new();
    let mut comments = Vec::new();
    let mut raw_buf = Vec::new();
    let mut line_num = 0;

    while let Some(line) = {
        line_num += 1;
        read_validated_line(&mut reader, &mut raw_buf, line_num)?
    } {
        let trimmed = line.trim();

        if trimmed.is_empty() {
            continue;
        }

        if trimmed.starts_with('#') {
            comments.push(trimmed[1..].to_string());
            continue;
        }

        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() != 4 {
            return Err(IOError::FormatError(ParseError::InvalidFieldCount {
                line_num,
                expected: 4,
                found: parts.len(),
            }));
        }

        let qid = parts[0].to_string();
        let jg = parts[1].to_string();
        let docno = parts[2].to_string();
        let rel_str = parts[3];

        let rel = rel_str.parse::<i64>().map_err(|_| {
            IOError::FormatError(ParseError::InvalidInteger {
                line_num,
                field: "rel".to_string(),
                value: rel_str.to_string(),
            })
        })?;

        raw_records.push(RawQrelsJG {
            qid,
            jg,
            docno,
            rel,
            line_num,
        });
    }

    if raw_records.is_empty() {
        return Err(IOError::FormatError(ParseError::EmptyFile));
    }

    // Sort by qid first, then jg, then docno lexicographically ascending
    raw_records.sort_by(|a, b| {
        match a.qid.cmp(&b.qid) {
            std::cmp::Ordering::Equal => match a.jg.cmp(&b.jg) {
                std::cmp::Ordering::Equal => a.docno.cmp(&b.docno),
                other => mt_cmp_order(other),
            },
            other => mt_cmp_order(other),
        }
    });

    // Validate duplicate documents under same query and judgment group
    for i in 1..raw_records.len() {
        if raw_records[i].qid == raw_records[i - 1].qid
            && raw_records[i].jg == raw_records[i - 1].jg
            && raw_records[i].docno == raw_records[i - 1].docno
        {
            return Err(IOError::FormatError(ParseError::DuplicateDocument {
                line_num: raw_records[i].line_num,
                qid: raw_records[i].qid.clone(),
                docno: raw_records[i].docno.clone(),
            }));
        }
    }

    // Group into QrelsJGQuery and QrelsJGGroup in a linear pass
    let mut queries: Vec<QrelsJGQuery> = Vec::new();

    for raw in raw_records {
        if let Some(last_q) = queries.last_mut().filter(|q| q.qid == raw.qid) {
            if let Some(last_g) = last_q.groups.last_mut().filter(|g| g.jg == raw.jg) {
                last_g.records.push(QrelsRecord {
                    docno: raw.docno,
                    rel: raw.rel,
                });
            } else {
                last_q.groups.push(QrelsJGGroup {
                    jg: raw.jg,
                    records: vec![QrelsRecord {
                        docno: raw.docno,
                        rel: raw.rel,
                    }],
                });
            }
        } else {
            queries.push(QrelsJGQuery {
                qid: raw.qid,
                groups: vec![QrelsJGGroup {
                    jg: raw.jg,
                    records: vec![QrelsRecord {
                        docno: raw.docno,
                        rel: raw.rel,
                    }],
                }],
            });
        }
    }

    Ok(QrelsJGData { queries, comments })
}

/// Parses standard results (run) file format.

pub fn parse_trec_run<P: AsRef<Path>>(path: P) -> Result<RunData, IOError> {
    let file = File::open(path).map_err(IOError::FileReadError)?;
    let mut reader = BufReader::new(file);
    let mut raw_records = Vec::new();
    let mut comments = Vec::new();
    let mut raw_buf = Vec::new();
    let mut line_num = 0;
    let mut last_run_id = String::new();

    while let Some(line) = {
        line_num += 1;
        read_validated_line(&mut reader, &mut raw_buf, line_num)?
    } {
        let trimmed = line.trim();

        if trimmed.is_empty() {
            continue;
        }

        if trimmed.starts_with('#') {
            comments.push(trimmed[1..].to_string());
            continue;
        }

        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() < 6 {
            return Err(IOError::FormatError(ParseError::InvalidFieldCount {
                line_num,
                expected: 6,
                found: parts.len(),
            }));
        }

        let qid = parts[0].to_string();
        let docno = parts[2].to_string();
        let sim_str = parts[4];
        let run_id = parts[5].to_string();

        let sim = sim_str.parse::<f64>().map_err(|_| {
            IOError::FormatError(ParseError::InvalidFloat {
                line_num,
                field: "sim".to_string(),
                value: sim_str.to_string(),
            })
        })?;

        if !sim.is_finite() {
            return Err(IOError::FormatError(ParseError::InvalidFloat {
                line_num,
                field: "sim".to_string(),
                value: sim_str.to_string(),
            }));
        }

        if is_underflow_to_zero(sim_str, sim) {
            eprintln!(
                "Warning, line {}: value '{}' underflowed to '{}'.",
                line_num, sim_str, sim
            );
        }

        last_run_id = run_id.clone();

        raw_records.push(RawRun {
            qid,
            docno,
            sim,
            run_id,
            line_num,
        });
    }

    if raw_records.is_empty() {
        return Err(IOError::FormatError(ParseError::EmptyFile));
    }

    // Sort raw records by qid first, then docno lexicographically ascending
    raw_records.sort_by(|a, b| {
        match a.qid.cmp(&b.qid) {
            std::cmp::Ordering::Equal => a.docno.cmp(&b.docno),
            other => mt_cmp_order(other),
        }
    });

    // Validate duplicate documents under same query
    for i in 1..raw_records.len() {
        if raw_records[i].qid == raw_records[i - 1].qid && raw_records[i].docno == raw_records[i - 1].docno {
            return Err(IOError::FormatError(ParseError::DuplicateDocument {
                line_num: raw_records[i].line_num,
                qid: raw_records[i].qid.clone(),
                docno: raw_records[i].docno.clone(),
            }));
        }
    }

    // Group into RunQuery records in a linear pass
    let mut queries = Vec::new();
    let mut current_query = RunQuery {
        qid: raw_records[0].qid.clone(),
        records: vec![RunRecord {
            docno: raw_records[0].docno.clone(),
            sim: raw_records[0].sim,
        }],
    };

    for raw in raw_records.into_iter().skip(1) {
        if raw.qid == current_query.qid {
            current_query.records.push(RunRecord {
                docno: raw.docno,
                sim: raw.sim,
            });
        } else {
            queries.push(current_query);
            current_query = RunQuery {
                qid: raw.qid,
                records: vec![RunRecord {
                    docno: raw.docno,
                    sim: raw.sim,
                }],
            };
        }
    }
    queries.push(current_query);

    Ok(RunData {
        run_id: last_run_id,
        queries,
        comments,
    })
}

/// Returns `true` when a finite `f64` parsed from `s` underflowed to zero
/// (parsed value is `0.0` or `-0.0`, yet the decimal significand has a non-zero
/// digit). Non-zero subnormals and literal zeros return `false`.
fn is_underflow_to_zero(s: &str, val: f64) -> bool {
    if val != 0.0 {
        return false;
    }
    let mantissa = s.split(['e', 'E']).next().unwrap_or("");
    mantissa.bytes().any(|b| matches!(b, b'1'..=b'9'))
}

#[inline]
fn mt_cmp_order(ord: std::cmp::Ordering) -> std::cmp::Ordering {
    ord
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct TempFile {
        path: PathBuf,
    }

    impl TempFile {
        fn new(name: &str, contents: &str) -> Self {
            Self::new_bytes(name, contents.as_bytes())
        }

        fn new_bytes(name: &str, contents: &[u8]) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "te_rust_parser_test_{}_{}_{}.txt",
                std::process::id(),
                id,
                name
            ));
            let mut f = File::create(&path).expect("failed to create temp test file");
            f.write_all(contents).expect("failed to write temp test file");
            Self { path }
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    #[test]
    fn test_parse_trec_run_valid_scores() {
        let f = TempFile::new(
            "ok_run",
            "1 Q0 a 1 5 r\n1 Q0 b 2 -0.0 r\n1 Q0 c 3 1.5e-2 r\n1 Q0 d 4 +2.5 r\n",
        );
        let run = parse_trec_run(&f.path).expect("valid finite scores should parse");
        assert_eq!(run.run_id, "r");
        assert_eq!(run.queries.len(), 1);
        assert_eq!(run.queries[0].records.len(), 4);
    }

    #[test]
    fn test_parse_trec_run_rejects_non_numeric_and_non_finite_scores() {
        let bad_scores = [
            "nan",
            "NaN",
            "-nan",
            "abc",
            "1.5x",
            "inf",
            "-inf",
            "+inf",
            "infinity",
            "1e400",
            "-1e400",
        ];

        for bad in bad_scores {
            let contents = format!("1 Q0 a 1 5 r\n1 Q0 b 2 {} r\n1 Q0 c 3 3 r\n", bad);
            let f = TempFile::new("bad_score", &contents);
            let err = parse_trec_run(&f.path)
                .expect_err(&format!("score '{}' should be rejected", bad));
            match err {
                IOError::FormatError(ParseError::InvalidFloat {
                    line_num,
                    field,
                    value,
                }) => {
                    assert_eq!(line_num, 2, "wrong line_num for '{}'", bad);
                    assert_eq!(field, "sim", "wrong field for '{}'", bad);
                    assert_eq!(value, bad, "wrong value for '{}'", bad);
                }
                other => panic!("expected InvalidFloat for '{}', got {:?}", bad, other),
            }
        }
    }

    #[test]
    fn test_parse_qrels_allows_large_and_extreme_i64_grades() {
        let qrels_file = TempFile::new(
            "large_qrels",
            "1 0 d1 0\n1 0 d2 500000000\n1 0 d3 9223372036854775807\n1 0 d4 -9223372036854775808\n",
        );
        let qrels = parse_trec_qrels(&qrels_file.path).expect("i64 grades should parse");
        assert_eq!(qrels.queries.len(), 1);
        assert_eq!(qrels.queries[0].records.len(), 4);

        let jg_file = TempFile::new(
            "large_qrels_jg",
            "1 jg1 d1 9223372036854775807\n1 jg1 d2 -2\n",
        );
        let jg = parse_trec_qrels_jg(&jg_file.path).expect("i64 jg grades should parse");
        assert_eq!(jg.queries.len(), 1);
        assert_eq!(jg.queries[0].groups[0].records[0].rel, i64::MAX);
    }

    #[test]
    fn test_parsers_skip_leading_utf8_bom_and_reject_bom_only() {
        let bom_qrels = TempFile::new_bytes("bom_qrels", b"\xef\xbb\xbf1 0 d1 1\n1 0 d2 0\n");
        let q = parse_trec_qrels(&bom_qrels.path).expect("BOM qrels should parse");
        assert_eq!(q.queries.len(), 1);
        assert_eq!(q.queries[0].qid, "1");
        assert_eq!(q.queries[0].records.len(), 2);

        let qjg = parse_trec_qrels_jg(&bom_qrels.path).expect("BOM qrels_jg should parse");
        assert_eq!(qjg.queries.len(), 1);
        assert_eq!(qjg.queries[0].qid, "1");

        let bom_comment = TempFile::new_bytes("bom_comment", b"\xef\xbb\xbf# header\n1 0 d1 1\n");
        let qc = parse_trec_qrels(&bom_comment.path).expect("BOM comment qrels should parse");
        assert_eq!(qc.queries.len(), 1);
        assert_eq!(qc.queries[0].qid, "1");
        assert_eq!(qc.comments, vec![" header"]);

        let bom_run = TempFile::new_bytes("bom_run", b"\xef\xbb\xbf1 Q0 d1 1 3 r\n1 Q0 d2 2 1 r\n");
        let r = parse_trec_run(&bom_run.path).expect("BOM run should parse");
        assert_eq!(r.queries.len(), 1);
        assert_eq!(r.queries[0].qid, "1");
        assert_eq!(r.queries[0].records.len(), 2);

        let bom_only = TempFile::new_bytes("bom_only", b"\xef\xbb\xbf");
        assert!(matches!(
            parse_trec_qrels(&bom_only.path),
            Err(IOError::FormatError(ParseError::EmptyFile))
        ));
        assert!(matches!(
            parse_trec_qrels_jg(&bom_only.path),
            Err(IOError::FormatError(ParseError::EmptyFile))
        ));
        assert!(matches!(
            parse_trec_run(&bom_only.path),
            Err(IOError::FormatError(ParseError::EmptyFile))
        ));
    }

    #[test]
    fn test_parsers_reject_nul_bytes_with_location() {
        let nul_field_q = TempFile::new_bytes("nul_field_q", b"1 0 d1\x00x 1\n");
        assert!(matches!(
            parse_trec_qrels(&nul_field_q.path),
            Err(IOError::FormatError(ParseError::NulByte { line_num: 1, column: 7 }))
        ));
        assert!(matches!(
            parse_trec_qrels_jg(&nul_field_q.path),
            Err(IOError::FormatError(ParseError::NulByte { line_num: 1, column: 7 }))
        ));

        let nul_line_q = TempFile::new_bytes("nul_line_q", b"1 0 d1 1\n\x00\n1 0 d3 2\n");
        assert!(matches!(
            parse_trec_qrels(&nul_line_q.path),
            Err(IOError::FormatError(ParseError::NulByte { line_num: 2, column: 1 }))
        ));

        let nul_field_r = TempFile::new_bytes("nul_field_r", b"1 Q0 d1\x00x 1 3 r\n");
        assert!(matches!(
            parse_trec_run(&nul_field_r.path),
            Err(IOError::FormatError(ParseError::NulByte { line_num: 1, column: 8 }))
        ));

        let nul_line_r = TempFile::new_bytes("nul_line_r", b"1 Q0 d1 1 3 r\n\x00\n1 Q0 d3 3 1 r\n");
        assert!(matches!(
            parse_trec_run(&nul_line_r.path),
            Err(IOError::FormatError(ParseError::NulByte { line_num: 2, column: 1 }))
        ));
    }

    #[test]
    fn test_parsers_reject_bare_cr_and_allow_crlf() {
        let cr_run = TempFile::new_bytes("cr_run", b"1 Q0 d1 1 3 r\r1 Q0 d2 2 2 r\r");
        assert!(matches!(
            parse_trec_run(&cr_run.path),
            Err(IOError::FormatError(ParseError::BareCarriageReturn { line_num: 1, column: 14 }))
        ));

        let mid_run = TempFile::new_bytes("mid_run", b"1 Q0 d1 1 3 r\n1 Q0 d2 2 2 r\r1 Q0 d3 3 1 r\n");
        assert!(matches!(
            parse_trec_run(&mid_run.path),
            Err(IOError::FormatError(ParseError::BareCarriageReturn { line_num: 2, column: 14 }))
        ));

        let eof_cr_run = TempFile::new_bytes("eof_cr_run", b"1 Q0 d1 1 3 r\r");
        assert!(matches!(
            parse_trec_run(&eof_cr_run.path),
            Err(IOError::FormatError(ParseError::BareCarriageReturn { line_num: 1, column: 14 }))
        ));

        let cr_qrels = TempFile::new_bytes("cr_qrels", b"1 0 d1 1\r1 0 d2 0\r");
        assert!(matches!(
            parse_trec_qrels(&cr_qrels.path),
            Err(IOError::FormatError(ParseError::BareCarriageReturn { line_num: 1, column: 9 }))
        ));
        assert!(matches!(
            parse_trec_qrels_jg(&cr_qrels.path),
            Err(IOError::FormatError(ParseError::BareCarriageReturn { line_num: 1, column: 9 }))
        ));

        // CRLF line endings remain valid across all parsers
        let crlf_q = TempFile::new_bytes("crlf_q", b"1 0 d1 1\r\n1 0 d2 0\r\n");
        let q = parse_trec_qrels(&crlf_q.path).expect("CRLF qrels should parse");
        assert_eq!(q.queries[0].records.len(), 2);
        let qjg = parse_trec_qrels_jg(&crlf_q.path).expect("CRLF qrels_jg should parse");
        assert_eq!(qjg.queries[0].groups[0].records.len(), 2);

        let crlf_r = TempFile::new_bytes("crlf_r", b"1 Q0 d1 1 3 r\r\n1 Q0 d2 2 1 r\r\n");
        let r = parse_trec_run(&crlf_r.path).expect("CRLF run should parse");
        assert_eq!(r.queries[0].records.len(), 2);
    }

    #[test]
    fn test_is_underflow_to_zero() {
        for s in ["2e-400", "1e-400", "-1e-400", "1e-324", "0.0001e-325"] {
            let v: f64 = s.parse().unwrap();
            assert!(is_underflow_to_zero(s, v), "expected underflow for '{}'", s);
        }
        for s in ["0", "0.0", "-0.0", "+0.0", "0e-400", "0.0E-999", "3e-310", "5e-324", "1.5"] {
            let v: f64 = s.parse().unwrap();
            assert!(!is_underflow_to_zero(s, v), "did not expect underflow for '{}'", s);
        }
    }
}
