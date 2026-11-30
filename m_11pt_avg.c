/* 
   Copyright (c) 2008 - Chris Buckley. 

   Permission is granted for use and modification of this file for
   research, non-commercial purposes. 
*/

#include <math.h>
#include "common.h"
#include "sysfunc.h"
#include "trec_eval.h"
#include "functions.h"
#include "trec_format.h"

static int
te_init_11ptavg(EPI * epi, TREC_MEAS * tm, TREC_EVAL * eval);
static int
te_calc_11ptavg(const EPI * epi, const REL_INFO * rel_info,
                const RESULTS * results, const TREC_MEAS * tm,
                TREC_EVAL * eval);
static int comp_double(const void *ptr1, const void *ptr2);
static double double_cutoff_array[] = {
    0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0
};

static PARAMS default_11ptavg_cutoffs = {
    NULL, sizeof(double_cutoff_array) / sizeof(double_cutoff_array[0]),
    &double_cutoff_array[0]
};

/* See trec_eval.h for definition of TREC_MEAS */
TREC_MEAS te_meas_11pt_avg = { "11pt_avg",
    "    Interpolated Precision averaged over 11 recall points\n\
    Obsolete, only use for comparisons of old runs; should use map instead.\n\
    Average interpolated at the given recall points - default is the\n\
    11 points being reported for ircl_prn.\n\
    Both map and 11-pt_avg (and even R-prec) can be regarded as estimates of\n\
    the area under the standard ircl_prn curve.\n\
    Warning: name assumes user does not change default parameter values:\n\
    measure name is independent of parameter values and number of parameters.\n\
    Will actually average over all parameter values given.\n\
    To get 3-pt_avg as in trec_eval version 8 and earlier, use\n\
      trec_eval -m 11-pt_avg.0.2,0.5,0.8 ...\n\
    Default usage: -m 11-pt_avg.0.0,.1,.2,.3,.4,.5,.6,.7,.8..9,1.0\n",
    te_init_11ptavg,
    te_calc_11ptavg,
    te_acc_meas_s,
    te_calc_avg_meas_s,
    te_print_single_meas_s_double,
    te_print_final_meas_s_double_p,
    &default_11ptavg_cutoffs, -1
};

static int
te_init_11ptavg(EPI * epi, TREC_MEAS * tm, TREC_EVAL * eval)
{
    double *cutoffs;
    long i;

    if (UNDEF == te_init_meas_s_double_p_double(epi, tm, eval))
        return (UNDEF);

    cutoffs = (double *) tm->meas_params->param_values;
    for (i = 0; i < tm->meas_params->num_params; i++) {
        if (cutoffs[i] < 0.0 || cutoffs[i] > 1.0) {
            fprintf(stderr,
                    "trec_eval: Recall cutoff %g out of range [0, 1]\n",
                    cutoffs[i]);
            return (UNDEF);
        }
    }

    if (tm->meas_params->printable_params && tm->meas_params->num_params > 1) {
        qsort(tm->meas_params->param_values,
              (size_t) tm->meas_params->num_params, sizeof(double),
              comp_double);
    }
    return (1);
}

static int comp_double(const void *ptr1, const void *ptr2)
{
    double a = *((const double *) ptr1);
    double b = *((const double *) ptr2);
    if (a < b)
        return (-1);
    if (a > b)
        return (1);
    return (0);
}

static int
te_calc_11ptavg(const EPI * epi, const REL_INFO * rel_info,
                const RESULTS * results, const TREC_MEAS * tm, TREC_EVAL * eval)
{
    double *cutoff_percents = (double *) tm->meas_params->param_values;
    long *cutoffs;              /* cutoffs expressed in num rel docs instead of percents */
    long current_cut;           /* current index into cutoffs */
    RES_RELS rr;
    long rel_so_far;
    long i;
    double precis, int_precis;
    double sum = 0.0;

    if (0 == tm->meas_params->num_params) {
        fprintf(stderr, "trec_eval.calc_m_11ptavg: No cutoff values\n");
        return (UNDEF);
    }

    if (UNDEF == te_form_res_rels(epi, rel_info, results, &rr))
        return (UNDEF);

    /* translate percentage of rels as given in the measure params, to
       an actual cutoff number of docs.  In v9 and prior, this was done
       by adding 0.9 and casting to an integral type, which is not
       platform-safe. Changing to use rounding is more consistent
       between platforms, but may break equivalence to "historical
       MAP implementations (eg, old trec_eval)" */
    if (NULL == (cutoffs = Malloc(tm->meas_params->num_params, long)))
         return (UNDEF);
    for (i = 0; i < tm->meas_params->num_params; i++) {
        double cutoff = cutoff_percents[i] * rr.num_rel;
        if (!(cutoff > 0.0))
            cutoffs[i] = 0;
        else if (cutoff >= (double) rr.num_rel_ret + 0.5)
            cutoffs[i] = rr.num_rel_ret + 1;
        else
            cutoffs[i] = lround(cutoff);
    }

    current_cut = tm->meas_params->num_params - 1;
    while (current_cut >= 0 && cutoffs[current_cut] > rr.num_rel_ret)
        current_cut--;

    /* Loop over all retrieved docs in reverse order.  Needs to be
       reverse order since are calcualting interpolated precision.
       Int_Prec (X) defined to be MAX (Prec (Y)) for all Y >= X. */
    precis = rr.num_ret ? (double) rr.num_rel_ret / (double) rr.num_ret : 0.0;
    int_precis = precis;
    rel_so_far = rr.num_rel_ret;
    for (i = rr.num_ret; i > 0 && rel_so_far > 0; i--) {
        precis = (double) rel_so_far / (double) i;
        if (int_precis < precis)
            int_precis = precis;
        if (rr.results_rel_list[i - 1] >= epi->relevance_level) {
            while (current_cut >= 0 && rel_so_far == cutoffs[current_cut]) {
                sum += int_precis;
                current_cut--;
            }
            rel_so_far--;
        }
    }

    while (current_cut >= 0) {
        sum += int_precis;
        current_cut--;
    }

    eval->values[tm->eval_index].value =
        sum / (double) tm->meas_params->num_params;
    (void) Free(cutoffs);

    return (1);
}
