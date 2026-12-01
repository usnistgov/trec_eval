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


/* Read a Zscore file containing means and stddev from a reference set of runs
for each measure and qid to be calculated.
Format of Zscore file is 
     qid  measure_name  mean stddev
where measure_name and qid are strings, and mean and stddev are doubles.

Fields are separated by whitespace, string fields can contain no whitespace.
File may contain no NULL characters.

All values are stored in per query arrays within Zscores.
Each list of query judgments is sorted lexicographically by docno.
*/

/* Declarations in trec_eval.h (generic q info) for the input format */
/*
  typedef struct {
    char *meas;
    double mean;
    double stddev;
  } ZSCORE_QID;
  typedef struct {
    char *qid;
    long num_zscores;
    ZSCORE_QID *zscores;
  } ZSCORES;
  typedef struct {
    long num_q_zscores;
    ZSCORES *q_zscores;
  } ALL_ZSCORES;
*/

/* Temp structure for values in input line */
typedef struct {
    char *qid;
    char *meas;
    double mean;
    double stddev;
} LINES;

static int parse_zscore_line(char **start_ptr, char **qid_ptr, char **meas_ptr,
                             char **mean_ptr, char **stddev_ptr);

static int comp_lines_qid_meas(const void * ptr1, const void * ptr2);


/* static pools of memory, allocated here and never changed.  */
static char *trec_zscores_buf = NULL;
static ZSCORE_QID *text_zscores_pool = NULL;
static ZSCORES *zscores_pool = NULL;

int
te_get_zscores(const EPI * epi, const char *zscores_file,
               ALL_ZSCORES * all_zscores)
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
    char *mean_str = NULL;
    char *stddev_str = NULL;
    int error = 0;
    /* current pointers into static pools above */
    ZSCORE_QID *text_zscores_ptr;
    ZSCORES *zscores_ptr;

    /* Read entire file into memory */
    if (UNDEF == te_read_file_to_buf(zscores_file,
                                     "trec_eval.get_zscores", "zscores file",
                                     &trec_zscores_buf, &size))
        return (UNDEF);

    if (UNDEF == te_check_nul(trec_zscores_buf, size,
                              "trec_eval.get_zscores", "zscores file",
                              zscores_file)) {
        Free(trec_zscores_buf);
        trec_zscores_buf = NULL;
        return (UNDEF);
    }

    buf_start = te_skip_utf8_bom(trec_zscores_buf, size);
    if (buf_start == trec_zscores_buf + size) {
        fprintf(stderr,
                "trec_eval.get_zscores: No zscores in file '%s'\n",
                zscores_file);
        Free(trec_zscores_buf);
        trec_zscores_buf = NULL;
        return (UNDEF);
    }

    if (UNDEF == te_check_bare_cr(buf_start,
                                  (size_t) (trec_zscores_buf + size - buf_start),
                                  "trec_eval.get_zscores", "zscores file",
                                  zscores_file)) {
        Free(trec_zscores_buf);
        trec_zscores_buf = NULL;
        return (UNDEF);
    }

    /* Append ending newline if not present, Append NULL terminator */
    if (trec_zscores_buf[size - 1] != '\n') {
        trec_zscores_buf[size] = '\n';
        size++;
    }
    trec_zscores_buf[size] = '\0';

    /* Count number of lines in file */
    num_lines = 0;
    for (ptr = buf_start; *ptr; ptr = index(ptr, '\n') + 1)
        num_lines++;

    /* Get all lines */
    if (NULL == (lines = Malloc(num_lines, LINES)))
        return (UNDEF);
    line_ptr = lines;
    line_no = 1;
    ptr = buf_start;
    while (*ptr) {
        /* Ignore blank lines and comments (including indented comments) */
        while (*ptr && *ptr != '\n' && isspace((unsigned char) *ptr))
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
        if (UNDEF == parse_zscore_line(&ptr, &line_ptr->qid, &line_ptr->meas,
                                       &mean_str, &stddev_str)) {
            fprintf(stderr, "trec_eval.get_zscores: Malformed line %ld\n",
                    line_no);
            Free(lines);
            Free(trec_zscores_buf);
            trec_zscores_buf = NULL;
            return (UNDEF);
        }
        line_ptr->mean = str_to_double(mean_str, FALSE, &error);
        if (error) {
            fprintf(stderr, "trec_eval.get_zscores: Unusable mean '%s' on line %ld\n",
                    mean_str, line_no);
            Free(lines);
            Free(trec_zscores_buf);
            trec_zscores_buf = NULL;
            return (UNDEF);
        }
        line_ptr->stddev = str_to_double(stddev_str, FALSE, &error);
        if (error) {
            fprintf(stderr, "trec_eval.get_zscores: Unusable stddev '%s' on line %ld\n",
                    stddev_str, line_no);
            Free(lines);
            Free(trec_zscores_buf);
            trec_zscores_buf = NULL;
            return (UNDEF);
        }
        if (line_ptr->stddev < 0.0) {
            fprintf(stderr, "trec_eval.get_zscores: Negative stddev '%s' on line %ld\n",
                    stddev_str, line_no);
            Free(lines);
            Free(trec_zscores_buf);
            trec_zscores_buf = NULL;
            return (UNDEF);
        }
        line_ptr++;
        line_no++;
    }
    num_lines = line_ptr - lines;
    if (num_lines == 0) {
        fprintf(stderr,
                "trec_eval.get_zscores: No zscores in file '%s'\n",
                zscores_file);
        Free(lines);
        Free(trec_zscores_buf);
        trec_zscores_buf = NULL;
        return (UNDEF);
    }

    /* Sort all lines by qid, then meas */
    qsort((char *) lines, num_lines, sizeof(LINES), comp_lines_qid_meas);

    /* Go through lines and count number of qid */
    num_qid = 1;
    for (i = 1; i < num_lines; i++) {
        if (strcmp(lines[i - 1].qid, lines[i].qid))
            /* New query */
            num_qid++;
    }

    /* Allocate space for queries */
    if (NULL == (zscores_pool = Malloc(num_qid, ZSCORES)) ||
        NULL == (text_zscores_pool = Malloc(num_lines, ZSCORE_QID)))
        return (UNDEF);

    zscores_ptr = zscores_pool;
    text_zscores_ptr = text_zscores_pool;

    /* Go through lines and store all info */
    current_qid = "";
    for (i = 0; i < num_lines; i++) {
        if (strcmp(current_qid, lines[i].qid)) {
            /* New query.  End old query and start new one */
            if (i != 0) {
                zscores_ptr->num_zscores =
                    text_zscores_ptr - zscores_ptr->zscores;
                zscores_ptr++;
            }
            current_qid = lines[i].qid;
            zscores_ptr->qid = current_qid;
            zscores_ptr->zscores = text_zscores_ptr;
        }
        text_zscores_ptr->meas = lines[i].meas;
        text_zscores_ptr->mean = lines[i].mean;
        text_zscores_ptr->stddev = lines[i].stddev;
        text_zscores_ptr++;
    }
    /* End last qid */
    zscores_ptr->num_zscores = text_zscores_ptr - zscores_ptr->zscores;

    all_zscores->num_q_zscores = num_qid;
    all_zscores->q_zscores = zscores_pool;

    Free(lines);
    return (1);
}

