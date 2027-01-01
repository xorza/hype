// main.set
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S8;
struct A36;
struct S38;
struct S40;
struct S57;
struct S7 {
    ulong m0;
};
struct S8 {
    S7 m0;
};
struct A36 {
    uint at[12];
};
struct S38 {
    uint m0;
    int m1;
    float m2;
    bool m3;
    A36 m4;
};
struct S40 {
    S38 m0;
};
struct S57 {
    uint m0;
    uint m1;
};
constant uint f0 [[function_constant(0)]];
constant uint f1 [[function_constant(1)]];
constant uint f2 [[function_constant(2)]];
constant uint f3 [[function_constant(3)]];
constant uint f4 [[function_constant(4)]];
constant uint f5 [[function_constant(5)]];
constant uint f6 [[function_constant(6)]];
constant uint f7 [[function_constant(7)]];
constant uint f8 [[function_constant(8)]];
constant uint f9 [[function_constant(9)]];
constant uint f10 [[function_constant(10)]];
constant uint f11 [[function_constant(11)]];
constant uint f12 [[function_constant(12)]];
constant uint f13 [[function_constant(13)]];
constant uint f14 [[function_constant(14)]];
constant uint f15 [[function_constant(15)]];
kernel void main0(
    constant S8& v11 [[buffer(0)]]
) {
    S40 v43;
    S38 v47;
    S57 v60;
    S38 v100;
    constant S8* v15 = &v11;
    A36 v37 = A36{{uint(f4), uint(f5), uint(f6), uint(f7), uint(f8), uint(f9), uint(f10), uint(f11), uint(f12), uint(f13), uint(f14), uint(f15)}};
    S38 v39 = S38{uint(f0), int(f1), as_type<float>(f2), (f3 != 0u), v37};
    S40 v41 = S40{v39};
    v43 = v41;
    thread S38* v45 = &v43.m0;
    S38 v46 = *v45;
    v47 = v46;
    thread bool* v50 = &v47.m3;
    bool v51 = *v50;
    if (v51) {
        thread uint* v55 = &v47.m0;
        uint v56 = *v55;
        S57 v58 = S57{0u, v56};
        v60 = v58;
        while (true) {
            thread uint* v65 = &v60.m0;
            uint v66 = *v65;
            thread uint* v68 = &v60.m1;
            uint v69 = *v68;
            bool v70 = v66 < v69;
            if (!v70) {
                break;
            }
            thread uint* v72 = &v60.m0;
            uint v73 = *v72;
            thread uint* v74 = &v60.m0;
            uint v75 = *v74;
            uint v76 = v75 + 1u;
            *v74 = v76;
            constant S7* v78 = &v15->m0;
            constant ulong* v80 = &v78->m0;
            ulong v81 = *v80;
            device uint* v85 = reinterpret_cast<device uint*>(v81);
            device uint* v87 = &v85[v73];
            thread A36* v90 = &v47.m4;
            thread uint* v91 = &v90->at[1u];
            uint v92 = *v91;
            *v87 = v92;
        }
    }
    constant S7* v93 = &v15->m0;
    constant ulong* v95 = &v93->m0;
    ulong v96 = *v95;
    device uint* v97 = reinterpret_cast<device uint*>(v96);
    device uint* v98 = &v97[20u];
    S38 v99 = v47;
    v100 = v99;
    thread int* v102 = &v100.m1;
    int v103 = *v102;
    bool v105 = v103 < 0;
    thread float* v108 = &v100.m2;
    float v109 = *v108;
    bool v111 = v109 > 1.0f;
    bool v112 = v105 && v111;
    uint v116;
    if (v112) {
        v116 = 1u;
    } else {
        v116 = 0u;
    }
    *v98 = v116;
    return;
}
