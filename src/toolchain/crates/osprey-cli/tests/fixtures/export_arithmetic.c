// The C host of modes_suite/export_arithmetic.rs: calls Osprey's exported
// arithmetic with every pair of edge values and holds each answer to C's own
// 128-bit integers and IEEE doubles, never to what Osprey printed before.
// EXTRAS adds the exports only the Default program has; WRAPS says the flavor's
// integers wrap instead of failing. [IOS-HOST-ABI] [ANDROID-HOST-ABI]
#include <float.h>
#include <inttypes.h>
#include <math.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>

typedef __int128 wide;
#define COUNT(list) (sizeof(list) / sizeof *(list))

extern int32_t osprey_main(void);
extern int64_t ADD(int64_t, int64_t, int64_t);
extern int64_t SUB(int64_t, int64_t, int64_t);
extern int64_t MUL(int64_t, int64_t, int64_t);
extern int64_t NEGATED(int64_t, int64_t, int64_t);

// 3037000499 squared is the largest square below 2^63; one more overflows.
static const int64_t EDGES[] = {
    INT64_MIN, INT64_MIN + 1, -3037000500, -4294967296, -7, -3, -2, -1, 0, 1,
    2, 3, 7, 3037000499, 3037000500, 4294967296, INT64_MAX - 1, INT64_MAX};
// Two fallbacks tell a fallback apart from an answer that happens to equal it.
static const int64_t FALLBACKS[] = {0, -987654321};

static int checks, failures;

static void same(const char *name, int64_t a, int64_t b, int64_t got, int64_t want) {
    checks++;
    if (got == want) return;
    failures++;
    printf("%s(%" PRId64 ", %" PRId64 ") = %" PRId64 ", not %" PRId64 "\n", name, a, b, got, want);
}

/// What a guarded export answers when the exact result is `exact`.
#ifdef WRAPS
static int64_t settled(wide exact, int64_t fallback) {
    (void)fallback;
    return (int64_t)(uint64_t)exact;
}
#else
static bool fits(wide exact) { return exact >= INT64_MIN && exact <= INT64_MAX; }
static int64_t settled(wide exact, int64_t fallback) {
    return fits(exact) ? (int64_t)exact : fallback;
}
#endif

static void check_ring(int64_t a, int64_t b, int64_t f) {
    same("add", a, b, ADD(a, b, f), settled((wide)a + b, f));
    same("sub", a, b, SUB(a, b, f), settled((wide)a - b, f));
    same("mul", a, b, MUL(a, b, f), settled((wide)a * b, f));
    same("negated", a, b, NEGATED(a, b, f), settled(-(wide)a, f));
}

#ifndef WRAPS
extern int64_t osprey_quotient(int64_t, int64_t, int64_t);
extern int64_t osprey_rest(int64_t, int64_t, int64_t);

static void check_division(int64_t a, int64_t b, int64_t f) {
    same("quotient", a, b, osprey_quotient(a, b, f), b ? settled((wide)a / b, f) : f);
    same("rest", a, b, osprey_rest(a, b, f), b ? (int64_t)((wide)a % b) : f);
}
#endif

#ifdef EXTRAS
extern int64_t osprey_increment(int64_t);
extern int64_t osprey_clamped(int64_t, int64_t);
extern int64_t osprey_wrapped(int64_t, int64_t);
extern int64_t osprey_mixed(int64_t, int64_t, int64_t, int64_t);
extern int64_t osprey_sumOf(int64_t, int64_t, int64_t, int64_t);
extern int64_t osprey_faultKind(int64_t, int64_t, int64_t);
extern int8_t osprey_small(int8_t, int8_t, int8_t);
extern double osprey_ratio(double, double, double);
extern double osprey_floatRest(double, double, double);
extern const char *osprey_receipt(int64_t, int64_t);
extern void osprey_release_string(const char *);
extern size_t osp_arc_live_objects(void);
extern size_t osp_arc_live_bytes(void);

static void check_total(int64_t a, int64_t b) {
    wide exact = (wide)a + b;
    same("clamped", a, b, osprey_clamped(a, b), fits(exact) ? (int64_t)exact : a < 0 ? INT64_MIN : INT64_MAX);
    same("wrapped", a, b, osprey_wrapped(a, b), (int64_t)(uint64_t)exact);
}

/// Several operations under one `try`: the first that faults, from the left, wins.
static void check_compound(int64_t a, int64_t b, int64_t c, int64_t f) {
    wide product = (wide)a * b, spread = (wide)a - b;
    bool whole = fits(product) && fits(product + c) && fits(spread) && spread != 0;
    wide quotient = whole ? (product + c) / spread : 0;
    same("mixed", a, b, osprey_mixed(a, b, c, f), whole && fits(quotient) && c ? (int64_t)(quotient % c) : f);
    bool sums = fits((wide)a + b) && fits((wide)a + b + c);
    same("sumOf", a, b, osprey_sumOf(a, b, c, f), sums ? a + b + c : f);
}

