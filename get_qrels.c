/*
   Copyright (c) 2008 - Chris Buckley.

   Permission is granted for use and modification of this file for
   research, non-commercial purposes.
*/

#include "common.h"
#include "sysfunc.h"
#include "trec_eval.h"
#include "trec_format.h"
#include "functions.h"
#include <ctype.h>
#include <errno.h>
#include <stdint.h>
#include <string.h>

/*
 * Convert a string to a long, with error checking.
 */
long str_to_long(const char * str, int * error) {
    char *endptr = NULL;
    errno = 0;

    *error = 0;
    long value = strtol(str, &endptr, 10);
    if (errno == ERANGE) {
        /* value is 0 */
        fprintf(stderr, "Error: value `%s' out of range.\n", str);
        *error = 1;
    } else if (endptr == str) {
        /* value is 0 */
        fprintf(stderr, "Error: value `%s' could not be parsed.\n", str);
        *error = 1;
    } else if (*endptr != '\0') {
        fprintf(stderr, "Warning, value `%s' partially read as `%ld'.\n", str, value);
    }
    return value;
}

/*
 * Convert a string to a double, with error checking.
 * Rejects unparseable strings and NaN. Infinite values are rejected unless
 * allow_inf is TRUE; overflow warns when allow_inf is TRUE, and underflow
 * to zero (ERANGE with a zero result) emits a warning while non-zero
 * subnormals are allowed silently. Trailing characters after a valid number
 * emit a warning.
 */
double str_to_double(const char * str, int allow_inf, int * error) {
    char *endptr = NULL;
    errno = 0;

    *error = FALSE;
    double value = strtod(str, &endptr);
    if (endptr == str) {
        fprintf(stderr, "Error: value `%s' could not be parsed.\n", str);
        *error = TRUE;
        return 0.0;
    }
    if (isnan(value)) {
        fprintf(stderr, "Error: value `%s' is NaN.\n", str);
        *error = TRUE;
        return 0.0;
    }
    if (isinf(value)) {
        if (!allow_inf) {
            fprintf(stderr, "Error: value `%s' is infinite or out of range.\n", str);
            *error = TRUE;
            return 0.0;
        }
        if (errno == ERANGE) {
            fprintf(stderr, "Warning, value `%s' overflowed to `%g'.\n", str, value);
        }
    } else if (errno == ERANGE && value == 0.0) {
        fprintf(stderr, "Warning, value `%s' underflowed to `%g'.\n", str, value);
    }
    if (*endptr != '\0') {
        fprintf(stderr, "Warning, value `%s' partially read as `%g'.\n", str, value);
    }
    return value;
}

/*
 * Read an entire file into a newly malloc'd buffer with 2 extra bytes
 * reserved for an optional trailing '\n' and terminating '\0'.
 * Supports files >= 2 GiB on 64-bit POSIX and Windows.
 */
int te_read_file_to_buf(const char *filename, const char *func_name,
                        const char *file_desc, char **buf_out,
                        size_t *size_out)
{
    FILE *fd;
    char *buf;
    size_t size;
    size_t bytes_read = 0;
#ifdef _WIN32
    __int64 file_size;
#else
    off_t file_size;
#endif

    *buf_out = NULL;
    *size_out = 0;

    fd = fopen(filename, "rb");
    if (fd == NULL) {
        fprintf(stderr, "%s: Cannot read %s '%s'\n",
                func_name, file_desc, filename);
        return (UNDEF);
    }
#ifdef _WIN32
    if (_fseeki64(fd, 0, SEEK_END) != 0 ||
        (file_size = _ftelli64(fd)) <= 0 ||
        (unsigned __int64)file_size > (size_t)-1 - 2 ||
        _fseeki64(fd, 0, SEEK_SET) != 0)
#else
    if (fseeko(fd, 0, SEEK_END) != 0 ||
        (file_size = ftello(fd)) <= 0 ||
        (uintmax_t)file_size > (uintmax_t)((size_t)-1 - 2) ||
        fseeko(fd, 0, SEEK_SET) != 0)
#endif
    {
        (void)fclose(fd);
        fprintf(stderr, "%s: Cannot read %s '%s'\n",
                func_name, file_desc, filename);
        return (UNDEF);
    }

    size = (size_t)file_size;
    buf = malloc(size + 2);
    if (buf == NULL) {
        (void)fclose(fd);
        fprintf(stderr, "%s: Cannot read %s '%s'\n",
                func_name, file_desc, filename);
        return (UNDEF);
    }

    while (bytes_read < size) {
        size_t remaining = size - bytes_read;
        size_t chunk = remaining < (64UL * 1024 * 1024)
            ? remaining : (64UL * 1024 * 1024);
        size_t n = fread(buf + bytes_read, 1, chunk, fd);
        if (n == 0) {
            (void)fclose(fd);
            Free(buf);
            fprintf(stderr, "%s: Cannot read %s '%s'\n",
                    func_name, file_desc, filename);
            return (UNDEF);
        }
        bytes_read += n;
    }

    if (fclose(fd) != 0) {
        Free(buf);
        fprintf(stderr, "%s: Cannot read %s '%s'\n",
                func_name, file_desc, filename);
        return (UNDEF);
    }

    *buf_out = buf;
    *size_out = size;
    return (0);
}

