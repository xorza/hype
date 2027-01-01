// main.set
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S8;
struct A36;
struct S38;
struct S40;
struct S54;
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
struct S54 {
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
    S38 v44;
    S54 v57;
    S38 v97;
    constant S8* v15 = &v11;
    A36 v37 = A36{{uint(f4), uint(f5), uint(f6), uint(f7), uint(f8), uint(f9), uint(f10), uint(f11), uint(f12), uint(f13), uint(f14), uint(f15)}};
    S38 v39 = S38{uint(f0), int(f1), as_type<float>(f2), (f3 != 0u), v37};
    S40 v41 = S40{v39};
    S38 v42 = v41.m0;
    v44 = v42;
    thread bool* v47 = &v44.m3;
    bool v48 = *v47;
    if (v48) {
        thread uint* v52 = &v44.m0;
        uint v53 = *v52;
        S54 v55 = S54{0u, v53};
        v57 = v55;
        while (true) {
            thread uint* v62 = &v57.m0;
            uint v63 = *v62;
            thread uint* v65 = &v57.m1;
            uint v66 = *v65;
            bool v67 = v63 < v66;
            if (!v67) {
                break;
            }
            thread uint* v69 = &v57.m0;
            uint v70 = *v69;
            thread uint* v71 = &v57.m0;
            uint v72 = *v71;
            uint v73 = v72 + 1u;
            *v71 = v73;
            constant S7* v75 = &v15->m0;
            constant ulong* v77 = &v75->m0;
            ulong v78 = *v77;
            device uint* v82 = reinterpret_cast<device uint*>(v78);
            device uint* v84 = &v82[v70];
            thread A36* v87 = &v44.m4;
            thread uint* v88 = &v87->at[1u];
            uint v89 = *v88;
            *v84 = v89;
        }
    }
    constant S7* v90 = &v15->m0;
    constant ulong* v92 = &v90->m0;
    ulong v93 = *v92;
    device uint* v94 = reinterpret_cast<device uint*>(v93);
    device uint* v95 = &v94[20u];
    S38 v96 = v44;
    v97 = v96;
    thread int* v99 = &v97.m1;
    int v100 = *v99;
    bool v102 = v100 < 0;
    thread float* v105 = &v97.m2;
    float v106 = *v105;
    bool v108 = v106 > 1.0f;
    bool v109 = v102 && v108;
    uint v113;
    if (v109) {
        v113 = 1u;
    } else {
        v113 = 0u;
    }
    *v95 = v113;
    return;
}
