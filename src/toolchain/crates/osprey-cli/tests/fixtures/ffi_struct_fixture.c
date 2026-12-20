/* Real C11 struct-by-value FFI test fixture ([FFI-STRUCT-VALUE], #795).
 * Compiled by `osprey-cli/tests/ffi_struct_abi.rs` with the platform's C
 * compiler and linked into Osprey programs to verify exact ABI compatibility
 * across Apple ARM64, Linux x86-64 System V, Windows x64, and Linux ARM64. */

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

typedef struct {
    int32_t a;
} Small1;

typedef struct {
    bool ok;
} SingleBool;

typedef struct {
    uint8_t a;
    uint8_t b;
    uint8_t c;
} Odd3;

typedef struct {
    uint32_t row;
    uint32_t col;
} TSPoint;

typedef struct {
    int64_t a;
    const void *b;
} Pair16;

typedef struct {
    int64_t a;
    uint32_t b;
} Mixed12;

typedef struct {
    uint8_t tag;
    int64_t val;
} AlignPad;

typedef struct {
    float x;
    float y;
} Hfa2F;

typedef struct {
    double x;
    double y;
    double z;
} Hfa3D;

typedef struct {
    double a;
    double b;
    double c;
    double d;
} Hfa4D;

typedef struct {
    double a;
    double b;
    double c;
    double d;
    double e;
} Hfa5D;

typedef struct {
    int32_t a;
    float b;
} MixedIF;

typedef struct {
    int64_t a;
    double b;
} MixedID;

typedef struct {
    float a;
    double b;
} MixedFD;

/* Exact tree-sitter TSNode shape (32 bytes on 64-bit). */
typedef struct {
    uint32_t c0;
    uint32_t c1;
    uint32_t c2;
    uint32_t c3;
    const void *id;
    const void *tree;
} TSNode;

/* Exact tree-sitter TSRange shape (24 bytes, nested TSPoint). */
typedef struct {
    TSPoint start_point;
    TSPoint end_point;
    uint32_t start_byte;
    uint32_t end_byte;
} TSRange;

typedef struct {
    int8_t a;
    int16_t b;
    int32_t c;
    int64_t d;
    uint8_t e;
    uint16_t f;
    uint32_t g;
    uint16_t h;
    float i;
    double j;
    bool k;
    const void *p;
} AllScalars;

static const int FAKE_TREE = 0x1234;
static const int FAKE_ROOT_ID = 0x5678;
static const int FAKE_CHILD_ID = 0x9abc;

const void *ffi_test_fake_tree(void) { return &FAKE_TREE; }

TSNode ffi_ts_tree_root_node(const void *tree) {
    TSNode n = {10u, 20u, 30u, 40u, &FAKE_ROOT_ID, tree};
    return n;
}

/* Deliberately mutates its by-value parameter to prove Osprey's heap record
 * is never aliased or corrupted by the C callee (AAPCS64/Win64 allow callee
 * modification of indirect copies). */
uint32_t ffi_ts_node_end_byte(TSNode node) {
    uint32_t result = node.c1;
    if (node.tree != &FAKE_TREE) {
        return 999999u;
    }
    node.c0 = 0xdeadbeefu;
    node.c1 = 0xdeadbeefu;
    node.id = (const void *)0;
    node.tree = (const void *)0;
    return result;
}

TSNode ffi_ts_node_named_child(TSNode parent, uint32_t index) {
    TSNode child = {
        parent.c0 + index,
        parent.c1 + index * 10u,
        parent.c2 + 1u,
        parent.c3 + 2u,
        &FAKE_CHILD_ID,
        parent.tree,
    };
    parent.c1 = 0u;
    return child;
}

bool ffi_ts_node_eq(TSNode a, TSNode b) {
    return a.c0 == b.c0 && a.c1 == b.c1 && a.c2 == b.c2 && a.c3 == b.c3
        && a.id == b.id && a.tree == b.tree;
}

bool ffi_ts_node_is_null(TSNode node) { return node.id == (const void *)0; }

const char *ffi_ts_node_type(TSNode node) {
    if (node.id == &FAKE_ROOT_ID) {
        return "module";
    }
    if (node.id == &FAKE_CHILD_ID) {
        return "assignment";
    }
    return "unknown";
}

TSPoint ffi_ts_node_start_point(TSNode node) {
    TSPoint p = {node.c2, node.c3};
    return p;
}

