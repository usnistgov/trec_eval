/* 
   Copyright (c) 2008 - Chris Buckley. 

   Permission is granted for use and modification of this file for
   research, non-commercial purposes. 
*/

#include "common.h"
#include "sysfunc.h"
#include "trec_eval.h"
#include "functions.h"

/* Procedures for initializing gain values from command-line parameters */

static int valid_int(const char *str)
{
    // Handle negative numbers.
    //
    if (*str == '-' || *str == '+')
        ++str;

    // Handle empty string or just "-" or "+".
    //
    if (!*str)
        return 0;

    // Check for non-digit chars in the rest of the stirng.
    //
    while (*str) {
        if (!isdigit((unsigned char) *str))
            return 0;
        else
            ++str;
    }

    return 1;
}

static int parse_rel_level(const char *str, long *level)
{
    int error = 0;

    if (!valid_int(str))
        return (0);
    *level = str_to_long(str, &error);
    if (error) {
        fprintf(stderr, "trec_eval: Unusable relevance level '%s'\n", str);
        return (UNDEF);
    }
    return (1);
}

int validate_gain_params(const PARAMS * params, int allow_p, int allow_gains)
{
    DOUBLE_PARAM_PAIR *pairs;
    long num_pairs;
    long *levels = NULL;
    long num_levels = 0;
    int seen_p = 0;
    long i, j;

    if (!params || params->num_params == 0)
        return (1);

    pairs = (DOUBLE_PARAM_PAIR *) params->param_values;
    num_pairs = params->num_params;

    if (allow_gains) {
        if (NULL == (levels = Malloc(num_pairs, long)))
            return (UNDEF);
    }

    for (i = 0; i < num_pairs; i++) {
        long level;
        int rc;

        if (allow_p && 0 == strcmp(pairs[i].name, "p")) {
            if (seen_p) {
                fprintf(stderr, "trec_eval: duplicate parameter 'p'\n");
                Free(levels);
                return (UNDEF);
            }
            if (pairs[i].value < 0.0 || pairs[i].value >= 1.0) {
                fprintf(stderr,
                        "trec_eval: parameter 'p' value %g out of range [0, 1)\n",
                        pairs[i].value);
                Free(levels);
                return (UNDEF);
            }
            seen_p = 1;
            continue;
        }
        if (allow_gains) {
            rc = parse_rel_level(pairs[i].name, &level);
            if (rc == UNDEF) {
                Free(levels);
                return (UNDEF);
            }
            if (rc == 1) {
                for (j = 0; j < num_levels; j++) {
                    if (levels[j] == level) {
                        fprintf(stderr,
                                "trec_eval: duplicate relevance level '%s'\n",
                                pairs[i].name);
                        Free(levels);
                        return (UNDEF);
                    }
                }
                levels[num_levels++] = level;
                continue;
            }
        }
        fprintf(stderr, "trec_eval: Unknown parameter '%s'\n", pairs[i].name);
        Free(levels);
        return (UNDEF);
    }

    Free(levels);
    return (1);
}

int setup_gains(const TREC_MEAS * tm, const RES_RELS * res_rels, GAINS * gains)
{
    DOUBLE_PARAM_PAIR *pairs = NULL;
    long num_pairs = 0;
    long i, j;
    long num_gains;

    if (tm->meas_params) {
        pairs = (DOUBLE_PARAM_PAIR *) tm->meas_params->param_values;
        num_pairs = tm->meas_params->num_params;
    }

    if (NULL == (gains->rel_gains = Malloc(MAX(res_rels->num_rel_levels + num_pairs, 1),
                                           REL_GAIN)))
        return (UNDEF);
    num_gains = 0;
    for (i = 0; i < num_pairs; i++) {
        long level;
        int rc;

        if (0 == strcmp(pairs[i].name, "p"))
            continue;
        rc = parse_rel_level(pairs[i].name, &level);
        if (rc != 1) {
            if (rc == 0)
                fprintf(stderr, "trec_eval: Unknown parameter '%s'\n",
                        pairs[i].name);
            Free(gains->rel_gains);
            return (UNDEF);
        }
        gains->rel_gains[num_gains].rel_level = level;
        gains->rel_gains[num_gains].gain = (double) pairs[i].value;
        gains->rel_gains[num_gains].num_at_level = 0;
        num_gains++;
    }

    for (i = 0; i < res_rels->num_rel_levels; i++) {
        long rel_level = res_rels->rel_levels[i].rel_level;
        long num_at_level = res_rels->rel_levels[i].num_at_level;
        for (j = 0; j < num_gains && gains->rel_gains[j].rel_level != rel_level; j++);
        if (j < num_gains)
            /* Was included in list of parameters. Update occurrence info */
            gains->rel_gains[j].num_at_level = num_at_level;
        else {
            /* Not included in list of parameters. New gain level */
            gains->rel_gains[num_gains].rel_level = rel_level;
            gains->rel_gains[num_gains].gain = (double) rel_level;
            gains->rel_gains[num_gains].num_at_level = num_at_level;
            num_gains++;
        }
    }

    /* Sort gains by increasing gain value */
    if (num_gains > 1)
        qsort((char *) gains->rel_gains,
              (size_t) num_gains, sizeof(REL_GAIN), comp_rel_gain);

    gains->total_num_at_levels = 0;
    for (i = 0; i < num_gains; i++)
        gains->total_num_at_levels += gains->rel_gains[i].num_at_level;

    gains->num_gains = num_gains;
    return (1);
}

int comp_rel_gain(const void * ptr1, const void * ptr2)
{
    double g1 = ((const REL_GAIN *) ptr1)->gain;
    double g2 = ((const REL_GAIN *) ptr2)->gain;
    if (g1 < g2)
        return (-1);
    if (g1 > g2)
        return (1);
    return (0);
}

double get_gain(const long rel_level, const GAINS * gains)
{
    long i;
    for (i = 0; i < gains->num_gains; i++)
        if (rel_level == gains->rel_gains[i].rel_level)
            return (gains->rel_gains[i].gain);
    return (0.0);               /* Print Error ?? */
}
