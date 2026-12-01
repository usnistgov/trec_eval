/*
   Copyright (c) 2008 - Chris Buckley.

   Permission is granted for use and modification of this file for
   research, non-commercial purposes.
*/

#include "common.h"
#include "sysfunc.h"
#include "functions.h"
#include <errno.h>
#include <stdint.h>
#include <string.h>

/*
 * Convert a string to a long, with error checking.
 */
long str_to_long(const char *str, int *error)
{
    char *endptr = NULL;
    long value;

    errno = 0;
    *error = 0;
    value = strtol(str, &endptr, 10);
    if (errno == ERANGE) {
        fprintf(stderr, "Error: value `%s' out of range.\n", str);
        *error = 1;
    } else if (endptr == str) {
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
double str_to_double(const char *str, int allow_inf, int *error)
{
    char *endptr = NULL;
    double value;

    errno = 0;
    *error = FALSE;
    value = strtod(str, &endptr);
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
static int read_file_to_buf(const char *filename, const char *func_name,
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
        (unsigned __int64)file_size > SIZE_MAX - 2 ||
        _fseeki64(fd, 0, SEEK_SET) != 0)
#else
    if (fseeko(fd, 0, SEEK_END) != 0 ||
        (file_size = ftello(fd)) <= 0 ||
        (uintmax_t)file_size > (uintmax_t)(SIZE_MAX - 2) ||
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

static int check_nul(const char *buf, size_t size,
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

static int check_bare_cr(const char *buf, size_t size,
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
        {
            long line_no, col;
            compute_line_col(buf, cr, &line_no, &col);
            fprintf(stderr,
                    "%s: Bare CR character in %s '%s' at line %ld, column %ld\n",
                    func_name, file_desc, filename, line_no, col);
        }
        return (UNDEF);
    }
    return (0);
}

static char *skip_utf8_bom(char *buf, size_t size)
{
    if (size >= 3 &&
        (unsigned char)buf[0] == 0xEF &&
        (unsigned char)buf[1] == 0xBB &&
        (unsigned char)buf[2] == 0xBF) {
        return buf + 3;
    }
    return buf;
}

/*
 * Validate and finalize an input buffer of `size` bytes (with at least 2 extra
 * bytes reserved past `size` for an optional trailing '\n' and terminating '\0').
 * Rejects empty buffers, embedded NUL bytes, BOM-only buffers, and bare CR bytes.
 * Skips a leading UTF-8 BOM, returning the content start in *start_out.
 * On error, frees and NULLs *buf_ptr, prints an error message, and returns UNDEF.
 */
int te_prepare_input_buf(char **buf_ptr, size_t size,
                         const char *func_name, const char *file_desc,
                         const char *empty_desc, const char *filename,
                         char **start_out)
{
    char *buf = *buf_ptr;
    char *buf_start;

    *start_out = NULL;

    if (size == 0) {
        if (buf != NULL) {
            Free(buf);
            *buf_ptr = NULL;
        }
        fprintf(stderr, "%s: No %s in file '%s'\n",
                func_name, empty_desc, filename);
        return (UNDEF);
    }

    if (UNDEF == check_nul(buf, size, func_name, file_desc, filename)) {
        Free(buf);
        *buf_ptr = NULL;
        return (UNDEF);
    }

    buf_start = skip_utf8_bom(buf, size);
    if (buf_start == buf + size) {
        fprintf(stderr, "%s: No %s in file '%s'\n",
                func_name, empty_desc, filename);
        Free(buf);
        *buf_ptr = NULL;
        return (UNDEF);
    }

    if (UNDEF == check_bare_cr(buf_start, (size_t)(buf + size - buf_start),
                               func_name, file_desc, filename)) {
        Free(buf);
        *buf_ptr = NULL;
        return (UNDEF);
    }

    /* Append ending newline if not present, Append NULL terminator */
    if (buf[size - 1] != '\n') {
        buf[size] = '\n';
        size++;
    }
    buf[size] = '\0';

    *start_out = buf_start;
    return (0);
}

/*
 * Read an entire input file and validate/finalize its buffer.
 */
int te_read_input_file(const char *filename,
                       const char *func_name, const char *file_desc,
                       const char *empty_desc,
                       char **buf_out, char **start_out)
{
    size_t size = 0;

    *buf_out = NULL;
    *start_out = NULL;

    if (UNDEF == read_file_to_buf(filename, func_name, file_desc,
                                  buf_out, &size))
        return (UNDEF);

    return te_prepare_input_buf(buf_out, size, func_name, file_desc,
                                empty_desc, filename, start_out);
}
