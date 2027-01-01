// main.addresses
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S13;
struct A32;
struct S33;
struct S100;
struct S128;
struct S7 {
    ulong m0;
};
struct S13 {
    S7 m0;
    S7 m1;
    S7 m2;
    S7 m3;
    S7 m4;
    uint m5;
    uint m6;
};
struct A32 {
    float at[3];
};
struct S33 {
    A32 m0;
    float m1;
};
struct S100 {
    uint m0;
    uint m1;
};
struct S128 {
    uint m0;
    uint m1;
    S7 m2;
};
static_assert(sizeof(S33) == 16, "it lies as the program has it");
static_assert(sizeof(S33) == 16, "it lies as the program has it");
static_assert(sizeof(S13) == 48, "it lies as the program has it");
static_assert(sizeof(S128) == 16, "it lies as the program has it");
kernel void main0(
    constant S13& v16 [[buffer(0)]]
) {
    S33 v45;
    S7 v99;
    S100 v104;
    constant S13* v19 = &v16;
    constant S7* v22 = &v19->m1;
    constant uint* v25 = &v19->m5;
    uint v26 = *v25;
    constant ulong* v28 = &v22->m0;
    ulong v29 = *v28;
    const device S33* v37 = reinterpret_cast<const device S33*>(v29);
    const device S33* v39 = &v37[v26];
    S33 v42 = *v39;
    S33 v43 = v42;
    v45 = v43;
    constant S7* v48 = &v19->m2;
    constant ulong* v49 = &v48->m0;
    ulong v50 = *v49;
    device S33* v54 = reinterpret_cast<device S33*>(v50);
    device S33* v55 = &v54[0u];
    S33 v56 = v45;
    S33 v57 = v56;
    *v55 = v57;
    constant S7* v58 = &v19->m2;
    constant ulong* v59 = &v58->m0;
    ulong v60 = *v59;
    device S33* v61 = reinterpret_cast<device S33*>(v60);
    device S33* v62 = &v61[1u];
    device A32* v64 = &v62->m0;
    device float* v66 = &v64->at[2u];
    thread float* v68 = &v45.m1;
    float v69 = *v68;
    *v66 = v69;
    constant S7* v71 = &v19->m0;
    constant ulong* v72 = &v71->m0;
    ulong v73 = *v72;
    device uint* v77 = reinterpret_cast<device uint*>(v73);
    device uint* v79 = &v77[0u];
    constant S7* v82 = &v19->m4;
    constant ulong* v83 = &v82->m0;
    ulong v84 = *v83;
    device S13* v88 = reinterpret_cast<device S13*>(v84);
    device S13* v90 = &v88[0u];
    device uint* v91 = &v90->m5;
    uint v92 = *v91;
    *v79 = v92;
    constant S7* v94 = &v19->m3;
    S7 v96 = *v94;
    S7 v97 = v96;
    v99 = v97;
    S100 v101 = S100{0u, 3u};
    v104 = v101;
    while (true) {
        thread uint* v110 = &v104.m0;
        uint v111 = *v110;
        thread uint* v112 = &v104.m1;
        uint v113 = *v112;
        bool v114 = v111 < v113;
        if (!v114) {
            break;
        }
        thread uint* v116 = &v104.m0;
        uint v117 = *v116;
        thread uint* v118 = &v104.m0;
        uint v119 = *v118;
        uint v120 = v119 + 1u;
        *v118 = v120;
        constant S7* v121 = &v19->m0;
        constant ulong* v122 = &v121->m0;
        ulong v123 = *v122;
        device uint* v124 = reinterpret_cast<device uint*>(v123);
        device uint* v125 = &v124[1u];
        S7 v126 = v99;
        ulong v127 = v126.m0;
        device S128* v132 = reinterpret_cast<device S128*>(v127);
        device S128* v134 = &v132[0u];
        device uint* v135 = &v134->m0;
        uint v136 = *v135;
        uint v137 = *v125;
        uint v138 = v137 + v136;
        *v125 = v138;
        S7 v139 = v99;
        ulong v140 = v139.m0;
        device S128* v141 = reinterpret_cast<device S128*>(v140);
        device S128* v142 = &v141[0u];
        device S7* v144 = &v142->m2;
        S7 v145 = *v144;
        S7 v146 = v145;
        v99 = v146;
    }
    constant uint* v147 = &v19->m5;
    uint v148 = *v147;
    bool v149 = v148 > 2u;
    S7 v165;
    if (v149) {
        constant S7* v153 = &v19->m0;
        S7 v154 = *v153;
        S7 v155 = v154;
        v165 = v155;
    } else {
        constant S7* v156 = &v19->m4;
        constant ulong* v157 = &v156->m0;
        ulong v158 = *v157;
        device S13* v159 = reinterpret_cast<device S13*>(v158);
        device S13* v160 = &v159[0u];
        device S7* v162 = &v160->m0;
        S7 v163 = *v162;
        S7 v164 = v163;
        v165 = v164;
    }
    ulong v166 = v165.m0;
    device uint* v167 = reinterpret_cast<device uint*>(v166);
    device uint* v168 = &v167[2u];
    *v168 = 1u;
    return;
}
// main.group
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S13;
struct A41;
struct S45;
struct A50;
struct A54;
struct S55;
struct A57;
struct S7 {
    ulong m0;
};
struct S13 {
    S7 m0;
    S7 m1;
    S7 m2;
    S7 m3;
    S7 m4;
    uint m5;
    uint m6;
};
struct A41 {
    uint at[3];
};
struct S45 {
    A41 m0;
    A41 m1;
    A41 m2;
    uint m3;
};
struct A50 {
    uint at[64];
};
struct A54 {
    float at[3];
};
struct S55 {
    A54 m0;
    float m1;
};
struct A57 {
    S55 at[2];
};
static_assert(sizeof(S55) == 16, "it lies as the program has it");
kernel void main0(
    constant S13& v16 [[buffer(0)]],
    uint3 v22 [[thread_position_in_grid]],
    uint3 v27 [[threadgroup_position_in_grid]],
    uint3 v32 [[thread_position_in_threadgroup]],
    uint v38 [[thread_index_in_threadgroup]]
) {
    threadgroup A50 v52;
    threadgroup A57 v59;
    S45 v48;
    constant S13* v19 = &v16;
    uint3 v23 = v22;
    uint v24 = v23[0];
    uint v25 = v23[1];
    uint v26 = v23[2];
    uint3 v28 = v27;
    uint v29 = v28[0];
    uint v30 = v28[1];
    uint v31 = v28[2];
    uint3 v33 = v32;
    uint v34 = v33[0];
    uint v35 = v33[1];
    uint v36 = v33[2];
    uint v39 = v38;
    A41 v42 = A41{{v24, v25, v26}};
    A41 v43 = A41{{v29, v30, v31}};
    A41 v44 = A41{{v34, v35, v36}};
    S45 v46 = S45{v42, v43, v44, v39};
    v48 = v46;
    thread uint* v61 = &v48.m3;
    uint v62 = *v61;
    threadgroup uint* v64 = &v52.at[v62];
    thread A41* v66 = &v48.m0;
    thread uint* v67 = &v66->at[0u];
    uint v68 = *v67;
    *v64 = v68;
    threadgroup_barrier(mem_flags::mem_threadgroup);
    thread A41* v70 = &v48.m2;
    thread uint* v71 = &v70->at[2u];
    uint v72 = *v71;
    threadgroup S55* v74 = &v59.at[v72];
    threadgroup float* v77 = &v74->m1;
    constant S7* v79 = &v19->m2;
    thread A41* v80 = &v48.m1;
    thread uint* v81 = &v80->at[1u];
    uint v82 = *v81;
    constant ulong* v84 = &v79->m0;
    ulong v85 = *v84;
    device S55* v91 = reinterpret_cast<device S55*>(v85);
    device S55* v93 = &v91[v82];
    device float* v95 = &v93->m1;
    float v96 = *v95;
    *v77 = v96;
    constant S7* v98 = &v19->m0;
    thread A41* v99 = &v48.m0;
    thread uint* v100 = &v99->at[1u];
    uint v101 = *v100;
    constant ulong* v102 = &v98->m0;
    ulong v103 = *v102;
    device uint* v107 = reinterpret_cast<device uint*>(v103);
    device uint* v109 = &v107[v101];
    threadgroup uint* v110 = &v52.at[3u];
    uint v111 = *v110;
    uint v112 = v111 + 1u;
    *v110 = v112;
    threadgroup uint* v113 = &v52.at[3u];
    uint v114 = *v113;
    *v109 = v114;
    return;
}
// main.own
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S13;
struct A34;
struct A63;
struct A64;
struct S7 {
    ulong m0;
};
struct S13 {
    S7 m0;
    S7 m1;
    S7 m2;
    S7 m3;
    S7 m4;
    uint m5;
    uint m6;
};
struct A34 {
    uint at[4];
};
struct alignas(4) A63 {
    short at[3];
};
struct A64 {
    A63 at[2];
};
constant A64 c73 = {{{{short(1), short(-2), short(3)}}, {{short(4), short(5), short(-6)}}}};
kernel void main0(
    constant S13& v16 [[buffer(0)]]
) {
    uint v26;
    uint v28;
    A34 v37;
    A34 v42;
    constant S13* v19 = &v16;
    constant uint* v22 = &v19->m5;
    uint v23 = *v22;
    v26 = 1u;
    v28 = 2u;
    uint v29 = v26;
    uint v30 = v28;
    v26 = v30;
    v28 = v29;
    uint v32 = v26;
    A34 v35 = A34{{v23, 2u, 3u, v32}};
    v37 = v35;
    uint v38 = v23 % 4u;
    thread uint* v39 = &v37.at[v38];
    uint v40 = v28;
    *v39 = v40;
    A34 v41 = v37;
    v42 = v41;
    constant S7* v44 = &v19->m0;
    constant ulong* v46 = &v44->m0;
    ulong v47 = *v46;
    device uint* v51 = reinterpret_cast<device uint*>(v47);
    device uint* v53 = &v51[0u];
    uint v54 = v23 % 3u;
    thread uint* v55 = &v42.at[v54];
    uint v56 = *v55;
    *v53 = v56;
    constant S7* v57 = &v19->m0;
    constant ulong* v58 = &v57->m0;
    ulong v59 = *v58;
    device uint* v60 = reinterpret_cast<device uint*>(v59);
    device uint* v61 = &v60[1u];
    uint v76 = v23 % 2u;
    constant A63* v78 = &c73.at[v76];
    uint v79 = v23 % 3u;
    constant short* v81 = &v78->at[v79];
    short v82 = *v81;
    int v84 = int(v82);
    uint v85 = as_type<uint>(v84);
    *v61 = v85;
    return;
}
// main.turned
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S10;
struct S25;
struct A47;
struct S48;
struct S49;
struct S73;
struct A77;
struct S7 {
    ulong m0;
};
struct S10 {
    S7 m0;
    S7 m1;
    S7 m2;
};
struct S25 {
    uint m0;
    ushort m1;
};
struct A47 {
    float at[4];
};
struct S48 {
    A47 m0;
};
struct S49 {
    S48 m0;
    S48 m1;
};
struct S73 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct A77 {
    S73 at[2];
};
static_assert(sizeof(S25) == 8, "it lies as the program has it");
static_assert(sizeof(S49) == 32, "it lies as the program has it");
static_assert(sizeof(S73) == 16, "it lies as the program has it");
kernel void main0(
    constant S10& v13 [[buffer(0)]]
) {
    A77 v80;
    constant S10* v17 = &v13;
    constant S7* v19 = &v17->m0;
    constant ulong* v22 = &v19->m0;
    ulong v23 = *v22;
    device S25* v29 = reinterpret_cast<device S25*>(v23);
    device S25* v31 = &v29[1u];
    device ushort* v33 = &v31->m1;
    constant S7* v34 = &v17->m0;
    constant ulong* v35 = &v34->m0;
    ulong v36 = *v35;
    device S25* v37 = reinterpret_cast<device S25*>(v36);
    device S25* v38 = &v37[0u];
    device ushort* v39 = &v38->m1;
    ushort v40 = *v39;
    *v33 = v40;
    constant S7* v42 = &v17->m1;
    constant ulong* v43 = &v42->m0;
    ulong v44 = *v43;
    device S49* v53 = reinterpret_cast<device S49*>(v44);
    device S49* v55 = &v53[0u];
    S49 v59 = *v55;
    S49 v60 = v59;
    S48 v61 = v60.m0;
    A47 v62 = v61.m0;
    float v63 = v62.at[0];
    float v64 = v62.at[1];
    float v65 = v62.at[2];
    float v66 = v62.at[3];
    S48 v67 = v60.m1;
    A47 v68 = v67.m0;
    float v69 = v68.at[0];
    float v70 = v68.at[1];
    float v71 = v68.at[2];
    float v72 = v68.at[3];
    S73 v74 = S73{v63, v64, v65, v66};
    S73 v75 = S73{v69, v70, v71, v72};
    A77 v78 = A77{{v74, v75}};
    v80 = v78;
    constant S7* v82 = &v17->m2;
    constant ulong* v83 = &v82->m0;
    ulong v84 = *v83;
    device S73* v89 = reinterpret_cast<device S73*>(v84);
    device S73* v91 = &v89[0u];
    thread S73* v93 = &v80.at[1u];
    S73 v94 = *v93;
    S73 v95 = v94;
    *v91 = v95;
    constant S7* v96 = &v17->m1;
    constant ulong* v97 = &v96->m0;
    ulong v98 = *v97;
    device S49* v99 = reinterpret_cast<device S49*>(v98);
    device S49* v100 = &v99[1u];
    A77 v101 = v80;
    S73 v102 = v101.at[0];
    float v103 = v102.m0;
    float v104 = v102.m1;
    float v105 = v102.m2;
    float v106 = v102.m3;
    S73 v107 = v101.at[1];
    float v108 = v107.m0;
    float v109 = v107.m1;
    float v110 = v107.m2;
    float v111 = v107.m3;
    A47 v112 = A47{{v103, v104, v105, v106}};
    S48 v113 = S48{v112};
    A47 v114 = A47{{v108, v109, v110, v111}};
    S48 v115 = S48{v114};
    S49 v116 = S49{v113, v115};
    S49 v117 = v116;
    *v100 = v117;
    return;
}
// main.constants
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S13;
struct A46;
struct S60;
struct S61;
struct S7 {
    ulong m0;
};
struct S13 {
    S7 m0;
    S7 m1;
    S7 m2;
    S7 m3;
    S7 m4;
    uint m5;
    uint m6;
};
struct A46 {
    uint at[3];
};
struct S60 {
};
struct S61 {
    uint m0;
    A46 m2;
};
constant A46 c50 = {{7u, 8u, 9u}};
constant S61 c63 = {1u, {{7u, 8u, 9u}}};
kernel void main0(
    constant S13& v16 [[buffer(0)]]
) {
    constant S13* v19 = &v16;
    constant S7* v21 = &v19->m0;
    constant ulong* v23 = &v21->m0;
    ulong v24 = *v23;
    device uint* v28 = reinterpret_cast<device uint*>(v24);
    device uint* v30 = &v28[0u];
    uint v31 = *v30;
    constant S7* v33 = &v19->m0;
    constant ulong* v34 = &v33->m0;
    ulong v35 = *v34;
    device uint* v36 = reinterpret_cast<device uint*>(v35);
    device uint* v37 = &v36[1u];
    uint v38 = 1u + 1u;
    *v37 = v38;
    constant S7* v39 = &v19->m0;
    constant ulong* v41 = &v39->m0;
    ulong v42 = *v41;
    device uint* v43 = reinterpret_cast<device uint*>(v42);
    device uint* v44 = &v43[2u];
    uint v53 = v31 % 3u;
    constant uint* v55 = &c50.at[v53];
    uint v56 = *v55;
    constant uint* v57 = &c50.at[0u];
    uint v58 = *v57;
    uint v59 = v56 + v58;
    constant A46* v66 = &c63.m2;
    constant uint* v67 = &v66->at[1u];
    uint v68 = *v67;
    uint v69 = v59 + v68;
    constant uint* v70 = &c63.m0;
    uint v71 = *v70;
    uint v72 = v69 + v71;
    *v44 = v72;
    return;
}
// main.parts
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S10;
struct A39;
struct S43;
struct S47;
struct A48;
struct S49;
struct A51;
struct A92;
struct S93;
struct S7 {
    ulong m0;
};
struct S10 {
    S7 m0;
    S7 m1;
    int m2;
};
struct A39 {
    uint at[3];
};
struct S43 {
    A39 m0;
    A39 m1;
    A39 m2;
    uint m3;
};
struct S47 {
};
struct A48 {
    S47 at[3];
};
struct S49 {
    uint m0;
    int m3;
};
struct A51 {
    S49 at[2];
};
struct A92 {
    short at[2];
};
struct S93 {
    A92 m0;
};
static_assert(sizeof(S93) == 4, "it lies as the program has it");
static_assert(sizeof(S7) == 8, "it lies as the program has it");
kernel void main0(
    constant S10& v13 [[buffer(0)]],
    uint3 v20 [[thread_position_in_grid]],
    uint3 v25 [[threadgroup_position_in_grid]],
    uint3 v30 [[thread_position_in_threadgroup]],
    uint v36 [[thread_index_in_threadgroup]]
) {
    threadgroup A51 v53;
    S43 v46;
    S49 v63;
    S93 v105;
    constant S10* v17 = &v13;
    uint3 v21 = v20;
    uint v22 = v21[0];
    uint v23 = v21[1];
    uint v24 = v21[2];
    uint3 v26 = v25;
    uint v27 = v26[0];
    uint v28 = v26[1];
    uint v29 = v26[2];
    uint3 v31 = v30;
    uint v32 = v31[0];
    uint v33 = v31[1];
    uint v34 = v31[2];
    uint v37 = v36;
    A39 v40 = A39{{v22, v23, v24}};
    A39 v41 = A39{{v27, v28, v29}};
    A39 v42 = A39{{v32, v33, v34}};
    S43 v44 = S43{v40, v41, v42, v37};
    v46 = v44;
    constant int* v59 = &v17->m2;
    int v60 = *v59;
    S49 v61 = S49{1u, v60};
    v63 = v61;
    thread uint* v67 = &v63.m0;
    uint v68 = *v67;
    uint v69 = v68 + 1u;
    *v67 = v69;
    thread uint* v72 = &v63.m0;
    uint v73 = *v72;
    uint v74 = v73 % 3u;
    thread uint* v81 = &v46.m3;
    uint v82 = *v81;
    threadgroup S49* v84 = &v53.at[v82];
    S49 v85 = v63;
    *v84 = v85;
    constant S7* v87 = &v17->m1;
    constant ulong* v89 = &v87->m0;
    ulong v90 = *v89;
    device S93* v97 = reinterpret_cast<device S93*>(v90);
    device S93* v99 = &v97[0u];
    S93 v102 = *v99;
    S93 v103 = v102;
    v105 = v103;
    constant S7* v107 = &v17->m0;
    thread uint* v108 = &v63.m0;
    uint v109 = *v108;
    constant ulong* v110 = &v107->m0;
    ulong v111 = *v110;
    device S7* v116 = reinterpret_cast<device S7*>(v111);
    device S7* v118 = &v116[v109];
    S7 v120 = *v118;
    S7 v121 = v120;
    ulong v122 = v121.m0;
    device int* v126 = reinterpret_cast<device int*>(v122);
    device int* v128 = &v126[1u];
    thread A92* v130 = &v105.m0;
    thread uint* v131 = &v63.m0;
    uint v132 = *v131;
    uint v133 = v132 % 2u;
    thread short* v135 = &v130->at[v133];
    short v136 = *v135;
    short v138 = short(v136 >> short(3));
    int v139 = int(v138);
    thread A92* v140 = &v105.m0;
    thread short* v141 = &v140->at[1u];
    short v142 = *v141;
    short v143 = short(0u - uint(v142));
    int v144 = int(v143);
    int v145 = int(uint(v139) - uint(v144));
    threadgroup S49* v146 = &v53.at[0u];
    threadgroup int* v148 = &v146->m3;
    int v149 = *v148;
    int v150 = int(uint(v145) + uint(v149));
    *v128 = v150;
    return;
}
// main.numbers
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S10;
struct S24;
struct S40;
struct S7 {
    ulong m0;
};
struct S10 {
    S7 m0;
    S7 m1;
    S7 m2;
};
struct S24 {
    uint m0;
    uint m1;
    S7 m2;
};
struct S40 {
    uint m0;
    uint m1;
};
static_assert(sizeof(S24) == 16, "it lies as the program has it");
static_assert(sizeof(S7) == 8, "it lies as the program has it");
kernel void main0(
    constant S10& v13 [[buffer(0)]]
) {
    S24 v36;
    uint v38;
    S40 v44;
    S7 v86;
    constant S10* v17 = &v13;
    constant S7* v20 = &v17->m1;
    constant ulong* v22 = &v20->m0;
    ulong v23 = *v22;
    const device S24* v28 = reinterpret_cast<const device S24*>(v23);
    const device S24* v30 = &v28[0u];
    S24 v33 = *v30;
    S24 v34 = v33;
    v36 = v34;
    v38 = 1u;
    S40 v41 = S40{0u, 9u};
    v44 = v41;
    while (true) {
        thread uint* v49 = &v44.m0;
        uint v50 = *v49;
        thread uint* v51 = &v44.m1;
        uint v52 = *v51;
        bool v53 = v50 < v52;
        if (!v53) {
            break;
        }
        thread uint* v55 = &v44.m0;
        uint v56 = *v55;
        thread uint* v57 = &v44.m0;
        uint v58 = *v57;
        uint v59 = v58 + 1u;
        *v57 = v59;
        thread S7* v62 = &v36.m2;
        thread ulong* v64 = &v62->m0;
        ulong v65 = *v64;
        bool v67 = v65 == ulong(0ul);
        if (v67) {
            break;
        }
        thread S7* v70 = &v36.m2;
        S7 v71 = *v70;
        ulong v72 = v71.m0;
        const device S24* v73 = reinterpret_cast<const device S24*>(v72);
        const device S24* v74 = &v73[0u];
        S24 v75 = *v74;
        S24 v76 = v75;
        v36 = v76;
        uint v77 = v38;
        uint v78 = v77 + 1u;
        v38 = v78;
    }
    constant S7* v80 = &v17->m0;
    constant ulong* v81 = &v80->m0;
    ulong v82 = *v81;
    ulong v84 = v82 + ulong(4ul);
    S7 v85 = S7{v84};
    v86 = v85;
    thread ulong* v87 = &v86.m0;
    ulong v88 = *v87;
    ulong v89 = v88 + ulong(4ul);
    *v87 = v89;
    thread ulong* v90 = &v86.m0;
    ulong v92 = *v90;
    ulong v93 = v92 + ulong(8ul);
    *v90 = v93;
    S7 v94 = v86;
    ulong v95 = v94.m0;
    S7 v96 = v86;
    ulong v97 = v96.m0;
    device uint* v101 = reinterpret_cast<device uint*>(v97);
    device uint* v103 = &v101[0u];
    uint v104 = v38;
    uint v105 = uint(v95);
    uint v106 = v104 + v105;
    *v103 = v106;
    constant S7* v108 = &v17->m2;
    constant ulong* v109 = &v108->m0;
    ulong v110 = *v109;
    device S7* v114 = reinterpret_cast<device S7*>(v110);
    device S7* v116 = &v114[0u];
    device ulong* v118 = &v116->m0;
    constant S7* v119 = &v17->m0;
    constant ulong* v120 = &v119->m0;
    ulong v121 = *v120;
    *v118 = v121;
    constant S7* v122 = &v17->m2;
    constant ulong* v123 = &v122->m0;
    ulong v124 = *v123;
    device S7* v125 = reinterpret_cast<device S7*>(v124);
    device S7* v126 = &v125[1u];
    S7 v127 = S7{ulong(0ul)};
    S7 v128 = v127;
    *v126 = v128;
    constant S7* v129 = &v17->m2;
    constant ulong* v130 = &v129->m0;
    ulong v131 = *v130;
    device S7* v132 = reinterpret_cast<device S7*>(v131);
    device S7* v133 = &v132[2u];
    device ulong* v134 = &v133->m0;
    *v134 = v95;
    return;
}
// main.small
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S10;
struct S27;
struct A28;
struct S29;
struct S36;
struct A37;
struct S38;
struct A39;
struct S7 {
    ulong m0;
};
struct S10 {
    S7 m0;
    S7 m1;
    uint m2;
};
struct S27 {
    uchar m0;
    uchar m1;
    uchar m2;
};
struct A28 {
    S27 at[2];
};
struct S29 {
    A28 m0;
    uchar m1;
};
struct alignas(4) S36 {
    uchar m0;
    uchar m1;
    uchar m2;
};
struct alignas(4) A37 {
    S36 at[2];
};
struct alignas(4) S38 {
    A37 m0;
    uchar m1;
};
struct alignas(4) A39 {
    S38 at[2];
};
static_assert(sizeof(S29) == 7, "it lies as the program has it");
S27 copy27_36(S36 from) {
    S27 to;
    to.m0 = from.m0;
    to.m1 = from.m1;
    to.m2 = from.m2;
    return to;
}
A28 copy28_37(A37 from) {
    A28 to;
    for (uint n = 0u; n < 2u; n++) {
        to.at[n] = copy27_36(from.at[n]);
    }
    return to;
}
S29 copy29_38(S38 from) {
    S29 to;
    to.m0 = copy28_37(from.m0);
    to.m1 = from.m1;
    return to;
}
S36 copy36_27(S27 from) {
    S36 to;
    to.m0 = from.m0;
    to.m1 = from.m1;
    to.m2 = from.m2;
    return to;
}
A37 copy37_28(A28 from) {
    A37 to;
    for (uint n = 0u; n < 2u; n++) {
        to.at[n] = copy36_27(from.at[n]);
    }
    return to;
}
S38 copy38_29(S29 from) {
    S38 to;
    to.m0 = copy37_28(from.m0);
    to.m1 = from.m1;
    return to;
}
constant A39 c62 = {{{{{{uchar(1), uchar(2), uchar(3)}, {uchar(4), uchar(5), uchar(6)}}}, uchar(7)}, {{{{uchar(8), uchar(9), uchar(10)}, {uchar(11), uchar(12), uchar(13)}}}, uchar(14)}}};
kernel void main0(
    constant S10& v13 [[buffer(0)]]
) {
    S38 v79;
    constant S10* v16 = &v13;
    constant S7* v18 = &v16->m0;
    constant uint* v21 = &v16->m2;
    uint v22 = *v21;
    constant ulong* v24 = &v18->m0;
    ulong v25 = *v24;
    device S29* v33 = reinterpret_cast<device S29*>(v25);
    device S29* v35 = &v33[v22];
    constant uint* v65 = &v16->m2;
    uint v66 = *v65;
    uint v67 = v66 % 2u;
    constant S38* v69 = &c62.at[v67];
    S38 v70 = *v69;
    S29 v71 = copy29_38(v70);
    *v35 = v71;
    constant S7* v72 = &v16->m0;
    constant ulong* v73 = &v72->m0;
    ulong v74 = *v73;
    device S29* v75 = reinterpret_cast<device S29*>(v74);
    device S29* v76 = &v75[0u];
    S29 v77 = *v76;
    S38 v78 = copy38_29(v77);
    v79 = v78;
    thread A37* v81 = &v79.m0;
    constant uint* v82 = &v16->m2;
    uint v83 = *v82;
    uint v84 = v83 % 2u;
    thread S36* v86 = &v81->at[v84];
    thread uchar* v89 = &v86->m1;
    *v89 = uchar(3);
    constant S7* v90 = &v16->m0;
    constant ulong* v91 = &v90->m0;
    ulong v92 = *v91;
    device S29* v93 = reinterpret_cast<device S29*>(v92);
    device S29* v94 = &v93[1u];
    device A28* v96 = &v94->m0;
    constant uint* v97 = &v16->m2;
    uint v98 = *v97;
    uint v99 = v98 % 2u;
    device S27* v101 = &v96->at[v99];
    thread A37* v102 = &v79.m0;
    thread S36* v103 = &v102->at[0u];
    S36 v104 = *v103;
    S27 v105 = copy27_36(v104);
    *v101 = v105;
    constant S7* v107 = &v16->m1;
    constant ulong* v108 = &v107->m0;
    ulong v109 = *v108;
    device uint* v113 = reinterpret_cast<device uint*>(v109);
    device uint* v115 = &v113[0u];
    constant uint* v116 = &v16->m2;
    uint v117 = *v116;
    uint v118 = v117 % 2u;
    constant S38* v119 = &c62.at[v118];
    constant A37* v120 = &v119->m0;
    constant uint* v121 = &v16->m2;
    uint v122 = *v121;
    uint v123 = v122 % 2u;
    constant S36* v124 = &v120->at[v123];
    constant uchar* v125 = &v124->m2;
    uchar v126 = *v125;
    uint v127 = uint(v126);
    thread uchar* v128 = &v79.m1;
    uchar v129 = *v128;
    uint v130 = uint(v129);
    uint v131 = v127 + v130;
    *v115 = v131;
    return;
}
// main.several
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S13;
struct A42;
struct S67;
struct A84;
struct S7 {
    ulong m0;
};
struct S13 {
    S7 m0;
    S7 m1;
    S7 m2;
    S7 m3;
    S7 m4;
    uint m5;
    uint m6;
};
struct A42 {
    S7 at[2];
};
struct S67 {
    uint m0;
    uint m1;
    S7 m2;
};
struct A84 {
    S67 at[2];
};
static_assert(sizeof(S13) == 48, "it lies as the program has it");
static_assert(sizeof(S67) == 16, "it lies as the program has it");
constant A42 c109 = {{{ulong(0ul)}, {ulong(1099511627776ul)}}};
kernel void main0(
    constant S13& v16 [[buffer(0)]]
) {
    A42 v45;
    A84 v87;
    constant S13* v19 = &v16;
    constant S7* v21 = &v19->m0;
    S7 v23 = *v21;
    S7 v24 = v23;
    constant S7* v27 = &v19->m4;
    constant ulong* v29 = &v27->m0;
    ulong v30 = *v29;
    device S13* v34 = reinterpret_cast<device S13*>(v30);
    device S13* v36 = &v34[0u];
    device S7* v38 = &v36->m0;
    S7 v39 = *v38;
    S7 v40 = v39;
    A42 v43 = A42{{v24, v40}};
    v45 = v43;
    constant uint* v48 = &v19->m5;
    uint v49 = *v48;
    uint v50 = v49 % 2u;
    thread S7* v52 = &v45.at[v50];
    S7 v53 = *v52;
    ulong v54 = v53.m0;
    device uint* v58 = reinterpret_cast<device uint*>(v54);
    device uint* v60 = &v58[0u];
    *v60 = 1u;
    constant S7* v64 = &v19->m3;
    constant ulong* v65 = &v64->m0;
    ulong v66 = *v65;
    device S67* v71 = reinterpret_cast<device S67*>(v66);
    device S67* v73 = &v71[0u];
    S67 v75 = *v73;
    S67 v76 = v75;
    constant S7* v77 = &v19->m3;
    constant ulong* v78 = &v77->m0;
    ulong v79 = *v78;
    device S67* v80 = reinterpret_cast<device S67*>(v79);
    device S67* v81 = &v80[1u];
    S67 v82 = *v81;
    S67 v83 = v82;
    A84 v85 = A84{{v76, v83}};
    v87 = v85;
    constant S7* v88 = &v19->m0;
    constant ulong* v89 = &v88->m0;
    ulong v90 = *v89;
    device uint* v91 = reinterpret_cast<device uint*>(v90);
    device uint* v92 = &v91[1u];
    constant uint* v93 = &v19->m5;
    uint v94 = *v93;
    uint v95 = v94 % 2u;
    thread S67* v97 = &v87.at[v95];
    thread S7* v98 = &v97->m2;
    S7 v99 = *v98;
    ulong v100 = v99.m0;
    device S67* v101 = reinterpret_cast<device S67*>(v100);
    device S67* v102 = &v101[0u];
    device uint* v103 = &v102->m0;
    uint v104 = *v103;
    *v92 = v104;
    constant uint* v111 = &v19->m5;
    uint v112 = *v111;
    uint v113 = v112 % 2u;
    constant S7* v114 = &c109.at[v113];
    constant ulong* v116 = &v114->m0;
    ulong v117 = *v116;
    bool v119 = v117 == ulong(0ul);
    if (v119) {
        constant S7* v122 = &v19->m0;
        constant ulong* v123 = &v122->m0;
        ulong v124 = *v123;
        device uint* v125 = reinterpret_cast<device uint*>(v124);
        device uint* v126 = &v125[2u];
        *v126 = 3u;
    }
    return;
}
