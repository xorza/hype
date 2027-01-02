// main.run
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S9;
struct S45;
struct S49;
struct S7 {
    ulong m0;
};
struct S9 {
    S7 m0;
    uint m1;
};
struct S45 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S49 {
    float m0;
    float m1;
};
kernel void main0(
    constant S9& v12 [[buffer(0)]]
) {
    S45 v52;
    S49 v54;
    constant S9* v15 = &v12;
    constant S7* v17 = &v15->m0;
    S7 v19 = *v17;
    S7 v20 = v19;
    ulong v21 = v20.m0;
    device float* v26 = reinterpret_cast<device float*>(v21);
    device float* v28 = &v26[0u];
    float v29 = *v28;
    ulong v31 = v20.m0;
    device float* v32 = reinterpret_cast<device float*>(v31);
    device float* v33 = &v32[1u];
    float v34 = *v33;
    ulong v36 = v20.m0;
    device float* v37 = reinterpret_cast<device float*>(v36);
    device float* v38 = &v37[2u];
    float v39 = *v38;
    ulong v41 = v20.m0;
    device float* v42 = reinterpret_cast<device float*>(v41);
    device float* v43 = &v42[3u];
    float v44 = *v43;
    S45 v46 = S45{v29, v34, v39, v44};
    S49 v50 = S49{1.0f, 2.0f};
    v52 = v46;
    v54 = v50;
    thread float* v56 = &v52.m0;
    thread float* v57 = &v54.m0;
    float v58 = *v57;
    float v59 = *v56;
    float v60 = v59 + v58;
    *v56 = v60;
    thread float* v61 = &v54.m0;
    S45 v62 = v52;
    float v63 = v62.m0;
    float v64 = v62.m2;
    float v65 = v63 + v64;
    float v67 = v65 * 0.5f;
    *v61 = v67;
    thread float* v68 = &v52.m1;
    thread float* v69 = &v54.m1;
    float v70 = *v69;
    float v71 = *v68;
    float v72 = v71 + v70;
    *v68 = v72;
    thread float* v73 = &v54.m1;
    S45 v74 = v52;
    float v75 = v74.m1;
    float v76 = v74.m3;
    float v77 = v75 + v76;
    float v78 = v77 * 0.5f;
    *v73 = v78;
    S49 v79 = v54;
    constant uint* v81 = &v15->m1;
    uint v82 = *v81;
    ulong v83 = v20.m0;
    device float* v84 = reinterpret_cast<device float*>(v83);
    device float* v85 = &v84[v82];
    float v86 = v79.m0;
    *v85 = v86;
    constant uint* v87 = &v15->m1;
    uint v88 = *v87;
    uint v89 = v88 + 1u;
    ulong v90 = v20.m0;
    device float* v91 = reinterpret_cast<device float*>(v90);
    device float* v92 = &v91[v89];
    float v93 = v79.m1;
    *v92 = v93;
    return;
}