static void compute_line_col(const char *buf, const char *pos,
                             long *line_no, long *col)
{
    long line = 1;
    const char *line_start = buf;
    const char *p;
    for (p = buf; p < pos; p++) {
        if (*p == '\n') {
            line++;
            line_start = p + 1;
        }
    }
    *line_no = line;
    *col = (long)(pos - line_start) + 1;
}

/*
 * Reject input buffers containing embedded NUL bytes, reporting the 1-based
 * line and column of the first NUL byte.
 */
int te_check_nul(const char *buf, size_t size,
                 const char *func_name, const char *file_desc,
                 const char *filename)
{
    const char *nul = memchr(buf, '\0', size);
    if (nul != NULL) {
        long line_no, col;
        compute_line_col(buf, nul, &line_no, &col);
        fprintf(stderr,
                "%s: NUL character in %s '%s' at line %ld, column %ld\n",
                func_name, file_desc, filename, line_no, col);
        return (UNDEF);
    }
    return (0);
}

/*
 * Reject input buffers containing bare CR bytes ('\r' not followed by '\n'),
 * reporting the 1-based line and column of the first bare CR. CRLF ('\r\n')
 * line endings are permitted.
 */
int te_check_bare_cr(const char *buf, size_t size,
                     const char *func_name, const char *file_desc,
                     const char *filename)
{
    const char *p = buf;
    const char *end = buf + size;
    while (p < end) {
        const char *cr = memchr(p, '\r', (size_t)(end - p));
        if (cr == NULL)
            return (0);
        if (cr + 1 < end && cr[1] == '\n') {
            p = cr + 2;
            continue;
        }
        long line_no, col;
        compute_line_col(buf, cr, &line_no, &col);
        fprintf(stderr,
                "%s: Bare CR character in %s '%s' at line %ld, column %ld\n",
                func_name, file_desc, filename, line_no, col);
        return (UNDEF);
    }
    return (0);
}

/*
 * Skip a leading UTF-8 byte-order mark (EF BB BF) if present, returning a
 * pointer to the first byte of content.
 */
char *te_skip_utf8_bom(char *buf, size_t size)
{
    if (size >= 3 &&
        (unsigned char)buf[0] == 0xEF &&
        (unsigned char)buf[1] == 0xBB &&
        (unsigned char)buf[2] == 0xBF) {
        return buf + 3;
    }
    return buf;
}

/* Read all relevance information from text_qrels_file.
Relevance for each docno to qid is determined from text_qrels_file, which
consists of text tuples of the form
   qid  iter  docno  rel
giving TREC document numbers (docno, a string) and their relevance (rel,
a non-negative integer, or a negative integer for unjudged) to query qid
(a string).  Iter is ignored.
Fields are separated by whitespace, string fields can contain no whitespace.
File may contain no NULL characters.

All <docno,rel> pairs stored in per query arrays within all_rel_info.
Each list of query judgments is sorted lexicographically by docno.
*/

/* Declarations in trec_eval.h (generic q info) and trec_format.h
   (qrels specific info) for the output format */
/*
    typedef struct {                    * For each relevance judgement *
        char *docno;                       * document id *
        long rel;                          * document judgement *
    } TEXT_QRELS;

    typedef struct {                    * For each qid in query *
        long num_text_qrels;               * number of judged documents *
        TEXT_QRELS *text_qrels;            * Array of judged TEXT_QRELS.
                          Kept sorted by docno *
    } TEXT_QRELS_INFO;

    typedef struct {
        char *qid;                      * query id *
        char *rel_format;               * format of rel_info data. Eg, "qrels" *
        void *q_rel_info;               * relevance info for this qid *
    } REL_INFO;

    typedef struct {                    * Overall relevance judgements *
        long num_q_rels;                * Number of REL_INFO queries *
        long max_num_q_rels;            * Num queries space reserved for *
        REL_INFO *rel_info;             * Array of REL_INFO queries *
    } ALL_REL_INFO;
*/
/* Temp structure for values in input line */
typedef struct
{
    char *qid;
    char *docno;
    char *rel;
} LINES;

