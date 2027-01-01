// main.change
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S9;
struct S11;
struct S12;
struct A23;
struct S7 {
    device S12* m0;
};
struct S9 {
    uint m0;
};
struct S11 {
    int m0;
};
struct S12 {
    S9 m0;
    S11 m1;
};
struct A23 {
    S9 at[2];
};
static_assert(sizeof(S12) == 8, "it lies as the program has it");
kernel void main0(
    constant S7& v17 [[buffer(0)]]
) {
    threadgroup A23 v25;
    constant S7* v20 = &v17;
    device S12* constant* v27 = &v20->m0;
    device S12* v29 = *v27;
    device S12* v31 = &v29[1u];
    threadgroup S9* v33 = &v25.at[1u];
    threadgroup uint* v35 = &v33->m0;
    device S9* v37 = &v31->m0;
    device uint* v39 = &v37->m0;
    uint v40 = atomic_load_explicit((device atomic_uint*)v39, memory_order_relaxed);
    atomic_store_explicit((threadgroup atomic_uint*)v35, v40, memory_order_relaxed);
    device S11* v42 = &v31->m1;
    device int* v45 = &v42->m0;
    int v46 = atomic_fetch_min_explicit((device atomic_int*)v45, -5, memory_order_relaxed);
    threadgroup S9* v47 = &v25.at[0u];
    device S9* v48 = &v31->m0;
    device uint* v49 = &v48->m0;
    uint v52 = [](auto at, auto expected, auto wanted) { atomic_compare_exchange_weak_explicit(at, &expected, wanted, memory_order_relaxed, memory_order_relaxed); return expected; }((device atomic_uint*)v49, 3u, 4u);
    threadgroup uint* v53 = &v47->m0;
    uint v54 = atomic_fetch_min_explicit((threadgroup atomic_uint*)v53, v52, memory_order_relaxed);
    return;
}
// main.ask
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S11;
struct S26;
struct S7 {
    device S11* m0;
};
struct S11 {
    float m0;
    uint m1;
    int m2;
    uint m3;
    float m4;
    uint m5;
};
struct S26 {
    uint m0;
    uint m1;
};
static_assert(sizeof(S11) == 24, "it lies as the program has it");
kernel void main0(
    constant S7& v16 [[buffer(0)]],
    uint v22 [[threads_per_simdgroup]],
    uint v24 [[thread_index_in_simdgroup]]
) {
    constant S7* v19 = &v16;
    uint v23 = v22;
    uint v25 = v24;
    S26 v27 = S26{v23, v25};
    device S11* constant* v29 = &v19->m0;
    uint v30 = v27.m1;
    device S11* v31 = *v29;
    device S11* v33 = &v31[v30];
    float v36 = simd_sum(0.5f);
    uint v37 = v27.m1;
    uint v38 = simd_prefix_exclusive_sum(v37);
    int v40 = simd_max(-1);
    uint v41 = v27.m1;
    bool v43 = v41 == 3u;
    bool v44 = simd_any(v43);
    uint v49;
    if (v44) {
        v49 = 1u;
    } else {
        v49 = 0u;
    }
    float v51 = simd_broadcast_first(2.5f);
    uint v52 = v27.m1;
    uint v53 = v27.m0;
    uint v54 = v53 - 1u;
    uint v55 = simd_shuffle(v52, v54);
    S11 v57 = S11{v36, v38, v40, v49, v51, v55};
    S11 v58 = v57;
    *v33 = v58;
    return;
}
