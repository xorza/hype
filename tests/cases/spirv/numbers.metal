// main.unsigned
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S11;
struct S7 {
    ulong m0;
};
struct S11 {
    S7 m0;
    S7 m1;
    S7 m2;
    uint m3;
};
kernel void main0(
    constant S11& v14 [[buffer(0)]]
) {
    constant S11* v17 = &v14;
    constant uint* v20 = &v17->m3;
    uint v21 = *v20;
    constant S7* v23 = &v17->m0;
    constant ulong* v25 = &v23->m0;
    ulong v26 = *v25;
    device uint* v30 = reinterpret_cast<device uint*>(v26);
    device uint* v32 = &v30[0u];
    uint v34 = v21 + 1u;
    uint v36 = v34 * 2u;
    uint v37 = v21 / 3u;
    uint v38 = v36 - v37;
    uint v40 = v21 % 5u;
    uint v41 = v38 + v40;
    *v32 = v41;
    constant S7* v42 = &v17->m0;
    constant ulong* v43 = &v42->m0;
    ulong v44 = *v43;
    device uint* v45 = reinterpret_cast<device uint*>(v44);
    device uint* v46 = &v45[1u];
    uint v47 = v21 << 3u;
    uint v48 = v21 >> 1u;
    uint v49 = v47 | v48;
    uint v51 = v21 & 7u;
    uint v52 = v49 ^ v51;
    *v46 = v52;
    constant S7* v53 = &v17->m0;
    constant ulong* v54 = &v53->m0;
    ulong v55 = *v54;
    device uint* v56 = reinterpret_cast<device uint*>(v55);
    device uint* v57 = &v56[2u];
    uint v58 = uint(~v21);
    *v57 = v58;
    constant S7* v59 = &v17->m0;
    constant ulong* v60 = &v59->m0;
    ulong v61 = *v60;
    device uint* v62 = reinterpret_cast<device uint*>(v61);
    device uint* v63 = &v62[3u];
    uint v64 = 31u - clz(v21);
    uint v66 = 31u - v64;
    uint v67 = v21 == 0u ? 4294967295u : ctz(v21);
    uint v69 = min(v67, 32u);
    uint v70 = v66 + v69;
    uint v71 = popcount(v21);
    uint v72 = v70 + v71;
    *v63 = v72;
    constant S7* v73 = &v17->m0;
    constant ulong* v75 = &v73->m0;
    ulong v76 = *v75;
    device uint* v77 = reinterpret_cast<device uint*>(v76);
    device uint* v78 = &v77[4u];
    constant S7* v79 = &v17->m0;
    constant ulong* v80 = &v79->m0;
    ulong v81 = *v80;
    device uint* v82 = reinterpret_cast<device uint*>(v81);
    device uint* v83 = &v82[5u];
    uint v84 = atomic_fetch_add_explicit((device atomic_uint*)v83, v21, memory_order_relaxed);
    *v78 = v84;
    return;
}
// main.signed
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S11;
struct S7 {
    ulong m0;
};
struct S11 {
    S7 m0;
    S7 m1;
    S7 m2;
    uint m3;
};
kernel void main0(
    constant S11& v14 [[buffer(0)]]
) {
    constant S11* v17 = &v14;
    constant uint* v20 = &v17->m3;
    uint v21 = *v20;
    int v23 = as_type<int>(v21);
    constant S7* v25 = &v17->m0;
    constant ulong* v27 = &v25->m0;
    ulong v28 = *v27;
    device uint* v32 = reinterpret_cast<device uint*>(v28);
    device uint* v34 = &v32[0u];
    int v35 = int(0u - uint(v23));
    int v37 = v35 / 2;
    int v39 = v23 % 4;
    int v40 = int(uint(v37) + uint(v39));
    int v42 = v23 >> 1;
    int v43 = int(uint(v40) - uint(v42));
    uint v44 = as_type<uint>(v43);
    *v34 = v44;
    bool v47 = v23 < 0;
    bool v49 = v23 >= -5;
    bool v50 = v47 && v49;
    bool v52 = v23 == 7;
    bool v53 = v50 || v52;
    if (v53) {
        constant S7* v56 = &v17->m0;
        constant ulong* v58 = &v56->m0;
        ulong v59 = *v58;
        device uint* v60 = reinterpret_cast<device uint*>(v59);
        device uint* v61 = &v60[1u];
        *v61 = 1u;
    }
    return;
}
// main.widths
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S11;
struct S28;
struct S7 {
    ulong m0;
};
struct S11 {
    S7 m0;
    S7 m1;
    S7 m2;
    uint m3;
};
struct S28 {
    ulong m0;
    uchar m1;
    char m2;
    ushort m3;
    half m4;
    ushort m5;
};
static_assert(sizeof(S28) == 16, "it lies as the program has it");
kernel void main0(
    constant S11& v14 [[buffer(0)]]
) {
    constant S11* v17 = &v14;
    constant S7* v20 = &v17->m2;
    constant ulong* v22 = &v20->m0;
    ulong v23 = *v22;
    device S28* v32 = reinterpret_cast<device S28*>(v23);
    device S28* v34 = &v32[0u];
    S28 v36 = *v34;
    S28 v37 = v36;
    ulong v38 = v37.m0;
    uchar v39 = v37.m1;
    char v40 = v37.m2;
    ushort v41 = v37.m3;
    half v42 = v37.m4;
    constant S7* v44 = &v17->m0;
    constant ulong* v45 = &v44->m0;
    ulong v46 = *v45;
    device uint* v50 = reinterpret_cast<device uint*>(v46);
    device uint* v52 = &v50[0u];
    uint v53 = uint(v39);
    uint v54 = uint(v41);
    uint v55 = v53 + v54;
    ulong v57 = v38 >> ulong(32ul);
    uint v58 = uint(v57);
    uint v59 = v55 + v58;
    *v52 = v59;
    constant S7* v60 = &v17->m0;
    constant ulong* v62 = &v60->m0;
    ulong v63 = *v62;
    device uint* v64 = reinterpret_cast<device uint*>(v63);
    device uint* v65 = &v64[1u];
    uint v67 = uint(ushort(65280));
    uint v68 = v67 == 0u ? 4294967295u : ctz(v67);
    uint v70 = min(v68, 16u);
    uint v71 = uint(v41);
    uint v72 = 31u - clz(v71);
    uint v74 = 15u - v72;
    uint v75 = v70 + v74;
    ulong v78 = ulong(1ul) << ulong(40ul);
    uint v79 = uint(v78);
    ulong v81 = v78 >> 32u;
    uint v82 = uint(v81);
    uint v83 = 31u - clz(v82);
    uint v85 = 31u - v83;
    uint v86 = 31u - clz(v79);
    uint v87 = 31u - v86;
    uint v89 = v87 + 32u;
    bool v90 = v85 == 32u;
    uint v91 = v90 ? v89 : v85;
    uint v92 = v75 + v91;
    *v65 = v92;
    constant S7* v93 = &v17->m0;
    constant ulong* v94 = &v93->m0;
    ulong v95 = *v94;
    device uint* v96 = reinterpret_cast<device uint*>(v95);
    device uint* v97 = &v96[2u];
    long v99 = long(v40);
    long v101 = long(ulong(v99) * ulong(long(1000000000000ul)));
    long v103 = v101 >> long(32ul);
    int v105 = int(v103);
    uint v106 = as_type<uint>(v105);
    *v97 = v106;
    constant S7* v108 = &v17->m1;
    constant ulong* v109 = &v108->m0;
    ulong v110 = *v109;
    device float* v115 = reinterpret_cast<device float*>(v110);
    device float* v117 = &v115[0u];
    float v118 = float(v42);
    float v120 = v118 * 4.0f;
    *v117 = v120;
    return;
}
// main.floats
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S11;
struct S7 {
    ulong m0;
};
struct S11 {
    S7 m0;
    S7 m1;
    S7 m2;
    uint m3;
};
kernel void main0(
    constant S11& v14 [[buffer(0)]]
) {
    constant S11* v17 = &v14;
    constant S7* v20 = &v17->m1;
    constant ulong* v22 = &v20->m0;
    ulong v23 = *v22;
    device float* v28 = reinterpret_cast<device float*>(v23);
    device float* v30 = &v28[0u];
    float v31 = *v30;
    constant S7* v32 = &v17->m1;
    constant ulong* v33 = &v32->m0;
    ulong v34 = *v33;
    device float* v35 = reinterpret_cast<device float*>(v34);
    device float* v36 = &v35[1u];
    float v37 = -(v31);
    float v39 = v37 / 2.0f;
    float v40 = v31 * v31;
    float v41 = sqrt(v40);
    float v42 = v39 + v41;
    float v44 = v42 - 3.0f;
    *v36 = v44;
    bool v47 = v31 > 1.0f;
    bool v48 = v31 != 2.0f;
    bool v49 = v47 && v48;
    bool v51 = v31 <= 0.5f;
    bool v52 = !(v51);
    bool v53 = v49 || v52;
    if (v53) {
        constant S7* v56 = &v17->m1;
        constant ulong* v58 = &v56->m0;
        ulong v59 = *v58;
        device float* v60 = reinterpret_cast<device float*>(v59);
        device float* v61 = &v60[2u];
        constant uint* v64 = &v17->m3;
        uint v65 = *v64;
        float v66 = float(v65);
        *v61 = v66;
    }
    constant S7* v68 = &v17->m0;
    constant ulong* v69 = &v68->m0;
    ulong v70 = *v69;
    device uint* v74 = reinterpret_cast<device uint*>(v70);
    device uint* v76 = &v74[0u];
    float v79 = 5.5f * 10.0f;
    uint v80 = uint(v79);
    *v76 = v80;
    return;
}
// main.kinds
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S11;
struct S7 {
    ulong m0;
};
struct S11 {
    S7 m0;
    S7 m1;
    S7 m2;
    uint m3;
};
kernel void main0(
    constant S11& v14 [[buffer(0)]]
) {
    constant S11* v17 = &v14;
    constant uint* v20 = &v17->m3;
    uint v21 = *v20;
    constant S7* v23 = &v17->m0;
    constant ulong* v25 = &v23->m0;
    ulong v26 = *v25;
    device uint* v30 = reinterpret_cast<device uint*>(v26);
    device uint* v32 = &v30[0u];
    uint v34 = min(v21, 5u);
    int v36 = as_type<int>(v21);
    int v38 = min(v36, -5);
    uint v39 = as_type<uint>(v38);
    uint v40 = v34 + v39;
    *v32 = v40;
    constant S7* v43 = &v17->m1;
    constant ulong* v44 = &v43->m0;
    ulong v45 = *v44;
    device float* v50 = reinterpret_cast<device float*>(v45);
    device float* v52 = &v50[0u];
    constant S7* v53 = &v17->m1;
    constant ulong* v54 = &v53->m0;
    ulong v55 = *v54;
    device float* v56 = reinterpret_cast<device float*>(v55);
    device float* v57 = &v56[1u];
    float v58 = *v57;
    float v60 = min(v58, 0.5f);
    *v52 = v60;
    constant S7* v61 = &v17->m0;
    constant ulong* v62 = &v61->m0;
    ulong v63 = *v62;
    device uint* v64 = reinterpret_cast<device uint*>(v63);
    device uint* v65 = &v64[1u];
    constant S7* v66 = &v17->m0;
    constant ulong* v68 = &v66->m0;
    ulong v69 = *v68;
    device uint* v70 = reinterpret_cast<device uint*>(v69);
    device uint* v71 = &v70[2u];
    uint v72 = atomic_fetch_add_explicit((device atomic_uint*)v71, v21, memory_order_relaxed);
    *v65 = v72;
    return;
}
// main.exact
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S8;
struct S7 {
    ulong m0;
};
struct S8 {
    S7 m0;
};
kernel void main0(
    constant S8& v11 [[buffer(0)]]
) {
    constant S8* v15 = &v11;
    constant S7* v17 = &v15->m0;
    constant ulong* v19 = &v17->m0;
    ulong v20 = *v19;
    device float* v25 = reinterpret_cast<device float*>(v20);
    device float* v27 = &v25[0u];
    constant S7* v28 = &v15->m0;
    constant ulong* v30 = &v28->m0;
    ulong v31 = *v30;
    device float* v32 = reinterpret_cast<device float*>(v31);
    device float* v33 = &v32[1u];
    float v34 = *v33;
    constant S7* v35 = &v15->m0;
    constant ulong* v37 = &v35->m0;
    ulong v38 = *v37;
    device float* v39 = reinterpret_cast<device float*>(v38);
    device float* v40 = &v39[2u];
    float v41 = *v40;
    uint v43 = max(3u, 1u);
    bool v45;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v45 = v34 < v41;
    }
    float v58;
    if (v45) {
        float v49;
        {
            #pragma METAL fp math_mode(safe)
            #pragma METAL fp contract(off)
            v49 = -(v34);
        }
        float v50;
        {
            #pragma METAL fp math_mode(safe)
            #pragma METAL fp contract(off)
            v50 = v49 / v41;
        }
        float v51 = v34 * v41;
        float v52 = v51 + v34;
        float v53;
        {
            #pragma METAL fp math_mode(safe)
            #pragma METAL fp contract(off)
            v53 = max(v34, v41);
        }
        float v54;
        {
            #pragma METAL fp math_mode(safe)
            #pragma METAL fp contract(off)
            v54 = v52 * v53;
        }
        float v55;
        {
            #pragma METAL fp math_mode(safe)
            #pragma METAL fp contract(off)
            v55 = v50 + v54;
        }
        v58 = v55;
    } else {
        float v56 = float(v43);
        float v57;
        {
            #pragma METAL fp math_mode(safe)
            #pragma METAL fp contract(off)
            v57 = v34 - v56;
        }
        v58 = v57;
    }
    constant S7* v59 = &v15->m0;
    constant ulong* v60 = &v59->m0;
    ulong v61 = *v60;
    device float* v62 = reinterpret_cast<device float*>(v61);
    device float* v63 = &v62[3u];
    float v64 = *v63;
    float v66 = v64 * 2.0f;
    float v67 = v66 + v64;
    float v68 = v58 + v67;
    *v27 = v68;
    return;
}
