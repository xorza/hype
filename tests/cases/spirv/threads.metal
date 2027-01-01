// main.change
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S8;
struct S16;
struct A18;
struct S29;
struct S30;
struct S7 {
    ulong m0;
};
struct S8 {
    S7 m0;
};
struct S16 {
    uint m0;
};
struct A18 {
    S16 at[2];
};
struct S29 {
    int m0;
};
struct S30 {
    S16 m0;
    S29 m1;
};
static_assert(sizeof(S30) == 8, "it lies as the program has it");
kernel void main0(
    constant S8& v11 [[buffer(0)]]
) {
    threadgroup A18 v20;
    constant S8* v15 = &v11;
    constant S7* v22 = &v15->m0;
    constant ulong* v25 = &v22->m0;
    ulong v26 = *v25;
    device S30* v34 = reinterpret_cast<device S30*>(v26);
    device S30* v36 = &v34[1u];
    threadgroup S16* v38 = &v20.at[1u];
    threadgroup uint* v40 = &v38->m0;
    device S16* v42 = &v36->m0;
    device uint* v44 = &v42->m0;
    uint v45 = atomic_load_explicit((device atomic_uint*)v44, memory_order_relaxed);
    atomic_store_explicit((threadgroup atomic_uint*)v40, v45, memory_order_relaxed);
    device S29* v47 = &v36->m1;
    device int* v50 = &v47->m0;
    int v51 = atomic_fetch_min_explicit((device atomic_int*)v50, -5, memory_order_relaxed);
    threadgroup S16* v52 = &v20.at[0u];
    device S16* v53 = &v36->m0;
    device uint* v54 = &v53->m0;
    uint v57 = [](auto at, auto expected, auto wanted) { atomic_compare_exchange_weak_explicit(at, &expected, wanted, memory_order_relaxed, memory_order_relaxed); return expected; }((device atomic_uint*)v54, 3u, 4u);
    threadgroup uint* v58 = &v52->m0;
    uint v59 = atomic_fetch_min_explicit((threadgroup atomic_uint*)v58, v57, memory_order_relaxed);
    return;
}
// main.ask
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S8;
struct S21;
struct S31;
struct S7 {
    ulong m0;
};
struct S8 {
    S7 m0;
};
struct S21 {
    uint m0;
    uint m1;
};
struct S31 {
    float m0;
    uint m1;
    int m2;
    uint m3;
    float m4;
    uint m5;
};
static_assert(sizeof(S31) == 24, "it lies as the program has it");
kernel void main0(
    constant S8& v11 [[buffer(0)]],
    uint v17 [[threads_per_simdgroup]],
    uint v19 [[thread_index_in_simdgroup]]
) {
    constant S8* v15 = &v11;
    uint v18 = v17;
    uint v20 = v19;
    S21 v22 = S21{v18, v20};
    constant S7* v24 = &v15->m0;
    uint v25 = v22.m1;
    constant ulong* v27 = &v24->m0;
    ulong v28 = *v27;
    device S31* v35 = reinterpret_cast<device S31*>(v28);
    device S31* v37 = &v35[v25];
    float v40 = simd_sum(0.5f);
    uint v41 = v22.m1;
    uint v42 = simd_prefix_exclusive_sum(v41);
    int v44 = simd_max(-1);
    uint v45 = v22.m1;
    bool v47 = v45 == 3u;
    bool v48 = simd_any(v47);
    uint v53;
    if (v48) {
        v53 = 1u;
    } else {
        v53 = 0u;
    }
    float v55 = simd_broadcast_first(2.5f);
    uint v56 = v22.m1;
    uint v57 = v22.m0;
    uint v58 = v57 - 1u;
    uint v59 = simd_shuffle(v56, v58);
    S31 v61 = S31{v40, v42, v44, v53, v55, v59};
    S31 v62 = v61;
    *v37 = v62;
    return;
}