static int parse_qrels_line(char **start_ptr, char **qid_ptr,
                            char **docno_ptr, char **rel_ptr);

static int comp_lines_qid_docno(const void * ptr1, const void * ptr2);

/* static pools of memory, allocated here and never changed.
   Declared static so one day I can write a cleanup procedure to free them */
static char *trec_qrels_buf = NULL;
static TEXT_QRELS_INFO *text_info_pool = NULL;
static TEXT_QRELS *text_qrels_pool = NULL;
static REL_INFO *rel_info_pool = NULL;

int te_get_qrels(EPI *epi, char *text_qrels_file, ALL_REL_INFO *all_rel_info)
{
    size_t size = 0;
    char *buf_start;
    char *ptr;
    char *current_qid;
    size_t i;
    LINES *lines;
    LINES *line_ptr;
    size_t num_lines;
    long line_no;
    long num_qid;
    int error = 0;
    /* current pointers into static pools above */
    REL_INFO *rel_info_ptr;
    TEXT_QRELS_INFO *text_info_ptr;
    TEXT_QRELS *text_qrels_ptr;

    /* Read entire file into memory */
    if (UNDEF == te_read_file_to_buf(text_qrels_file,
                                     "trec_eval.get_qrels", "qrels file",
                                     &trec_qrels_buf, &size))
        return (UNDEF);

    if (UNDEF == te_check_nul(trec_qrels_buf, size,
                              "trec_eval.get_qrels", "qrels file",
                              text_qrels_file))
    {
        Free(trec_qrels_buf);
        trec_qrels_buf = NULL;
        return (UNDEF);
    }

    buf_start = te_skip_utf8_bom(trec_qrels_buf, size);
    if (buf_start == trec_qrels_buf + size)
    {
        fprintf(stderr,
                "trec_eval.get_qrels: No judgments in file '%s'\n",
                text_qrels_file);
        Free(trec_qrels_buf);
        trec_qrels_buf = NULL;
        return (UNDEF);
    }

    if (UNDEF == te_check_bare_cr(buf_start,
                                  (size_t)(trec_qrels_buf + size - buf_start),
                                  "trec_eval.get_qrels", "qrels file",
                                  text_qrels_file))
    {
        Free(trec_qrels_buf);
        trec_qrels_buf = NULL;
        return (UNDEF);
    }

    /* Append ending newline if not present, Append NULL terminator */
    if (trec_qrels_buf[size - 1] != '\n')
    {
        trec_qrels_buf[size] = '\n';
        size++;
    }
    trec_qrels_buf[size] = '\0';

    /* Count number of non-comment lines in file */
    num_lines = 0;
    ptr = buf_start;
    while (*ptr != '\0')
    {
        if (*ptr != '#')
            num_lines++;
        ptr = index(ptr, '\n') + 1;
    }

    if (num_lines == 0)
    {
        fprintf(stderr,
                "trec_eval.get_qrels: No judgments in file '%s'\n",
                text_qrels_file);
        Free(trec_qrels_buf);
        trec_qrels_buf = NULL;
        return (UNDEF);
    }

    /* Get all lines */
    if (NULL == (lines = Malloc(num_lines, LINES)))
        return (UNDEF);
    line_ptr = lines;
    line_no = 1;
    ptr = buf_start;
    while (*ptr) {
        /* Ignore blank lines and comments (including indented comments) */
        while (*ptr && *ptr != '\n' && isspace((unsigned char)*ptr))
            ptr++;
        if (*ptr == '\n') {
            ptr++;
            line_no++;
            continue;
        } else if (*ptr == '#') {
            ptr = index(ptr, '\n') + 1;
            line_no++;
            continue;
        }
		if (UNDEF == parse_qrels_line (&ptr, &line_ptr->qid,
									   &line_ptr->docno, &line_ptr->rel)) {
			fprintf (stderr, "trec_eval.get_qrels: Malformed line %ld\n",
					 line_no);
			Free(lines);
			return (UNDEF);
		}
		line_ptr++;
		line_no++;
    }
    num_lines = line_ptr - lines;
    if (num_lines == 0)
    {
        fprintf(stderr,
                "trec_eval.get_qrels: No judgments in file '%s'\n",
                text_qrels_file);
        Free(lines);
        Free(trec_qrels_buf);
        trec_qrels_buf = NULL;
        return (UNDEF);
    }

    /* Sort all lines by qid, then docno */
    qsort((char *)lines, num_lines, sizeof(LINES), comp_lines_qid_docno);

    /* Go through lines and count number of qid */
    num_qid = 1;
    for (i = 1; i < num_lines; i++)
    {
        if (strcmp(lines[i - 1].qid, lines[i].qid))
            /* New query */
            num_qid++;
    }

    /* Allocate space for queries */
    if (NULL == (rel_info_pool = Malloc(num_qid, REL_INFO)) ||
        NULL == (text_info_pool = Malloc(num_qid, TEXT_QRELS_INFO)) ||
        NULL == (text_qrels_pool = Malloc(num_lines, TEXT_QRELS)))
        return (UNDEF);

    rel_info_ptr = rel_info_pool;
    text_info_ptr = text_info_pool;
    text_qrels_ptr = text_qrels_pool;

    /* Go through lines and store all info */
    current_qid = "";
    for (i = 0; i < num_lines; i++)
    {
        if (strcmp(current_qid, lines[i].qid))
        {
            /* New query.  End old query and start new one */
            if (i != 0)
            {
                text_info_ptr->num_text_qrels =
                    text_qrels_ptr - text_info_ptr->text_qrels;
                text_info_ptr++;
                rel_info_ptr++;
            }
            current_qid = lines[i].qid;
            text_info_ptr->text_qrels = text_qrels_ptr;
            *rel_info_ptr = (REL_INFO){
                current_qid, "qrels", text_info_ptr};
        }
        text_qrels_ptr->docno = lines[i].docno;
        text_qrels_ptr->rel = str_to_long(lines[i].rel, &error);
        if (error) {
            fprintf(stderr, "trec_eval: Unusable relevance level '%s'\n",
                    lines[i].rel);
            return (UNDEF);
        }
        text_qrels_ptr++;
    }
    /* End last qid */
    text_info_ptr->num_text_qrels = text_qrels_ptr - text_info_ptr->text_qrels;

    all_rel_info->num_q_rels = num_qid;
    all_rel_info->rel_info = rel_info_pool;

    Free(lines);
    return (1);
}

