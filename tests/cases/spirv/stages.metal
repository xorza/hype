// main.corner
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S31;
struct S32;
struct S50;
struct S55;
struct S57;
struct S75;
struct A83;
struct S85;
struct S87;
struct S101;
struct S103;
struct S115;
struct S31 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S32 {
    device S31* m0;
    device uint* m1;
    uint m2;
    S31 m3;
};
struct S50 {
    uint m0;
    uint m1;
    uint m2;
};
struct S55 {
    float m0;
    bool m1;
};
struct S57 {
    S55 m0;
};
struct S75 {
    float m0;
    float m1;
};
struct A83 {
    int at[2];
};
struct S85 {
    uint m0;
    A83 m1;
};
struct S87 {
};
struct S101 {
    uint m0;
    uint m1;
    uint m2;
    uint m3;
};
struct S103 {
    S31 m0;
    S75 m1;
    float m2;
    S85 m3;
    S75 m5;
    S75 m6;
    S101 m7;
};
struct S115 {
    S31 m0;
    S103 m1;
};
static_assert(sizeof(S31) == 16, "it lies as the program has it");
constant uint f0 [[function_constant(0)]];
constant uint f1 [[function_constant(1)]];
struct Out {
    float4 v9 [[position]];
    float4 v10 [[user(locn0)]];
    float2 v13 [[user(locn1)]];
    float v15 [[user(locn2)]];
    uint v18 [[user(locn3)]];
    int v21 [[user(locn4)]];
    int v22 [[user(locn5)]];
    float v23 [[user(locn6)]];
    float v24 [[user(locn7)]];
    float2 v25 [[user(locn8)]];
    uint4 v28 [[user(locn9)]];
};
vertex Out main0(
    constant S32& v39 [[buffer(0)]],
    uint v44 [[vertex_id]],
    uint v46 [[instance_id]],
    constant uint& v48 [[buffer(3)]]
) {
    Out out;
    S103 v106;
    constant S32* v42 = &v39;
    uint v45 = v44;
    uint v47 = v46;
    uint v49 = v48;
    S50 v51 = S50{v45, v47, v49};
    S55 v56 = S55{as_type<float>(f0), (f1 != 0u)};
    S57 v58 = S57{v56};
    device S31* constant* v60 = &v42->m0;
    uint v61 = v51.m0;
    device S31* v62 = *v60;
    device S31* v64 = &v62[v61];
    S31 v66 = *v64;
    S31 v67 = v66;
    constant S31* v70 = &v42->m3;
    S31 v71 = *v70;
    S31 v72 = v71;
    float v73 = v67.m0;
    float v74 = v67.m1;
    S75 v76 = S75{v73, v74};
    S55 v77 = v58.m0;
    float v78 = v77.m0;
    uint v79 = v51.m1;
    A83 v84 = A83{{1, -2}};
    S85 v86 = S85{v79, v84};
    float v89 = v67.m2;
    float v90 = v67.m3;
    S75 v91 = S75{v89, v90};
    S75 v94 = S75{0.5f, 0.25f};
    uint v95 = v51.m0;
    uint v96 = v51.m1;
    uint v97 = v51.m2;
    constant uint* v99 = &v42->m2;
    uint v100 = *v99;
    S101 v102 = S101{v95, v96, v97, v100};
    S103 v104 = S103{v72, v76, v78, v86, v91, v94, v102};
    v106 = v104;
    S55 v107 = v58.m0;
    bool v108 = v107.m1;
    if (v108) {
        constant S31* v111 = &v42->m3;
        S31 v112 = *v111;
        S31 v113 = v112;
        S103 v114 = v106;
        S115 v116 = S115{v113, v114};
        S31 v117 = v116.m0;
        float v118 = v117.m0;
        float v119 = v117.m1;
        float v120 = v117.m2;
        float v121 = v117.m3;
        S103 v122 = v116.m1;
        S31 v123 = v122.m0;
        float v124 = v123.m0;
        float v125 = v123.m1;
        float v126 = v123.m2;
        float v127 = v123.m3;
        S75 v128 = v122.m1;
        float v129 = v128.m0;
        float v130 = v128.m1;
        float v131 = v122.m2;
        S85 v132 = v122.m3;
        uint v133 = v132.m0;
        A83 v134 = v132.m1;
        int v135 = v134.at[0];
        int v136 = v134.at[1];
        S75 v138 = v122.m5;
        float v139 = v138.m0;
        float v140 = v138.m1;
        S75 v141 = v122.m6;
        float v142 = v141.m0;
        float v143 = v141.m1;
        S101 v144 = v122.m7;
        uint v145 = v144.m0;
        uint v146 = v144.m1;
        uint v147 = v144.m2;
        uint v148 = v144.m3;
        float4 v149 = float4(v118, v119, v120, v121);
        out.v9 = v149;
        float4 v150 = float4(v124, v125, v126, v127);
        out.v10 = v150;
        float2 v151 = float2(v129, v130);
        out.v13 = v151;
        out.v15 = v131;
        out.v18 = v133;
        out.v21 = v135;
        out.v22 = v136;
        out.v23 = v139;
        out.v24 = v140;
        float2 v152 = float2(v142, v143);
        out.v25 = v152;
        uint4 v153 = uint4(v145, v146, v147, v148);
        out.v28 = v153;
        return out;
    }
    S103 v154 = v106;
    S115 v155 = S115{v67, v154};
    S31 v156 = v155.m0;
    float v157 = v156.m0;
    float v158 = v156.m1;
    float v159 = v156.m2;
    float v160 = v156.m3;
    S103 v161 = v155.m1;
    S31 v162 = v161.m0;
    float v163 = v162.m0;
    float v164 = v162.m1;
    float v165 = v162.m2;
    float v166 = v162.m3;
    S75 v167 = v161.m1;
    float v168 = v167.m0;
    float v169 = v167.m1;
    float v170 = v161.m2;
    S85 v171 = v161.m3;
    uint v172 = v171.m0;
    A83 v173 = v171.m1;
    int v174 = v173.at[0];
    int v175 = v173.at[1];
    S75 v177 = v161.m5;
    float v178 = v177.m0;
    float v179 = v177.m1;
    S75 v180 = v161.m6;
    float v181 = v180.m0;
    float v182 = v180.m1;
    S101 v183 = v161.m7;
    uint v184 = v183.m0;
    uint v185 = v183.m1;
    uint v186 = v183.m2;
    uint v187 = v183.m3;
    float4 v188 = float4(v157, v158, v159, v160);
    out.v9 = v188;
    float4 v189 = float4(v163, v164, v165, v166);
    out.v10 = v189;
    float2 v190 = float2(v168, v169);
    out.v13 = v190;
    out.v15 = v170;
    out.v18 = v172;
    out.v21 = v174;
    out.v22 = v175;
    out.v23 = v178;
    out.v24 = v179;
    float2 v191 = float2(v181, v182);
    out.v25 = v191;
    uint4 v192 = uint4(v184, v185, v186, v187);
    out.v28 = v192;
    return out;
}
// main.pixel
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S13;
struct S14;
struct S68;
struct A71;
struct S73;
struct S75;
struct S79;
struct S81;
struct S94;
struct S13 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S14 {
    device S13* m0;
    device uint* m1;
    uint m2;
    S13 m3;
};
struct S68 {
    float m0;
    float m1;
};
struct A71 {
    int at[2];
};
struct S73 {
    uint m0;
    A71 m1;
};
struct S75 {
};
struct S79 {
    uint m0;
    uint m1;
    uint m2;
    uint m3;
};
struct S81 {
    S13 m0;
    S68 m1;
    float m2;
    S73 m3;
    S68 m5;
    S68 m6;
    S79 m7;
};
struct S94 {
    S13 m0;
    bool m1;
};
static_assert(sizeof(S13) == 16, "it lies as the program has it");
struct Given {
    float4 v26 [[user(locn0)]];
    float2 v34 [[user(locn1)]];
    float v39 [[user(locn2)]];
    uint v42 [[user(locn3)]] [[flat]];
    int v46 [[user(locn4)]] [[flat]];
    int v48 [[user(locn5)]] [[flat]];
    float v50 [[user(locn6)]] [[center_no_perspective]];
    float v52 [[user(locn7)]];
    float2 v54 [[user(locn8)]];
    uint4 v60 [[user(locn9)]] [[flat]];
};
struct Out {
    float4 v9 [[color(0)]];
};
fragment Out main0(
    Given given [[stage_in]],
    constant S14& v21 [[buffer(0)]],
    float4 v83 [[position]],
    bool v91 [[front_facing]]
) {
    Out out;
    A71 v134;
    constant S14* v24 = &v21;
    float4 v27 = given.v26;
    float v28 = v27[0];
    float v29 = v27[1];
    float v30 = v27[2];
    float v31 = v27[3];
    float2 v35 = given.v34;
    float v36 = v35[0];
    float v37 = v35[1];
    float v40 = given.v39;
    uint v43 = given.v42;
    int v47 = given.v46;
    int v49 = given.v48;
    float v51 = given.v50;
    float v53 = given.v52;
    float2 v55 = given.v54;
    float v56 = v55[0];
    float v57 = v55[1];
    uint4 v61 = given.v60;
    uint v62 = v61[0];
    uint v63 = v61[1];
    uint v64 = v61[2];
    uint v65 = v61[3];
    S13 v67 = S13{v28, v29, v30, v31};
    S68 v69 = S68{v36, v37};
    A71 v72 = A71{{v47, v49}};
    S73 v74 = S73{v43, v72};
    S68 v77 = S68{v51, v53};
    S68 v78 = S68{v56, v57};
    S79 v80 = S79{v62, v63, v64, v65};
    S81 v82 = S81{v67, v69, v40, v74, v77, v78, v80};
    float4 v84 = v83;
    float v85 = v84[0];
    float v86 = v84[1];
    float v87 = v84[2];
    float v88 = v84[3];
    bool v92 = v91;
    S13 v93 = S13{v85, v86, v87, v88};
    S94 v95 = S94{v93, v92};
    bool v96 = v95.m1;
    S13 v97 = v95.m0;
    float v98 = v97.m0;
    S68 v99 = v82.m1;
    float v100 = v99.m0;
    bool v101 = v98 > v100;
    bool v102 = v96 && v101;
    if (v102) {
        S13 v105 = v82.m0;
        S73 v106 = v82.m3;
        uint v107 = v106.m0;
        device uint* constant* v110 = &v24->m1;
        device uint* v111 = *v110;
        device uint* v113 = &v111[0u];
        *v113 = v107;
        float v114 = v105.m0;
        float v115 = v105.m1;
        float v116 = v105.m2;
        float v117 = v105.m3;
        float4 v118 = float4(v114, v115, v116, v117);
        out.v9 = v118;
        return out;
    }
    float v119 = v82.m2;
    S68 v120 = v82.m5;
    float v121 = v120.m0;
    float v122 = v119 + v121;
    S68 v123 = v82.m5;
    float v124 = v123.m1;
    float v125 = v122 + v124;
    S68 v126 = v82.m6;
    float v127 = v126.m0;
    S68 v128 = v82.m6;
    float v129 = v128.m1;
    float v130 = v127 * v129;
    S73 v131 = v82.m3;
    A71 v132 = v131.m1;
    v134 = v132;
    thread int* v136 = &v134.at[1u];
    int v137 = *v136;
    float v138 = float(v137);
    S79 v139 = v82.m7;
    uint v140 = v139.m3;
    float v141 = float(v140);
    S13 v142 = S13{v125, v130, v138, v141};
    S73 v143 = v82.m3;
    uint v144 = v143.m0;
    device uint* constant* v145 = &v24->m1;
    device uint* v146 = *v145;
    device uint* v147 = &v146[0u];
    *v147 = v144;
    float v148 = v142.m0;
    float v149 = v142.m1;
    float v150 = v142.m2;
    float v151 = v142.m3;
    float4 v152 = float4(v148, v149, v150, v151);
    out.v9 = v152;
    return out;
}
// main.bare
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S13;
struct S14;
struct S32;
struct S43;
struct S45;
struct S13 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S14 {
    device S13* m0;
    device uint* m1;
    uint m2;
    S13 m3;
};
struct S32 {
    uint m0;
    uint m1;
    uint m2;
};
struct S43 {
};
struct S45 {
    S13 m0;
};
static_assert(sizeof(S13) == 16, "it lies as the program has it");
struct Out {
    float4 v9 [[position]];
};
vertex Out main0(
    constant S14& v21 [[buffer(0)]],
    uint v26 [[vertex_id]],
    uint v28 [[instance_id]],
    constant uint& v30 [[buffer(3)]]
) {
    Out out;
    constant S14* v24 = &v21;
    uint v27 = v26;
    uint v29 = v28;
    uint v31 = v30;
    S32 v33 = S32{v27, v29, v31};
    device S13* constant* v35 = &v24->m0;
    uint v36 = v33.m0;
    device S13* v37 = *v35;
    device S13* v39 = &v37[v36];
    S13 v41 = *v39;
    S13 v42 = v41;
    S45 v46 = S45{v42};
    S13 v47 = v46.m0;
    float v48 = v47.m0;
    float v49 = v47.m1;
    float v50 = v47.m2;
    float v51 = v47.m3;
    float4 v53 = float4(v48, v49, v50, v51);
    out.v9 = v53;
    return out;
}
// main.one
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S15;
struct S16;
struct S34;
struct S36;
struct S15 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S16 {
    device S15* m0;
    device uint* m1;
    uint m2;
    S15 m3;
};
struct S34 {
    float m0;
};
struct S36 {
    S15 m0;
    S34 m1;
};
static_assert(sizeof(S15) == 16, "it lies as the program has it");
struct Out {
    float4 v9 [[position]];
    float v11 [[user(locn0)]];
};
vertex Out main0(
    constant S16& v23 [[buffer(0)]]
) {
    Out out;
    constant S16* v26 = &v23;
    constant S15* v29 = &v26->m3;
    S15 v31 = *v29;
    S15 v32 = v31;
    S34 v35 = S34{0.5f};
    S36 v37 = S36{v32, v35};
    S15 v38 = v37.m0;
    float v39 = v38.m0;
    float v40 = v38.m1;
    float v41 = v38.m2;
    float v42 = v38.m3;
    S34 v43 = v37.m1;
    float v44 = v43.m0;
    float4 v45 = float4(v39, v40, v41, v42);
    out.v9 = v45;
    out.v11 = v44;
    return out;
}
// main.of_one
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S13;
struct S14;
struct S28;
struct S39;
struct S13 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S14 {
    device S13* m0;
    device uint* m1;
    uint m2;
    S13 m3;
};
struct S28 {
    float m0;
};
struct S39 {
    uint m0;
    S13 m1;
};
static_assert(sizeof(S13) == 16, "it lies as the program has it");
struct Given {
    float v26 [[user(locn0)]];
};
struct Out {
    float4 v9 [[color(0)]];
};
fragment Out main0(
    Given given [[stage_in]],
    constant S14& v21 [[buffer(0)]]
) {
    Out out;
    constant S14* v24 = &v21;
    float v27 = given.v26;
    S28 v29 = S28{v27};
    float v30 = v29.m0;
    bool v33 = v30 < 0.5f;
    if (v33) {
        S39 v40 = S39{1u, S13{}};
        uint v41 = v40.m0;
        bool v42 = v41 == 0u;
        if (!v42) {
            discard_fragment();
            return out;
        }
        S13 v45 = v40.m1;
        float v46 = v45.m0;
        float v47 = v45.m1;
        float v48 = v45.m2;
        float v49 = v45.m3;
        float4 v50 = float4(v46, v47, v48, v49);
        out.v9 = v50;
        return out;
    }
    constant S13* v53 = &v24->m3;
    S13 v54 = *v53;
    S13 v55 = v54;
    S39 v56 = S39{0u, v55};
    uint v57 = v56.m0;
    bool v58 = v57 == 0u;
    if (!v58) {
        discard_fragment();
        return out;
    }
    S13 v61 = v56.m1;
    float v62 = v61.m0;
    float v63 = v61.m1;
    float v64 = v61.m2;
    float v65 = v61.m3;
    float4 v66 = float4(v62, v63, v64, v65);
    out.v9 = v66;
    return out;
}
// main.nothing
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S10;
struct S11;
struct S22;
struct S10 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S11 {
    device S10* m0;
    device uint* m1;
    uint m2;
    S10 m3;
};
struct S22 {
};
static_assert(sizeof(S10) == 16, "it lies as the program has it");
fragment void main0(
    constant S11& v18 [[buffer(0)]]
) {
    constant S11* v21 = &v18;
    return;
}
// main.some
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S10;
struct S11;
struct S36;
struct S42;
struct S72;
struct S74;
struct S10 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S11 {
    device S10* m0;
    device uint* m1;
    uint m2;
    S10 m3;
};
struct S36 {
    S10 m0;
    bool m1;
};
struct S42 {
    uint m0;
    uint m1;
};
struct S72 {
};
struct S74 {
    uint m0;
};
static_assert(sizeof(S10) == 16, "it lies as the program has it");
fragment void main0(
    constant S11& v18 [[buffer(0)]],
    float4 v24 [[position]],
    bool v32 [[front_facing]]
) {
    S42 v45;
    constant S11* v21 = &v18;
    float4 v25 = v24;
    float v26 = v25[0];
    float v27 = v25[1];
    float v28 = v25[2];
    float v29 = v25[3];
    bool v33 = v32;
    S10 v35 = S10{v26, v27, v28, v29};
    S36 v37 = S36{v35, v33};
    constant uint* v40 = &v21->m2;
    uint v41 = *v40;
    S42 v43 = S42{0u, v41};
    v45 = v43;
    while (true) {
        thread uint* v51 = &v45.m0;
        uint v52 = *v51;
        thread uint* v54 = &v45.m1;
        uint v55 = *v54;
        bool v56 = v52 < v55;
        if (!v56) {
            break;
        }
        thread uint* v58 = &v45.m0;
        uint v59 = *v58;
        thread uint* v60 = &v45.m0;
        uint v61 = *v60;
        uint v62 = v61 + 1u;
        *v60 = v62;
        device uint* constant* v64 = &v21->m1;
        device uint* v65 = *v64;
        device uint* v67 = &v65[v59];
        uint v68 = *v67;
        bool v69 = v68 == 1u;
        if (v69) {
            S74 v75 = S74{1u};
            uint v76 = v75.m0;
            bool v77 = v76 == 0u;
            if (!v77) {
                discard_fragment();
                return;
            }
            return;
        }
        device uint* constant* v80 = &v21->m1;
        device uint* v81 = *v80;
        device uint* v82 = &v81[v59];
        uint v83 = *v82;
        bool v84 = v83 == 2u;
        if (v84) {
            S74 v87 = S74{0u};
            uint v88 = v87.m0;
            bool v89 = v88 == 0u;
            if (!v89) {
                discard_fragment();
                return;
            }
            return;
        }
    }
    S74 v92 = S74{0u};
    uint v93 = v92.m0;
    bool v94 = v93 == 0u;
    if (!v94) {
        discard_fragment();
        return;
    }
    return;
}
// main.several
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S21;
struct S22;
struct S46;
struct S63;
struct S64;
struct S65;
struct S66;
struct S68;
struct S21 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S22 {
    device S21* m0;
    device uint* m1;
    uint m2;
    S21 m3;
};
struct S46 {
    S21 m0;
    bool m1;
};
struct S63 {
    half m0;
    half m1;
    half m2;
    half m3;
};
struct S64 {
    uint m0;
    uint m1;
    uint m2;
    uint m3;
};
struct S65 {
    int m0;
    int m1;
    int m2;
    int m3;
};
struct S66 {
    S21 m0;
    S63 m1;
    S64 m2;
    S65 m3;
};
struct S68 {
    uint m0;
    S66 m1;
};
static_assert(sizeof(S21) == 16, "it lies as the program has it");
struct Out {
    float4 v9 [[color(0)]];
    float4 v10 [[color(1)]];
    uint4 v14 [[color(2)]];
    int4 v18 [[color(3)]];
};
fragment Out main0(
    constant S22& v29 [[buffer(0)]],
    float4 v34 [[position]],
    bool v42 [[front_facing]]
) {
    Out out;
    constant S22* v32 = &v29;
    float4 v35 = v34;
    float v36 = v35[0];
    float v37 = v35[1];
    float v38 = v35[2];
    float v39 = v35[3];
    bool v43 = v42;
    S21 v45 = S21{v36, v37, v38, v39};
    S46 v47 = S46{v45, v43};
    constant S21* v50 = &v32->m3;
    constant float* v52 = &v50->m0;
    float v53 = *v52;
    half v55 = half(v53);
    S21 v56 = v47.m0;
    float v57 = v56.m1;
    bool v59 = v57 < 1.0f;
    if (v59) {
        S68 v69 = S68{1u, S66{}};
        uint v70 = v69.m0;
        bool v71 = v70 == 0u;
        if (!v71) {
            discard_fragment();
            return out;
        }
        S66 v74 = v69.m1;
        S21 v75 = v74.m0;
        float v76 = v75.m0;
        float v77 = v75.m1;
        float v78 = v75.m2;
        float v79 = v75.m3;
        S63 v80 = v74.m1;
        half v81 = v80.m0;
        half v82 = v80.m1;
        half v83 = v80.m2;
        half v84 = v80.m3;
        S64 v85 = v74.m2;
        uint v86 = v85.m0;
        uint v87 = v85.m1;
        uint v88 = v85.m2;
        uint v89 = v85.m3;
        S65 v90 = v74.m3;
        int v91 = v90.m0;
        int v92 = v90.m1;
        int v93 = v90.m2;
        int v94 = v90.m3;
        float4 v95 = float4(v76, v77, v78, v79);
        out.v9 = v95;
        float v96 = float(v81);
        float v97 = float(v82);
        float v98 = float(v83);
        float v99 = float(v84);
        float4 v100 = float4(v96, v97, v98, v99);
        out.v10 = v100;
        uint4 v101 = uint4(v86, v87, v88, v89);
        out.v14 = v101;
        int4 v102 = int4(v91, v92, v93, v94);
        out.v18 = v102;
        return out;
    }
    constant S21* v103 = &v32->m3;
    S21 v104 = *v103;
    S21 v105 = v104;
    S63 v108 = S63{v55, v55, as_type<half>(ushort(14336)), as_type<half>(ushort(15360))};
    constant uint* v111 = &v32->m2;
    uint v112 = *v111;
    S64 v113 = S64{v112, 1u, 2u, 3u};
    S65 v118 = S65{-1, 0, 1, 2};
    S66 v119 = S66{v105, v108, v113, v118};
    S68 v120 = S68{0u, v119};
    uint v121 = v120.m0;
    bool v122 = v121 == 0u;
    if (!v122) {
        discard_fragment();
        return out;
    }
    S66 v125 = v120.m1;
    S21 v126 = v125.m0;
    float v127 = v126.m0;
    float v128 = v126.m1;
    float v129 = v126.m2;
    float v130 = v126.m3;
    S63 v131 = v125.m1;
    half v132 = v131.m0;
    half v133 = v131.m1;
    half v134 = v131.m2;
    half v135 = v131.m3;
    S64 v136 = v125.m2;
    uint v137 = v136.m0;
    uint v138 = v136.m1;
    uint v139 = v136.m2;
    uint v140 = v136.m3;
    S65 v141 = v125.m3;
    int v142 = v141.m0;
    int v143 = v141.m1;
    int v144 = v141.m2;
    int v145 = v141.m3;
    float4 v146 = float4(v127, v128, v129, v130);
    out.v9 = v146;
    float v147 = float(v132);
    float v148 = float(v133);
    float v149 = float(v134);
    float v150 = float(v135);
    float4 v151 = float4(v147, v148, v149, v150);
    out.v10 = v151;
    uint4 v152 = uint4(v137, v138, v139, v140);
    out.v14 = v152;
    int4 v153 = int4(v142, v143, v144, v145);
    out.v18 = v153;
    return out;
}