enum { NONE, OVERFLOWED, DIVIDED_BY_ZERO, REMAINDER_BY_ZERO };

static int64_t first_fault(int64_t a, int64_t b, int64_t c) {
    if (b == 0) return DIVIDED_BY_ZERO;
    if (!fits((wide)a / b)) return OVERFLOWED;
    if (c == 0) return REMAINDER_BY_ZERO;
    return fits((wide)a / b % c + a) ? NONE : OVERFLOWED;
}

static void check_kinds(int64_t a, int64_t b) {
    for (size_t k = 0; k < COUNT(EDGES); k++) {
        int64_t c = EDGES[k];
        same("faultKind", a, b, osprey_faultKind(a, b, c), first_fault(a, b, c));
        check_compound(a, b, c, FALLBACKS[k % 2]);
    }
}

/// Every pair of 8-bit numbers there is. [TYPE-NUMERIC-SIZED]
static void check_every_byte_pair(void) {
    for (int a = INT8_MIN; a <= INT8_MAX; a++)
        for (int b = INT8_MIN; b <= INT8_MAX; b++) {
            int exact = a + b;
            bool holds = exact >= INT8_MIN && exact <= INT8_MAX;
            same("small", a, b, osprey_small((int8_t)a, (int8_t)b, 99), holds ? exact : 99);
        }
}

static void same_float(const char *name, double a, double b, double got, double want) {
    checks++;
    if ((isnan(got) && isnan(want)) || memcmp(&got, &want, sizeof got) == 0) return;
    failures++;
    printf("%s(%a, %a) = %a, not %a\n", name, a, b, got, want);
}

/// Only a zero divisor faults, of either sign and under any numerator.
static void check_floats(void) {
    static const double REALS[] = {0.0, -0.0, 1.5, -2.5, 5e-324, DBL_MIN, DBL_MAX, -DBL_MAX, INFINITY, -INFINITY, NAN};
    for (size_t i = 0; i < COUNT(REALS); i++)
        for (size_t j = 0; j < COUNT(REALS); j++) {
            double a = REALS[i], b = REALS[j];
            same_float("ratio", a, b, osprey_ratio(a, b, 0.25), b == 0 ? 0.25 : a / b);
            same_float("floatRest", a, b, osprey_floatRest(a, b, 0.25), b == 0 ? 0.25 : fmod(a, b));
        }
}

/// A fault on the way to a string leaves nothing allocated behind.
static void check_receipt(int64_t a, int64_t b) {
    size_t objects = osp_arc_live_objects(), bytes = osp_arc_live_bytes();
    char want[64];
    wide exact = (wide)a * b;
    if (fits(exact)) snprintf(want, sizeof want, "\xe2\x86\x92 %" PRId64, (int64_t)exact);
    else snprintf(want, sizeof want, "\xe2\x9c\x97 overflow");
    const char *got = osprey_receipt(a, b);
    if (strcmp(got, want) != 0) printf("receipt said \"%s\", not \"%s\"\n", got, want);
    same("receipt", a, b, strcmp(got, want), 0);
    osprey_release_string(got);
    same("live objects", a, b, (int64_t)osp_arc_live_objects(), (int64_t)objects);
    same("live bytes", a, b, (int64_t)osp_arc_live_bytes(), (int64_t)bytes);
}

static void check_extras(void) {
    check_every_byte_pair();
    check_floats();
    for (size_t i = 0; i < COUNT(EDGES); i++) {
        int64_t a = EDGES[i];
        same("increment", a, 1, osprey_increment(a), a == INT64_MAX ? a : a + 1);
        for (size_t j = 0; j < COUNT(EDGES); j++) {
            check_total(a, EDGES[j]);
            check_kinds(a, EDGES[j]);
            check_receipt(a, EDGES[j]);
        }
    }
}
#endif

int main(void) {
    same("osprey_main", 0, 0, osprey_main(), 0);
    for (size_t i = 0; i < COUNT(EDGES); i++)
        for (size_t j = 0; j < COUNT(EDGES); j++)
            for (size_t k = 0; k < COUNT(FALLBACKS); k++) {
                check_ring(EDGES[i], EDGES[j], FALLBACKS[k]);
#ifndef WRAPS
                check_division(EDGES[i], EDGES[j], FALLBACKS[k]);
#endif
            }
#ifdef EXTRAS
    check_extras();
#endif
    printf("%d checks, %d failed\n", checks, failures);
    return failures != 0;
}
