/* Real C11 struct-by-value FFI test fixture ([FFI-STRUCT-VALUE], #795).
 * Compiled by `osprey-cli/tests/ffi_struct_abi.rs` with the platform's C
 * compiler and linked into Osprey programs to verify exact ABI compatibility
 * across Apple ARM64, Linux x86-64 System V, Windows x64, and Linux ARM64. */

#include <stdbool.h>
#include <stdint.h>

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