static int comp_lines_qid_docno(const void * ptr1, const void * ptr2)
{
    LINES* p1 = (LINES *) ptr1;
    LINES* p2 = (LINES *) ptr2;
    int cmp = strcmp(p1->qid, p2->qid);
    if (cmp)
        return (cmp);
    return (strcmp(p1->docno, p2->docno));
}

static int
parse_qrels_line(char **start_ptr, char **qid_ptr,
                 char **docno_ptr, char **rel_ptr)
{
    char *ptr = *start_ptr;

    /* Get qid */
    while (*ptr != '\n' && isspace(*ptr))
        ptr++;
    *qid_ptr = ptr;
    while (!isspace(*ptr))
        ptr++;
    if (*ptr == '\n')
        return (UNDEF);
    *ptr++ = '\0';
    /* Get iter, ignore */
    while (*ptr != '\n' && isspace(*ptr))
        ptr++;
    while (!isspace(*ptr))
        ptr++;
    if (*ptr == '\n')
        return (UNDEF);
    ptr++;
    /* Get docno */
    while (*ptr != '\n' && isspace(*ptr))
        ptr++;
    *docno_ptr = ptr;
    while (!isspace(*ptr))
        ptr++;
    if (*ptr == '\n')
        return (UNDEF);
    *ptr++ = '\0';
    /* Get relevance */
    while (*ptr != '\n' && isspace(*ptr))
        ptr++;
    if (*ptr == '\n')
        return (UNDEF);
    *rel_ptr = ptr;
    while (!isspace(*ptr))
        ptr++;
    if (*ptr != '\n')
    {
        *ptr++ = '\0';
        while (*ptr != '\n' && isspace(*ptr))
            ptr++;
        if (*ptr != '\n')
            return (UNDEF);
    }
    *ptr++ = '\0';
    *start_ptr = ptr;
    return (0);
}

int te_get_qrels_cleanup()
{
    if (trec_qrels_buf != NULL)
    {
        Free(trec_qrels_buf);
        trec_qrels_buf = NULL;
    }
    if (text_info_pool != NULL)
    {
        Free(text_info_pool);
        text_info_pool = NULL;
    }
    if (text_qrels_pool != NULL)
    {
        Free(text_qrels_pool);
        text_qrels_pool = NULL;
    }
    if (rel_info_pool != NULL)
    {
        Free(rel_info_pool);
        rel_info_pool = NULL;
    }
    return (1);
}