TSRange ffi_ts_node_range(TSNode node) {
    TSRange r = {
        {node.c2, node.c3},
        {node.c2 + 5u, node.c3 + 7u},
        node.c0,
        node.c1,
    };
    return r;
}

int64_t ffi_sum_range(TSRange r) {
    return (int64_t)r.start_point.row * 1000
        + (int64_t)r.start_point.col * 100
        + (int64_t)r.end_point.row * 10
        + (int64_t)r.end_point.col
        + (int64_t)r.start_byte
        + (int64_t)r.end_byte;
}

Small1 ffi_round_small(Small1 s) {
    s.a += 7;
    return s;
}

SingleBool ffi_round_bool(SingleBool b) {
    SingleBool out = {!b.ok};
    return out;
}

Odd3 ffi_round_odd3(Odd3 o) {
    Odd3 out = {(uint8_t)(o.a + 1u), (uint8_t)(o.b + 2u), (uint8_t)(o.c + 3u)};
    return out;
}

TSPoint ffi_round_point(TSPoint p) {
    TSPoint out = {p.row + 3u, p.col + 4u};
    return out;
}

Pair16 ffi_round_pair16(Pair16 p) {
    Pair16 out = {p.a + 100, p.b};
    return out;
}

int64_t ffi_check_pair16(Pair16 p) {
    return p.a + (p.b == &FAKE_TREE ? 1 : -1000);
}

Mixed12 ffi_round_mixed12(Mixed12 m) {
    Mixed12 out = {m.a + 10, m.b + 20u};
    return out;
}

AlignPad ffi_round_alignpad(AlignPad x) {
    AlignPad out = {(uint8_t)(x.tag + 1u), x.val * 2};
    return out;
}

Hfa2F ffi_round_hfa2f(Hfa2F v) {
    Hfa2F out = {v.x + 1.5f, v.y + 2.5f};
    return out;
}

Hfa3D ffi_round_hfa3d(Hfa3D v) {
    Hfa3D out = {v.x + 1.0, v.y + 2.0, v.z + 3.0};
    return out;
}

Hfa4D ffi_round_hfa4d(Hfa4D v) {
    Hfa4D out = {v.a + 1.0, v.b + 2.0, v.c + 3.0, v.d + 4.0};
    return out;
}

Hfa5D ffi_round_hfa5d(Hfa5D v) {
    Hfa5D out = {v.a + 1.0, v.b + 2.0, v.c + 3.0, v.d + 4.0, v.e + 5.0};
    return out;
}

MixedIF ffi_round_mixedif(MixedIF v) {
    MixedIF out = {v.a + 5, v.b + 0.5f};
    return out;
}

MixedID ffi_round_mixedid(MixedID v) {
    MixedID out = {v.a + 9, v.b + 1.25};
    return out;
}

MixedFD ffi_round_mixedfd(MixedFD v) {
    MixedFD out = {v.a + 0.25f, v.b + 2.5};
    return out;
}

int64_t ffi_spill_pair(int64_t a, int64_t b, int64_t c, int64_t d, int64_t e, Pair16 p) {
    return a + b + c + d + e + p.a + (p.b == &FAKE_TREE ? 7 : -9999);
}

TSNode ffi_spill_sret(int64_t a, int64_t b, int64_t c, int64_t d, Pair16 p) {
    TSNode out = {
        (uint32_t)(a + b),
        (uint32_t)(c + d + p.a),
        1u,
        2u,
        &FAKE_CHILD_ID,
        p.b,
    };
    return out;
}

AllScalars ffi_round_all_scalars(AllScalars s) {
    AllScalars out = {
        (int8_t)(s.a + 1),
        (int16_t)(s.b + 2),
        s.c + 3,
        s.d + 4,
        (uint8_t)(s.e + 5u),
        (uint16_t)(s.f + 6u),
        s.g + 7u,
        s.h,
        s.i + 0.5f,
        s.j + 1.5,
        !s.k,
        s.p,
    };
    return out;
}

typedef struct {
    float x;
    float y;
} Vec2F;

typedef struct {
    Vec2F a;
    Vec2F b;
} NestedHfa4F;

typedef struct {
    uint8_t tag;
    int64_t big;
    uint8_t tail;
} PaddedInner;

typedef struct {
    uint16_t hdr;
    PaddedInner inner;
    uint8_t end_b;
} PaddedMid;