static int comp_lines_qid_meas(const void * ptr1, const void * ptr2)
{
    LINES *p1 = (LINES*) ptr1;
    LINES *p2 = (LINES*) ptr2;
    int cmp = strcmp(p1->qid, p2->qid);
    if (cmp)
        return (cmp);
    return (strcmp(p1->meas, p2->meas));
}

static int
parse_zscore_line(char **start_ptr, char **qid_ptr, char **meas_ptr,
                  char **mean_ptr, char **stddev_ptr)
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
    /* Get meas */
    while (*ptr != '\n' && isspace(*ptr))
        ptr++;
    *meas_ptr = ptr;
    while (!isspace(*ptr))
        ptr++;
    if (*ptr == '\n')
        return (UNDEF);
    *ptr++ = '\0';
    /* Get mean */
    while (*ptr != '\n' && isspace(*ptr))
        ptr++;
    *mean_ptr = ptr;
    while (!isspace(*ptr))
        ptr++;
    if (*ptr == '\n')
        return (UNDEF);
    *ptr++ = '\0';
    /* Get stddev */
    while (*ptr != '\n' && isspace(*ptr))
        ptr++;
    if (*ptr == '\n')
        return (UNDEF);
    *stddev_ptr = ptr;
    while (!isspace(*ptr))
        ptr++;
    if (*ptr != '\n') {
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


int te_get_zscores_cleanup()
{
    if (trec_zscores_buf != NULL) {
        Free(trec_zscores_buf);
        trec_zscores_buf = NULL;
    }
    if (text_zscores_pool != NULL) {
        Free(text_zscores_pool);
        text_zscores_pool = NULL;
    }
    if (zscores_pool != NULL) {
        Free(zscores_pool);
        zscores_pool = NULL;
    }
    return (1);
}
