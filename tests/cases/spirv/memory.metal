// main.addresses
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S12;
struct S15;
struct A20;
struct S21;
struct S85;
struct S12 {
    device uint* m0;
    const device S21* m1;
    device S21* m2;
    device S15* m3;
    device S12* m4;
    uint m5;
    uint m6;
};
struct S15 {
    uint m0;
    uint m1;
    device S15* m2;
};
struct A20 {
    float at[3];
};
struct S21 {
    A20 m0;
    float m1;
};
struct S85 {
    uint m0;
    uint m1;
};
static_assert(sizeof(S12) == 48, "it lies as the program has it");
static_assert(sizeof(S15) == 16, "it lies as the program has it");
static_assert(sizeof(S21) == 16, "it lies as the program has it");
static_assert(sizeof(S21) == 16, "it lies as the program has it");
kernel void main0(
    constant S12& v30 [[buffer(0)]]
) {
    S21 v49;
    device S15* v84;
    S85 v89;
    constant S12* v33 = &v30;
    const device S21* constant* v36 = &v33->m1;
    constant uint* v39 = &v33->m5;
    uint v40 = *v39;
    const device S21* v41 = *v36;
    const device S21* v43 = &v41[v40];
    S21 v46 = *v43;
    S21 v47 = v46;
    v49 = v47;
    device S21* constant* v52 = &v33->m2;
    device S21* v53 = *v52;
    device S21* v54 = &v53[0u];
    S21 v55 = v49;
    S21 v56 = v55;
    *v54 = v56;
    device S21* constant* v57 = &v33->m2;
    device S21* v58 = *v57;
    device S21* v59 = &v58[1u];
    device A20* v61 = &v59->m0;
    device float* v63 = &v61->at[2u];
    thread float* v65 = &v49.m1;
    float v66 = *v65;
    *v63 = v66;
    device uint* constant* v68 = &v33->m0;
    device uint* v69 = *v68;
    device uint* v71 = &v69[0u];
    device S12* constant* v74 = &v33->m4;
    device S12* v75 = *v74;
    device S12* v77 = &v75[0u];
    device uint* v78 = &v77->m5;
    uint v79 = *v78;
    *v71 = v79;
    device S15* constant* v81 = &v33->m3;
    device S15* v82 = *v81;
    v84 = v82;
    S85 v86 = S85{0u, 3u};
    v89 = v86;
    while (true) {
        thread uint* v95 = &v89.m0;
        uint v96 = *v95;
        thread uint* v97 = &v89.m1;
        uint v98 = *v97;
        bool v99 = v96 < v98;
        if (!v99) {
            break;
        }
        thread uint* v101 = &v89.m0;
        uint v102 = *v101;
        thread uint* v103 = &v89.m0;
        uint v104 = *v103;
        uint v105 = v104 + 1u;
        *v103 = v105;
        device uint* constant* v106 = &v33->m0;
        device uint* v107 = *v106;
        device uint* v108 = &v107[1u];
        device S15* v109 = v84;
        device S15* v111 = &v109[0u];
        device uint* v112 = &v111->m0;
        uint v113 = *v112;
        uint v114 = *v108;
        uint v115 = v114 + v113;
        *v108 = v115;
        device S15* v116 = v84;
        device S15* v117 = &v116[0u];
        device S15* device* v119 = &v117->m2;
        device S15* v120 = *v119;
        v84 = v120;
    }
    constant uint* v121 = &v33->m5;
    uint v122 = *v121;
    bool v123 = v122 > 2u;
    device uint* v135;
    if (v123) {
        device uint* constant* v127 = &v33->m0;
        device uint* v128 = *v127;
        v135 = v128;
    } else {
        device S12* constant* v129 = &v33->m4;
        device S12* v130 = *v129;
        device S12* v131 = &v130[0u];
        device uint* device* v133 = &v131->m0;
        device uint* v134 = *v133;
        v135 = v134;
    }
    device uint* v136 = &v135[2u];
    *v136 = 1u;
    return;
}
// main.group
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S12;
struct S15;
struct A20;
struct S21;
struct A54;
struct S58;
struct A61;
struct A67;
struct S12 {
    device uint* m0;
    const device S21* m1;
    device S21* m2;
    device S15* m3;
    device S12* m4;
    uint m5;
    uint m6;
};
struct S15 {
    uint m0;
    uint m1;
    device S15* m2;
};
struct A20 {
    float at[3];
};
struct S21 {
    A20 m0;
    float m1;
};
struct A54 {
    uint at[3];
};
struct S58 {
    A54 m0;
    A54 m1;
    A54 m2;
    uint m3;
};
struct A61 {
    uint at[64];
};
struct A67 {
    S21 at[2];
};
static_assert(sizeof(S12) == 48, "it lies as the program has it");
static_assert(sizeof(S15) == 16, "it lies as the program has it");
static_assert(sizeof(S21) == 16, "it lies as the program has it");
static_assert(sizeof(S21) == 16, "it lies as the program has it");
kernel void main0(
    constant S12& v30 [[buffer(0)]],
    uint3 v36 [[thread_position_in_grid]],
    uint3 v41 [[threadgroup_position_in_grid]],
    uint3 v46 [[thread_position_in_threadgroup]],
    uint v52 [[thread_index_in_threadgroup]]
) {
    threadgroup A61 v63;
    threadgroup A67 v69;
    A54 v75;
    A54 v81;
    A54 v92;
    A54 v104;
    constant S12* v33 = &v30;
    uint3 v37 = v36;
    uint v38 = v37[0];
    uint v39 = v37[1];
    uint v40 = v37[2];
    uint3 v42 = v41;
    uint v43 = v42[0];
    uint v44 = v42[1];
    uint v45 = v42[2];
    uint3 v47 = v46;
    uint v48 = v47[0];
    uint v49 = v47[1];
    uint v50 = v47[2];
    uint v53 = v52;
    A54 v55 = A54{{v38, v39, v40}};
    A54 v56 = A54{{v43, v44, v45}};
    A54 v57 = A54{{v48, v49, v50}};
    S58 v59 = S58{v55, v56, v57, v53};
    uint v70 = v59.m3;
    threadgroup uint* v72 = &v63.at[v70];
    A54 v73 = v59.m0;
    v75 = v73;
    thread uint* v77 = &v75.at[0u];
    uint v78 = *v77;
    *v72 = v78;
    threadgroup_barrier(mem_flags::mem_threadgroup);
    A54 v80 = v59.m2;
    v81 = v80;
    thread uint* v82 = &v81.at[2u];
    uint v83 = *v82;
    threadgroup S21* v85 = &v69.at[v83];
    threadgroup float* v88 = &v85->m1;
    device S21* constant* v90 = &v33->m2;
    A54 v91 = v59.m1;
    v92 = v91;
    thread uint* v93 = &v92.at[1u];
    uint v94 = *v93;
    device S21* v95 = *v90;
    device S21* v97 = &v95[v94];
    device float* v99 = &v97->m1;
    float v100 = *v99;
    *v88 = v100;
    device uint* constant* v102 = &v33->m0;
    A54 v103 = v59.m0;
    v104 = v103;
    thread uint* v105 = &v104.at[1u];
    uint v106 = *v105;
    device uint* v107 = *v102;
    device uint* v109 = &v107[v106];
    threadgroup uint* v110 = &v63.at[3u];
    uint v111 = *v110;
    uint v112 = v111 + 1u;
    *v110 = v112;
    threadgroup uint* v113 = &v63.at[3u];
    uint v114 = *v113;
    *v109 = v114;
    return;
}
// main.own
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S12;
struct S15;
struct A20;
struct S21;
struct A47;
struct A68;
struct A69;
struct S12 {
    device uint* m0;
    const device S21* m1;
    device S21* m2;
    device S15* m3;
    device S12* m4;
    uint m5;
    uint m6;
};
struct S15 {
    uint m0;
    uint m1;
    device S15* m2;
};
struct A20 {
    float at[3];
};
struct S21 {
    A20 m0;
    float m1;
};
struct A47 {
    uint at[4];
};
struct alignas(4) A68 {
    short at[3];
};
struct A69 {
    A68 at[2];
};
static_assert(sizeof(S12) == 48, "it lies as the program has it");
static_assert(sizeof(S15) == 16, "it lies as the program has it");
static_assert(sizeof(S21) == 16, "it lies as the program has it");
static_assert(sizeof(S21) == 16, "it lies as the program has it");
constant A69 c78 = {{{{short(1), short(-2), short(3)}}, {{short(4), short(5), short(-6)}}}};
kernel void main0(
    constant S12& v30 [[buffer(0)]]
) {
    uint v40;
    uint v42;
    A47 v50;
    A47 v55;
    constant S12* v33 = &v30;
    constant uint* v36 = &v33->m5;
    uint v37 = *v36;
    v40 = 1u;
    v42 = 2u;
    uint v43 = v40;
    uint v44 = v42;
    v40 = v44;
    v42 = v43;
    uint v45 = v40;
    A47 v48 = A47{{v37, 2u, 3u, v45}};
    v50 = v48;
    uint v51 = v37 % 4u;
    thread uint* v52 = &v50.at[v51];
    uint v53 = v42;
    *v52 = v53;
    A47 v54 = v50;
    v55 = v54;
    device uint* constant* v57 = &v33->m0;
    device uint* v58 = *v57;
    device uint* v60 = &v58[0u];
    uint v61 = v37 % 3u;
    thread uint* v62 = &v55.at[v61];
    uint v63 = *v62;
    *v60 = v63;
    device uint* constant* v64 = &v33->m0;
    device uint* v65 = *v64;
    device uint* v66 = &v65[1u];
    uint v81 = v37 % 2u;
    constant A68* v83 = &c78.at[v81];
    uint v84 = v37 % 3u;
    constant short* v86 = &v83->at[v84];
    short v87 = *v86;
    int v89 = int(v87);
    uint v90 = as_type<uint>(v89);
    *v66 = v90;
    return;
}
// main.turned
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S9;
struct S11;
struct A16;
struct S17;
struct S18;
struct S22;
struct A70;
struct S9 {
    device S22* m0;
    device S18* m1;
    device S11* m2;
};
struct S11 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct A16 {
    float at[4];
};
struct S17 {
    A16 m0;
};
struct S18 {
    S17 m0;
    S17 m1;
};
struct S22 {
    uint m0;
    ushort m1;
};
struct A70 {
    S11 at[2];
};
static_assert(sizeof(S11) == 16, "it lies as the program has it");
static_assert(sizeof(S18) == 32, "it lies as the program has it");
static_assert(sizeof(S22) == 8, "it lies as the program has it");
kernel void main0(
    constant S9& v27 [[buffer(0)]]
) {
    A70 v73;
    constant S9* v30 = &v27;
    device S22* constant* v32 = &v30->m0;
    device S22* v34 = *v32;
    device S22* v36 = &v34[1u];
    device ushort* v38 = &v36->m1;
    device S22* constant* v39 = &v30->m0;
    device S22* v40 = *v39;
    device S22* v41 = &v40[0u];
    device ushort* v42 = &v41->m1;
    ushort v43 = *v42;
    *v38 = v43;
    device S18* constant* v45 = &v30->m1;
    device S18* v46 = *v45;
    device S18* v48 = &v46[0u];
    S18 v52 = *v48;
    S18 v53 = v52;
    S17 v54 = v53.m0;
    A16 v55 = v54.m0;
    float v56 = v55.at[0];
    float v57 = v55.at[1];
    float v58 = v55.at[2];
    float v59 = v55.at[3];
    S17 v60 = v53.m1;
    A16 v61 = v60.m0;
    float v62 = v61.at[0];
    float v63 = v61.at[1];
    float v64 = v61.at[2];
    float v65 = v61.at[3];
    S11 v67 = S11{v56, v57, v58, v59};
    S11 v68 = S11{v62, v63, v64, v65};
    A70 v71 = A70{{v67, v68}};
    v73 = v71;
    device S11* constant* v75 = &v30->m2;
    device S11* v76 = *v75;
    device S11* v78 = &v76[0u];
    thread S11* v80 = &v73.at[1u];
    S11 v81 = *v80;
    S11 v82 = v81;
    *v78 = v82;
    device S18* constant* v83 = &v30->m1;
    device S18* v84 = *v83;
    device S18* v85 = &v84[1u];
    A70 v86 = v73;
    S11 v87 = v86.at[0];
    float v88 = v87.m0;
    float v89 = v87.m1;
    float v90 = v87.m2;
    float v91 = v87.m3;
    S11 v92 = v86.at[1];
    float v93 = v92.m0;
    float v94 = v92.m1;
    float v95 = v92.m2;
    float v96 = v92.m3;
    A16 v97 = A16{{v88, v89, v90, v91}};
    S17 v98 = S17{v97};
    A16 v99 = A16{{v93, v94, v95, v96}};
    S17 v100 = S17{v99};
    S18 v101 = S18{v98, v100};
    S18 v102 = v101;
    *v85 = v102;
    return;
}
// main.constants
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S12;
struct S15;
struct A20;
struct S21;
struct A49;
struct S63;
struct S64;
struct S12 {
    device uint* m0;
    const device S21* m1;
    device S21* m2;
    device S15* m3;
    device S12* m4;
    uint m5;
    uint m6;
};
struct S15 {
    uint m0;
    uint m1;
    device S15* m2;
};
struct A20 {
    float at[3];
};
struct S21 {
    A20 m0;
    float m1;
};
struct A49 {
    uint at[3];
};
struct S63 {
};
struct S64 {
    uint m0;
    A49 m2;
};
static_assert(sizeof(S12) == 48, "it lies as the program has it");
static_assert(sizeof(S15) == 16, "it lies as the program has it");
static_assert(sizeof(S21) == 16, "it lies as the program has it");
static_assert(sizeof(S21) == 16, "it lies as the program has it");
constant A49 c53 = {{7u, 8u, 9u}};
constant S64 c66 = {1u, {{7u, 8u, 9u}}};
kernel void main0(
    constant S12& v30 [[buffer(0)]]
) {
    constant S12* v33 = &v30;
    device uint* constant* v35 = &v33->m0;
    device uint* v36 = *v35;
    device uint* v38 = &v36[0u];
    uint v39 = *v38;
    device uint* constant* v41 = &v33->m0;
    device uint* v42 = *v41;
    device uint* v43 = &v42[1u];
    uint v44 = 1u + 1u;
    *v43 = v44;
    device uint* constant* v45 = &v33->m0;
    device uint* v47 = *v45;
    device uint* v48 = &v47[2u];
    uint v56 = v39 % 3u;
    constant uint* v58 = &c53.at[v56];
    uint v59 = *v58;
    constant uint* v60 = &c53.at[0u];
    uint v61 = *v60;
    uint v62 = v59 + v61;
    constant A49* v69 = &c66.m2;
    constant uint* v70 = &v69->at[1u];
    uint v71 = *v70;
    uint v72 = v62 + v71;
    constant uint* v73 = &c66.m0;
    uint v74 = *v73;
    uint v75 = v72 + v74;
    *v48 = v75;
    return;
}
// main.parts
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S9;
struct A13;
struct S14;
struct A49;
struct S53;
struct S55;
struct A56;
struct S57;
struct A58;
struct P17;
struct P17 {
    device int* at;
};
struct S9 {
    device P17* m0;
    device S14* m1;
    int m2;
};
struct A13 {
    short at[2];
};
struct S14 {
    A13 m0;
};
struct A49 {
    uint at[3];
};
struct S53 {
    A49 m0;
    A49 m1;
    A49 m2;
    uint m3;
};
struct S55 {
};
struct A56 {
    S55 at[3];
};
struct S57 {
    uint m0;
    int m3;
};
struct A58 {
    S57 at[2];
};
static_assert(sizeof(S14) == 4, "it lies as the program has it");
kernel void main0(
    constant S9& v24 [[buffer(0)]],
    uint3 v30 [[thread_position_in_grid]],
    uint3 v35 [[threadgroup_position_in_grid]],
    uint3 v40 [[thread_position_in_threadgroup]],
    uint v46 [[thread_index_in_threadgroup]]
) {
    threadgroup A58 v60;
    S57 v70;
    S14 v102;
    constant S9* v27 = &v24;
    uint3 v31 = v30;
    uint v32 = v31[0];
    uint v33 = v31[1];
    uint v34 = v31[2];
    uint3 v36 = v35;
    uint v37 = v36[0];
    uint v38 = v36[1];
    uint v39 = v36[2];
    uint3 v41 = v40;
    uint v42 = v41[0];
    uint v43 = v41[1];
    uint v44 = v41[2];
    uint v47 = v46;
    A49 v50 = A49{{v32, v33, v34}};
    A49 v51 = A49{{v37, v38, v39}};
    A49 v52 = A49{{v42, v43, v44}};
    S53 v54 = S53{v50, v51, v52, v47};
    constant int* v66 = &v27->m2;
    int v67 = *v66;
    S57 v68 = S57{1u, v67};
    v70 = v68;
    thread uint* v74 = &v70.m0;
    uint v75 = *v74;
    uint v76 = v75 + 1u;
    *v74 = v76;
    thread uint* v79 = &v70.m0;
    uint v80 = *v79;
    uint v81 = v80 % 3u;
    uint v88 = v54.m3;
    threadgroup S57* v90 = &v60.at[v88];
    S57 v91 = v70;
    *v90 = v91;
    device S14* constant* v93 = &v27->m1;
    device S14* v94 = *v93;
    device S14* v96 = &v94[0u];
    S14 v99 = *v96;
    S14 v100 = v99;
    v102 = v100;
    device P17* constant* v104 = &v27->m0;
    thread uint* v105 = &v70.m0;
    uint v106 = *v105;
    device P17* v107 = *v104;
    device int* device* v109 = &v107[v106].at;
    device int* v110 = *v109;
    device int* v112 = &v110[1u];
    thread A13* v114 = &v102.m0;
    thread uint* v115 = &v70.m0;
    uint v116 = *v115;
    uint v117 = v116 % 2u;
    thread short* v119 = &v114->at[v117];
    short v120 = *v119;
    short v122 = short(v120 >> short(3));
    int v123 = int(v122);
    thread A13* v124 = &v102.m0;
    thread short* v125 = &v124->at[1u];
    short v126 = *v125;
    short v127 = short(0u - uint(v126));
    int v128 = int(v127);
    int v129 = int(uint(v123) - uint(v128));
    threadgroup S57* v130 = &v60.at[0u];
    threadgroup int* v132 = &v130->m3;
    int v133 = *v132;
    int v134 = int(uint(v129) + uint(v133));
    *v112 = v134;
    return;
}
// main.numbers
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S9;
struct S13;
struct S38;
struct P6;
struct P6 {
    device uint* at;
};
struct S9 {
    device uint* m0;
    const device S13* m1;
    device P6* m2;
};
struct S13 {
    uint m0;
    uint m1;
    const device S13* m2;
};
struct S38 {
    uint m0;
    uint m1;
};
static_assert(sizeof(S13) == 16, "it lies as the program has it");
kernel void main0(
    constant S9& v20 [[buffer(0)]]
) {
    S13 v34;
    uint v36;
    S38 v42;
    device uint* v83;
    constant S9* v23 = &v20;
    const device S13* constant* v26 = &v23->m1;
    const device S13* v27 = *v26;
    const device S13* v29 = &v27[0u];
    S13 v31 = *v29;
    S13 v32 = v31;
    v34 = v32;
    v36 = 1u;
    S38 v39 = S38{0u, 9u};
    v42 = v39;
    while (true) {
        thread uint* v47 = &v42.m0;
        uint v48 = *v47;
        thread uint* v49 = &v42.m1;
        uint v50 = *v49;
        bool v51 = v48 < v50;
        if (!v51) {
            break;
        }
        thread uint* v53 = &v42.m0;
        uint v54 = *v53;
        thread uint* v55 = &v42.m0;
        uint v56 = *v55;
        uint v57 = v56 + 1u;
        *v55 = v57;
        const device S13* thread* v60 = &v34.m2;
        const device S13* v61 = *v60;
        ulong v63 = reinterpret_cast<ulong>(v61);
        bool v65 = v63 == ulong(0ul);
        if (v65) {
            break;
        }
        const device S13* thread* v68 = &v34.m2;
        const device S13* v69 = *v68;
        const device S13* v70 = &v69[0u];
        S13 v71 = *v70;
        S13 v72 = v71;
        v34 = v72;
        uint v73 = v36;
        uint v74 = v73 + 1u;
        v36 = v74;
    }
    device uint* constant* v76 = &v23->m0;
    device uint* v77 = *v76;
    ulong v78 = reinterpret_cast<ulong>(v77);
    ulong v80 = v78 + ulong(4ul);
    device uint* v81 = reinterpret_cast<device uint*>(v80);
    v83 = v81;
    device uint* v84 = v83;
    ulong v85 = reinterpret_cast<ulong>(v84);
    ulong v86 = v85 + ulong(4ul);
    device uint* v87 = reinterpret_cast<device uint*>(v86);
    v83 = v87;
    device uint* v89 = v83;
    ulong v90 = reinterpret_cast<ulong>(v89);
    ulong v91 = v90 + ulong(8ul);
    device uint* v92 = reinterpret_cast<device uint*>(v91);
    v83 = v92;
    device uint* v93 = v83;
    ulong v94 = reinterpret_cast<ulong>(v93);
    device uint* v95 = v83;
    device uint* v97 = &v95[0u];
    uint v98 = v36;
    uint v99 = uint(v94);
    uint v100 = v98 + v99;
    *v97 = v100;
    device P6* constant* v102 = &v23->m2;
    device P6* v103 = *v102;
    device uint* device* v105 = &v103[0u].at;
    device uint* constant* v106 = &v23->m0;
    device uint* v107 = *v106;
    ulong v108 = reinterpret_cast<ulong>(v107);
    device uint* v109 = reinterpret_cast<device uint*>(v108);
    *v105 = v109;
    device P6* constant* v110 = &v23->m2;
    device P6* v111 = *v110;
    device uint* device* v112 = &v111[1u].at;
    device uint* v113 = reinterpret_cast<device uint*>(ulong(0ul));
    *v112 = v113;
    device P6* constant* v114 = &v23->m2;
    device P6* v115 = *v114;
    device uint* device* v116 = &v115[2u].at;
    device uint* v117 = reinterpret_cast<device uint*>(v94);
    *v116 = v117;
    return;
}
// main.small
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S9;
struct S14;
struct A15;
struct S16;
struct S33;
struct A34;
struct S35;
struct A36;
struct S9 {
    device S16* m0;
    device uint* m1;
    uint m2;
};
struct S14 {
    uchar m0;
    uchar m1;
    uchar m2;
};
struct A15 {
    S14 at[2];
};
struct S16 {
    A15 m0;
    uchar m1;
};
struct alignas(4) S33 {
    uchar m0;
    uchar m1;
    uchar m2;
};
struct alignas(4) A34 {
    S33 at[2];
};
struct alignas(4) S35 {
    A34 m0;
    uchar m1;
};
struct alignas(4) A36 {
    S35 at[2];
};
static_assert(sizeof(S16) == 7, "it lies as the program has it");
S14 copy14_33(S33 from) {
    S14 to;
    to.m0 = from.m0;
    to.m1 = from.m1;
    to.m2 = from.m2;
    return to;
}
A15 copy15_34(A34 from) {
    A15 to;
    for (uint n = 0u; n < 2u; n++) {
        to.at[n] = copy14_33(from.at[n]);
    }
    return to;
}
S16 copy16_35(S35 from) {
    S16 to;
    to.m0 = copy15_34(from.m0);
    to.m1 = from.m1;
    return to;
}
S33 copy33_14(S14 from) {
    S33 to;
    to.m0 = from.m0;
    to.m1 = from.m1;
    to.m2 = from.m2;
    return to;
}
A34 copy34_15(A15 from) {
    A34 to;
    for (uint n = 0u; n < 2u; n++) {
        to.at[n] = copy33_14(from.at[n]);
    }
    return to;
}
S35 copy35_16(S16 from) {
    S35 to;
    to.m0 = copy34_15(from.m0);
    to.m1 = from.m1;
    return to;
}
constant A36 c59 = {{{{{{uchar(1), uchar(2), uchar(3)}, {uchar(4), uchar(5), uchar(6)}}}, uchar(7)}, {{{{uchar(8), uchar(9), uchar(10)}, {uchar(11), uchar(12), uchar(13)}}}, uchar(14)}}};
kernel void main0(
    constant S9& v21 [[buffer(0)]]
) {
    S35 v74;
    constant S9* v24 = &v21;
    device S16* constant* v26 = &v24->m0;
    constant uint* v28 = &v24->m2;
    uint v29 = *v28;
    device S16* v30 = *v26;
    device S16* v32 = &v30[v29];
    constant uint* v62 = &v24->m2;
    uint v63 = *v62;
    uint v64 = v63 % 2u;
    constant S35* v66 = &c59.at[v64];
    S35 v67 = *v66;
    S16 v68 = copy16_35(v67);
    *v32 = v68;
    device S16* constant* v69 = &v24->m0;
    device S16* v70 = *v69;
    device S16* v71 = &v70[0u];
    S16 v72 = *v71;
    S35 v73 = copy35_16(v72);
    v74 = v73;
    thread A34* v76 = &v74.m0;
    constant uint* v77 = &v24->m2;
    uint v78 = *v77;
    uint v79 = v78 % 2u;
    thread S33* v81 = &v76->at[v79];
    thread uchar* v84 = &v81->m1;
    *v84 = uchar(3);
    device S16* constant* v85 = &v24->m0;
    device S16* v86 = *v85;
    device S16* v87 = &v86[1u];
    device A15* v89 = &v87->m0;
    constant uint* v90 = &v24->m2;
    uint v91 = *v90;
    uint v92 = v91 % 2u;
    device S14* v94 = &v89->at[v92];
    thread A34* v95 = &v74.m0;
    thread S33* v96 = &v95->at[0u];
    S33 v97 = *v96;
    S14 v98 = copy14_33(v97);
    *v94 = v98;
    device uint* constant* v100 = &v24->m1;
    device uint* v101 = *v100;
    device uint* v103 = &v101[0u];
    constant uint* v104 = &v24->m2;
    uint v105 = *v104;
    uint v106 = v105 % 2u;
    constant S35* v107 = &c59.at[v106];
    constant A34* v108 = &v107->m0;
    constant uint* v109 = &v24->m2;
    uint v110 = *v109;
    uint v111 = v110 % 2u;
    constant S33* v112 = &v108->at[v111];
    constant uchar* v113 = &v112->m2;
    uchar v114 = *v113;
    uint v115 = uint(v114);
    thread uchar* v116 = &v74.m1;
    uchar v117 = *v116;
    uint v118 = uint(v117);
    uint v119 = v115 + v118;
    *v103 = v119;
    return;
}