typedef struct {
    uint8_t lead;
    PaddedMid mid;
    double score;
    int8_t sign;
} DeepNested;

_Static_assert(sizeof(PaddedInner) == 24, "PaddedInner size");
_Static_assert(offsetof(PaddedInner, big) == 8, "PaddedInner.big offset");
_Static_assert(sizeof(PaddedMid) == 40, "PaddedMid size");
_Static_assert(offsetof(PaddedMid, inner) == 8, "PaddedMid.inner offset");
_Static_assert(sizeof(DeepNested) == 64, "DeepNested size");
_Static_assert(offsetof(DeepNested, mid) == 8, "DeepNested.mid offset");
_Static_assert(offsetof(DeepNested, score) == 48, "DeepNested.score offset");

NestedHfa4F ffi_round_nested_hfa4f(NestedHfa4F v) {
    NestedHfa4F out;
    memset(&out, 0xA5, sizeof(out));
    out.a.x = v.a.x + 0.5f;
    out.a.y = v.a.y + 1.5f;
    out.b.x = v.b.x + 2.5f;
    out.b.y = v.b.y + 3.5f;
    return out;
}

DeepNested ffi_round_deep_nested(DeepNested d) {
    DeepNested out;
    memset(&out, 0xA5, sizeof(out));
    out.lead = (uint8_t)(d.lead + 1u);
    out.mid.hdr = (uint16_t)(d.mid.hdr + 2u);
    out.mid.inner.tag = (uint8_t)(d.mid.inner.tag + 3u);
    out.mid.inner.big = d.mid.inner.big - 100;
    out.mid.inner.tail = (uint8_t)(d.mid.inner.tail + 4u);
    out.mid.end_b = (uint8_t)(d.mid.end_b + 5u);
    out.score = d.score + 0.25;
    out.sign = (int8_t)(d.sign - 1);
    d.mid.inner.big = 0;
    return out;
}

int64_t ffi_check_all_scalars_extremes(AllScalars s) {
    int64_t bad = 0;
    if (s.a != -127) bad |= 1 << 0;
    if (s.b != -32767) bad |= 1 << 1;
    if (s.c != -2147483647) bad |= 1 << 2;
    if (s.d != -9000000000000LL) bad |= 1 << 3;
    if (s.e != 254u) bad |= 1 << 4;
    if (s.f != 65534u) bad |= 1 << 5;
    if (s.g != 4294967294u) bad |= 1 << 6;
    if (s.i != -42.25f) bad |= 1 << 7;
    if (s.j != -1024.75) bad |= 1 << 8;
    if (!s.k) bad |= 1 << 9;
    if (s.p != &FAKE_TREE) bad |= 1 << 10;
    return bad;
}

bool ffi_fill_deep_pair(DeepNested *arr, int64_t count) {
    if (!arr || count < 2) return false;
    memset(arr, 0x5A, (size_t)count * sizeof(DeepNested));
    arr[0].lead = 11u;
    arr[0].mid.hdr = 60000u;
    arr[0].mid.inner.tag = 200u;
    arr[0].mid.inner.big = -5000000000LL;
    arr[0].mid.inner.tail = 250u;
    arr[0].mid.end_b = 77u;
    arr[0].score = -12.5;
    arr[0].sign = -120;
    arr[1].lead = 22u;
    arr[1].mid.hdr = 65535u;
    arr[1].mid.inner.tag = 255u;
    arr[1].mid.inner.big = 7000000000LL;
    arr[1].mid.inner.tail = 1u;
    arr[1].mid.end_b = 88u;
    arr[1].score = 99.75;
    arr[1].sign = 127;
    return true;
}

// [FFI-CHECKED-MEMORY] A C cursor fills an out-parameter with borrowed captures.
typedef struct { TSNode node; uint32_t index; } Capture;
typedef struct { uint32_t id; uint16_t pattern, count; const Capture *captures; } Match;

bool ffi_next_match(Match *match, uint32_t *offset, int32_t *kind) {
    static const Capture captures[] = {
        {{10u, 20u, 30u, 40u, &FAKE_ROOT_ID, &FAKE_TREE}, 7u},
        {{10u, 42u, 30u, 40u, &FAKE_ROOT_ID, &FAKE_TREE}, 8u}
    };
    if (!match || !offset || !kind) return false;
    *match = (Match){UINT32_MAX, UINT16_MAX, 2, captures};
    *offset = 4000000000u;
    *kind = -5;
    return true;
}
