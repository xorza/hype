// main.unsigned
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S10;
struct S16;
struct S10 {
    device uint* m0;
    device float* m1;
    device S16* m2;
    uint m3;
};
struct S16 {
    ulong m0;
    uchar m1;
    char m2;
    ushort m3;
    half m4;
    ushort m5;
};
static_assert(sizeof(S16) == 16, "it lies as the program has it");
kernel void main0(
    constant S10& v26 [[buffer(0)]]
) {
    constant S10* v29 = &v26;
    constant uint* v32 = &v29->m3;
    uint v33 = *v32;
    device uint* constant* v35 = &v29->m0;
    device uint* v36 = *v35;
    device uint* v38 = &v36[0u];
    uint v40 = v33 + 1u;
    uint v42 = v40 * 2u;
    uint v43 = v33 / 3u;
    uint v44 = v42 - v43;
    uint v46 = v33 % 5u;
    uint v47 = v44 + v46;
    *v38 = v47;
    device uint* constant* v48 = &v29->m0;
    device uint* v49 = *v48;
    device uint* v50 = &v49[1u];
    uint v51 = v33 << 3u;
    uint v52 = v33 >> 1u;
    uint v53 = v51 | v52;
    uint v55 = v33 & 7u;
    uint v56 = v53 ^ v55;
    *v50 = v56;
    device uint* constant* v57 = &v29->m0;
    device uint* v58 = *v57;
    device uint* v59 = &v58[2u];
    uint v60 = uint(~v33);
    *v59 = v60;
    device uint* constant* v61 = &v29->m0;
    device uint* v62 = *v61;
    device uint* v63 = &v62[3u];
    uint v64 = 31u - clz(v33);
    uint v66 = 31u - v64;
    uint v67 = v33 == 0u ? 4294967295u : ctz(v33);
    uint v69 = min(v67, 32u);
    uint v70 = v66 + v69;
    uint v71 = popcount(v33);
    uint v72 = v70 + v71;
    *v63 = v72;
    device uint* constant* v73 = &v29->m0;
    device uint* v75 = *v73;
    device uint* v76 = &v75[4u];
    device uint* constant* v77 = &v29->m0;
    device uint* v78 = *v77;
    device uint* v79 = &v78[5u];
    uint v80 = atomic_fetch_add_explicit((device atomic_uint*)v79, v33, memory_order_relaxed);
    *v76 = v80;
    return;
}
// main.signed
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S10;
struct S16;
struct S10 {
    device uint* m0;
    device float* m1;
    device S16* m2;
    uint m3;
};
struct S16 {
    ulong m0;
    uchar m1;
    char m2;
    ushort m3;
    half m4;
    ushort m5;
};
static_assert(sizeof(S16) == 16, "it lies as the program has it");
kernel void main0(
    constant S10& v26 [[buffer(0)]]
) {
    constant S10* v29 = &v26;
    constant uint* v32 = &v29->m3;
    uint v33 = *v32;
    int v35 = as_type<int>(v33);
    device uint* constant* v37 = &v29->m0;
    device uint* v38 = *v37;
    device uint* v40 = &v38[0u];
    int v41 = int(0u - uint(v35));
    int v43 = v41 / 2;
    int v45 = v35 % 4;
    int v46 = int(uint(v43) + uint(v45));
    int v48 = v35 >> 1;
    int v49 = int(uint(v46) - uint(v48));
    uint v50 = as_type<uint>(v49);
    *v40 = v50;
    bool v53 = v35 < 0;
    bool v55 = v35 >= -5;
    bool v56 = v53 && v55;
    bool v58 = v35 == 7;
    bool v59 = v56 || v58;
    if (v59) {
        device uint* constant* v62 = &v29->m0;
        device uint* v64 = *v62;
        device uint* v65 = &v64[1u];
        *v65 = 1u;
    }
    return;
}
// main.widths
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S10;
struct S16;
struct S10 {
    device uint* m0;
    device float* m1;
    device S16* m2;
    uint m3;
};
struct S16 {
    ulong m0;
    uchar m1;
    char m2;
    ushort m3;
    half m4;
    ushort m5;
};
static_assert(sizeof(S16) == 16, "it lies as the program has it");
kernel void main0(
    constant S10& v26 [[buffer(0)]]
) {
    constant S10* v29 = &v26;
    device S16* constant* v32 = &v29->m2;
    device S16* v33 = *v32;
    device S16* v35 = &v33[0u];
    S16 v37 = *v35;
    S16 v38 = v37;
    ulong v39 = v38.m0;
    uchar v40 = v38.m1;
    char v41 = v38.m2;
    ushort v42 = v38.m3;
    half v43 = v38.m4;
    device uint* constant* v45 = &v29->m0;
    device uint* v46 = *v45;
    device uint* v48 = &v46[0u];
    uint v49 = uint(v40);
    uint v50 = uint(v42);
    uint v51 = v49 + v50;
    ulong v53 = v39 >> ulong(32ul);
    uint v54 = uint(v53);
    uint v55 = v51 + v54;
    *v48 = v55;
    device uint* constant* v56 = &v29->m0;
    device uint* v58 = *v56;
    device uint* v59 = &v58[1u];
    uint v61 = uint(ushort(65280));
    uint v62 = v61 == 0u ? 4294967295u : ctz(v61);
    uint v64 = min(v62, 16u);
    uint v65 = uint(v42);
    uint v66 = 31u - clz(v65);
    uint v68 = 15u - v66;
    uint v69 = v64 + v68;
    ulong v72 = ulong(1ul) << ulong(40ul);
    uint v73 = uint(v72);
    ulong v75 = v72 >> 32u;
    uint v76 = uint(v75);
    uint v77 = 31u - clz(v76);
    uint v79 = 31u - v77;
    uint v80 = 31u - clz(v73);
    uint v81 = 31u - v80;
    uint v83 = v81 + 32u;
    bool v84 = v79 == 32u;
    uint v85 = v84 ? v83 : v79;
    uint v86 = v69 + v85;
    *v59 = v86;
    device uint* constant* v87 = &v29->m0;
    device uint* v88 = *v87;
    device uint* v89 = &v88[2u];
    long v91 = long(v41);
    long v93 = long(ulong(v91) * ulong(long(1000000000000ul)));
    long v95 = v93 >> long(32ul);
    int v97 = int(v95);
    uint v98 = as_type<uint>(v97);
    *v89 = v98;
    device float* constant* v100 = &v29->m1;
    device float* v101 = *v100;
    device float* v103 = &v101[0u];
    float v104 = float(v43);
    float v106 = v104 * 4.0f;
    *v103 = v106;
    return;
}
// main.floats
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S10;
struct S16;
struct S10 {
    device uint* m0;
    device float* m1;
    device S16* m2;
    uint m3;
};
struct S16 {
    ulong m0;
    uchar m1;
    char m2;
    ushort m3;
    half m4;
    ushort m5;
};
static_assert(sizeof(S16) == 16, "it lies as the program has it");
kernel void main0(
    constant S10& v26 [[buffer(0)]]
) {
    constant S10* v29 = &v26;
    device float* constant* v32 = &v29->m1;
    device float* v33 = *v32;
    device float* v35 = &v33[0u];
    float v36 = *v35;
    device float* constant* v37 = &v29->m1;
    device float* v38 = *v37;
    device float* v39 = &v38[1u];
    float v40 = -(v36);
    float v42 = v40 / 2.0f;
    float v43 = v36 * v36;
    float v44 = sqrt(v43);
    float v45 = v42 + v44;
    float v47 = v45 - 3.0f;
    *v39 = v47;
    bool v50 = v36 > 1.0f;
    bool v51 = v36 != 2.0f;
    bool v52 = v50 && v51;
    bool v54 = v36 <= 0.5f;
    bool v55 = !(v54);
    bool v56 = v52 || v55;
    if (v56) {
        device float* constant* v59 = &v29->m1;
        device float* v61 = *v59;
        device float* v62 = &v61[2u];
        constant uint* v65 = &v29->m3;
        uint v66 = *v65;
        float v67 = float(v66);
        *v62 = v67;
    }
    device uint* constant* v69 = &v29->m0;
    device uint* v70 = *v69;
    device uint* v72 = &v70[0u];
    float v75 = 5.5f * 10.0f;
    uint v76 = uint(v75);
    *v72 = v76;
    return;
}
// main.kinds
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S10;
struct S16;
struct S10 {
    device uint* m0;
    device float* m1;
    device S16* m2;
    uint m3;
};
struct S16 {
    ulong m0;
    uchar m1;
    char m2;
    ushort m3;
    half m4;
    ushort m5;
};
static_assert(sizeof(S16) == 16, "it lies as the program has it");
kernel void main0(
    constant S10& v26 [[buffer(0)]]
) {
    constant S10* v29 = &v26;
    constant uint* v32 = &v29->m3;
    uint v33 = *v32;
    device uint* constant* v35 = &v29->m0;
    device uint* v36 = *v35;
    device uint* v38 = &v36[0u];
    uint v40 = min(v33, 5u);
    int v42 = as_type<int>(v33);
    int v44 = min(v42, -5);
    uint v45 = as_type<uint>(v44);
    uint v46 = v40 + v45;
    *v38 = v46;
    device float* constant* v49 = &v29->m1;
    device float* v50 = *v49;
    device float* v52 = &v50[0u];
    device float* constant* v53 = &v29->m1;
    device float* v54 = *v53;
    device float* v55 = &v54[1u];
    float v56 = *v55;
    float v58 = min(v56, 0.5f);
    *v52 = v58;
    device uint* constant* v59 = &v29->m0;
    device uint* v60 = *v59;
    device uint* v61 = &v60[1u];
    device uint* constant* v62 = &v29->m0;
    device uint* v64 = *v62;
    device uint* v65 = &v64[2u];
    uint v66 = atomic_fetch_add_explicit((device atomic_uint*)v65, v33, memory_order_relaxed);
    *v61 = v66;
    return;
}
// main.exact
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S7 {
    device float* m0;
};
kernel void main0(
    constant S7& v13 [[buffer(0)]]
) {
    constant S7* v17 = &v13;
    device float* constant* v19 = &v17->m0;
    device float* v20 = *v19;
    device float* v22 = &v20[0u];
    device float* constant* v23 = &v17->m0;
    device float* v25 = *v23;
    device float* v26 = &v25[1u];
    float v27 = *v26;
    device float* constant* v28 = &v17->m0;
    device float* v30 = *v28;
    device float* v31 = &v30[2u];
    float v32 = *v31;
    uint v34 = max(3u, 1u);
    bool v36;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v36 = v27 < v32;
    }
    float v49;
    if (v36) {
        float v40;
        {
            #pragma METAL fp math_mode(safe)
            #pragma METAL fp contract(off)
            v40 = -(v27);
        }
        float v41;
        {
            #pragma METAL fp math_mode(safe)
            #pragma METAL fp contract(off)
            v41 = v40 / v32;
        }
        float v42 = v27 * v32;
        float v43 = v42 + v27;
        float v44;
        {
            #pragma METAL fp math_mode(safe)
            #pragma METAL fp contract(off)
            v44 = max(v27, v32);
        }
        float v45;
        {
            #pragma METAL fp math_mode(safe)
            #pragma METAL fp contract(off)
            v45 = v43 * v44;
        }
        float v46;
        {
            #pragma METAL fp math_mode(safe)
            #pragma METAL fp contract(off)
            v46 = v41 + v45;
        }
        v49 = v46;
    } else {
        float v47 = float(v34);
        float v48;
        {
            #pragma METAL fp math_mode(safe)
            #pragma METAL fp contract(off)
            v48 = v27 - v47;
        }
        v49 = v48;
    }
    device float* constant* v50 = &v17->m0;
    device float* v51 = *v50;
    device float* v52 = &v51[3u];
    float v53 = *v52;
    float v55 = v53 * 2.0f;
    float v56 = v55 + v53;
    float v57 = v49 + v56;
    *v22 = v57;
    return;
}
