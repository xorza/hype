// main.set
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct A37;
struct S39;
struct S41;
struct S55;
struct S7 {
    device uint* m0;
};
struct A37 {
    uint at[12];
};
struct S39 {
    uint m0;
    int m1;
    float m2;
    bool m3;
    A37 m4;
};
struct S41 {
    S39 m0;
};
struct S55 {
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
    constant S7& v13 [[buffer(0)]]
) {
    S39 v45;
    S55 v58;
    S39 v90;
    constant S7* v16 = &v13;
    A37 v38 = A37{{uint(f4), uint(f5), uint(f6), uint(f7), uint(f8), uint(f9), uint(f10), uint(f11), uint(f12), uint(f13), uint(f14), uint(f15)}};
    S39 v40 = S39{uint(f0), int(f1), as_type<float>(f2), (f3 != 0u), v38};
    S41 v42 = S41{v40};
    S39 v43 = v42.m0;
    v45 = v43;
    thread bool* v48 = &v45.m3;
    bool v49 = *v48;
    if (v49) {
        thread uint* v53 = &v45.m0;
        uint v54 = *v53;
        S55 v56 = S55{0u, v54};
        v58 = v56;
        while (true) {
            thread uint* v63 = &v58.m0;
            uint v64 = *v63;
            thread uint* v66 = &v58.m1;
            uint v67 = *v66;
            bool v68 = v64 < v67;
            if (!v68) {
                break;
            }
            thread uint* v70 = &v58.m0;
            uint v71 = *v70;
            thread uint* v72 = &v58.m0;
            uint v73 = *v72;
            uint v74 = v73 + 1u;
            *v72 = v74;
            device uint* constant* v76 = &v16->m0;
            device uint* v77 = *v76;
            device uint* v79 = &v77[v71];
            thread A37* v82 = &v45.m4;
            thread uint* v83 = &v82->at[1u];
            uint v84 = *v83;
            *v79 = v84;
        }
    }
    device uint* constant* v85 = &v16->m0;
    device uint* v87 = *v85;
    device uint* v88 = &v87[20u];
    S39 v89 = v45;
    v90 = v89;
    thread int* v92 = &v90.m1;
    int v93 = *v92;
    bool v95 = v93 < 0;
    thread float* v98 = &v90.m2;
    float v99 = *v98;
    bool v101 = v99 > 1.0f;
    bool v102 = v95 && v101;
    uint v106;
    if (v102) {
        v106 = 1u;
    } else {
        v106 = 0u;
    }
    *v88 = v106;
    return;
}
