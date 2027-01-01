// main.corner
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S30;
struct S32;
struct S33;
struct S47;
struct S52;
struct S54;
struct S78;
struct A86;
struct S88;
struct S90;
struct S104;
struct S106;
struct S118;
struct S30 {
    ulong m0;
};
struct S32 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S33 {
    S30 m0;
    S30 m1;
    uint m2;
    S32 m3;
};
struct S47 {
    uint m0;
    uint m1;
    uint m2;
};
struct S52 {
    float m0;
    bool m1;
};
struct S54 {
    S52 m0;
};
struct S78 {
    float m0;
    float m1;
};
struct A86 {
    int at[2];
};
struct S88 {
    uint m0;
    A86 m1;
};
struct S90 {
};
struct S104 {
    uint m0;
    uint m1;
    uint m2;
    uint m3;
};
struct S106 {
    S32 m0;
    S78 m1;
    float m2;
    S88 m3;
    S78 m5;
    S78 m6;
    S104 m7;
};
struct S118 {
    S32 m0;
    S106 m1;
};
static_assert(sizeof(S32) == 16, "it lies as the program has it");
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
    constant S33& v36 [[buffer(0)]],
    uint v41 [[vertex_id]],
    uint v43 [[instance_id]],
    constant uint& v45 [[buffer(3)]]
) {
    Out out;
    S106 v109;
    constant S33* v39 = &v36;
    uint v42 = v41;
    uint v44 = v43;
    uint v46 = v45;
    S47 v48 = S47{v42, v44, v46};
    S52 v53 = S52{as_type<float>(f0), (f1 != 0u)};
    S54 v55 = S54{v53};
    constant S30* v57 = &v39->m0;
    uint v58 = v48.m0;
    constant ulong* v60 = &v57->m0;
    ulong v61 = *v60;
    device S32* v65 = reinterpret_cast<device S32*>(v61);
    device S32* v67 = &v65[v58];
    S32 v69 = *v67;
    S32 v70 = v69;
    constant S32* v73 = &v39->m3;
    S32 v74 = *v73;
    S32 v75 = v74;
    float v76 = v70.m0;
    float v77 = v70.m1;
    S78 v79 = S78{v76, v77};
    S52 v80 = v55.m0;
    float v81 = v80.m0;
    uint v82 = v48.m1;
    A86 v87 = A86{{1, -2}};
    S88 v89 = S88{v82, v87};
    float v92 = v70.m2;
    float v93 = v70.m3;
    S78 v94 = S78{v92, v93};
    S78 v97 = S78{0.5f, 0.25f};
    uint v98 = v48.m0;
    uint v99 = v48.m1;
    uint v100 = v48.m2;
    constant uint* v102 = &v39->m2;
    uint v103 = *v102;
    S104 v105 = S104{v98, v99, v100, v103};
    S106 v107 = S106{v75, v79, v81, v89, v94, v97, v105};
    v109 = v107;
    S52 v110 = v55.m0;
    bool v111 = v110.m1;
    if (v111) {
        constant S32* v114 = &v39->m3;
        S32 v115 = *v114;
        S32 v116 = v115;
        S106 v117 = v109;
        S118 v119 = S118{v116, v117};
        S32 v120 = v119.m0;
        float v121 = v120.m0;
        float v122 = v120.m1;
        float v123 = v120.m2;
        float v124 = v120.m3;
        S106 v125 = v119.m1;
        S32 v126 = v125.m0;
        float v127 = v126.m0;
        float v128 = v126.m1;
        float v129 = v126.m2;
        float v130 = v126.m3;
        S78 v131 = v125.m1;
        float v132 = v131.m0;
        float v133 = v131.m1;
        float v134 = v125.m2;
        S88 v135 = v125.m3;
        uint v136 = v135.m0;
        A86 v137 = v135.m1;
        int v138 = v137.at[0];
        int v139 = v137.at[1];
        S78 v141 = v125.m5;
        float v142 = v141.m0;
        float v143 = v141.m1;
        S78 v144 = v125.m6;
        float v145 = v144.m0;
        float v146 = v144.m1;
        S104 v147 = v125.m7;
        uint v148 = v147.m0;
        uint v149 = v147.m1;
        uint v150 = v147.m2;
        uint v151 = v147.m3;
        float4 v152 = float4(v121, v122, v123, v124);
        out.v9 = v152;
        float4 v153 = float4(v127, v128, v129, v130);
        out.v10 = v153;
        float2 v154 = float2(v132, v133);
        out.v13 = v154;
        out.v15 = v134;
        out.v18 = v136;
        out.v21 = v138;
        out.v22 = v139;
        out.v23 = v142;
        out.v24 = v143;
        float2 v155 = float2(v145, v146);
        out.v25 = v155;
        uint4 v156 = uint4(v148, v149, v150, v151);
        out.v28 = v156;
        return out;
    }
    S106 v157 = v109;
    S118 v158 = S118{v70, v157};
    S32 v159 = v158.m0;
    float v160 = v159.m0;
    float v161 = v159.m1;
    float v162 = v159.m2;
    float v163 = v159.m3;
    S106 v164 = v158.m1;
    S32 v165 = v164.m0;
    float v166 = v165.m0;
    float v167 = v165.m1;
    float v168 = v165.m2;
    float v169 = v165.m3;
    S78 v170 = v164.m1;
    float v171 = v170.m0;
    float v172 = v170.m1;
    float v173 = v164.m2;
    S88 v174 = v164.m3;
    uint v175 = v174.m0;
    A86 v176 = v174.m1;
    int v177 = v176.at[0];
    int v178 = v176.at[1];
    S78 v180 = v164.m5;
    float v181 = v180.m0;
    float v182 = v180.m1;
    S78 v183 = v164.m6;
    float v184 = v183.m0;
    float v185 = v183.m1;
    S104 v186 = v164.m7;
    uint v187 = v186.m0;
    uint v188 = v186.m1;
    uint v189 = v186.m2;
    uint v190 = v186.m3;
    float4 v191 = float4(v160, v161, v162, v163);
    out.v9 = v191;
    float4 v192 = float4(v166, v167, v168, v169);
    out.v10 = v192;
    float2 v193 = float2(v171, v172);
    out.v13 = v193;
    out.v15 = v173;
    out.v18 = v175;
    out.v21 = v177;
    out.v22 = v178;
    out.v23 = v181;
    out.v24 = v182;
    float2 v194 = float2(v184, v185);
    out.v25 = v194;
    uint4 v195 = uint4(v187, v188, v189, v190);
    out.v28 = v195;
    return out;
}
// main.pixel
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S11;
struct S14;
struct S15;
struct S65;
struct A68;
struct S70;
struct S72;
struct S76;
struct S78;
struct S93;
struct S11 {
    ulong m0;
};
struct S14 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S15 {
    S11 m0;
    S11 m1;
    uint m2;
    S14 m3;
};
struct S65 {
    float m0;
    float m1;
};
struct A68 {
    int at[2];
};
struct S70 {
    uint m0;
    A68 m1;
};
struct S72 {
};
struct S76 {
    uint m0;
    uint m1;
    uint m2;
    uint m3;
};
struct S78 {
    S14 m0;
    S65 m1;
    float m2;
    S70 m3;
    S65 m5;
    S65 m6;
    S76 m7;
};
struct S93 {
    S14 m0;
    bool m1;
};
struct Given {
    float4 v23 [[user(locn0)]];
    float2 v31 [[user(locn1)]];
    float v36 [[user(locn2)]];
    uint v39 [[user(locn3)]] [[flat]];
    int v43 [[user(locn4)]] [[flat]];
    int v45 [[user(locn5)]] [[flat]];
    float v47 [[user(locn6)]] [[center_no_perspective]];
    float v49 [[user(locn7)]];
    float2 v51 [[user(locn8)]];
    uint4 v57 [[user(locn9)]] [[flat]];
};
struct Out {
    float4 v9 [[color(0)]];
};
fragment Out main0(
    Given given [[stage_in]],
    constant S15& v18 [[buffer(0)]],
    float4 v82 [[position]],
    bool v90 [[front_facing]]
) {
    Out out;
    S78 v81;
    constant S15* v21 = &v18;
    float4 v24 = given.v23;
    float v25 = v24[0];
    float v26 = v24[1];
    float v27 = v24[2];
    float v28 = v24[3];
    float2 v32 = given.v31;
    float v33 = v32[0];
    float v34 = v32[1];
    float v37 = given.v36;
    uint v40 = given.v39;
    int v44 = given.v43;
    int v46 = given.v45;
    float v48 = given.v47;
    float v50 = given.v49;
    float2 v52 = given.v51;
    float v53 = v52[0];
    float v54 = v52[1];
    uint4 v58 = given.v57;
    uint v59 = v58[0];
    uint v60 = v58[1];
    uint v61 = v58[2];
    uint v62 = v58[3];
    S14 v64 = S14{v25, v26, v27, v28};
    S65 v66 = S65{v33, v34};
    A68 v69 = A68{{v44, v46}};
    S70 v71 = S70{v40, v69};
    S65 v74 = S65{v48, v50};
    S65 v75 = S65{v53, v54};
    S76 v77 = S76{v59, v60, v61, v62};
    S78 v79 = S78{v64, v66, v37, v71, v74, v75, v77};
    v81 = v79;
    float4 v83 = v82;
    float v84 = v83[0];
    float v85 = v83[1];
    float v86 = v83[2];
    float v87 = v83[3];
    bool v91 = v90;
    S14 v92 = S14{v84, v85, v86, v87};
    S93 v94 = S93{v92, v91};
    bool v95 = v94.m1;
    S14 v96 = v94.m0;
    float v97 = v96.m0;
    thread S65* v100 = &v81.m1;
    thread float* v102 = &v100->m0;
    float v103 = *v102;
    bool v104 = v97 > v103;
    bool v105 = v95 && v104;
    if (v105) {
        thread S14* v109 = &v81.m0;
        S14 v110 = *v109;
        thread S70* v113 = &v81.m3;
        thread uint* v115 = &v113->m0;
        uint v116 = *v115;
        constant S11* v118 = &v21->m1;
        constant ulong* v120 = &v118->m0;
        ulong v121 = *v120;
        device uint* v125 = reinterpret_cast<device uint*>(v121);
        device uint* v127 = &v125[0u];
        *v127 = v116;
        float v128 = v110.m0;
        float v129 = v110.m1;
        float v130 = v110.m2;
        float v131 = v110.m3;
        float4 v132 = float4(v128, v129, v130, v131);
        out.v9 = v132;
        return out;
    }
    thread float* v133 = &v81.m2;
    float v134 = *v133;
    thread S65* v136 = &v81.m5;
    thread float* v137 = &v136->m0;
    float v138 = *v137;
    float v139 = v134 + v138;
    thread S65* v140 = &v81.m5;
    thread float* v141 = &v140->m1;
    float v142 = *v141;
    float v143 = v139 + v142;
    thread S65* v145 = &v81.m6;
    thread float* v146 = &v145->m0;
    float v147 = *v146;
    thread S65* v148 = &v81.m6;
    thread float* v149 = &v148->m1;
    float v150 = *v149;
    float v151 = v147 * v150;
    thread S70* v152 = &v81.m3;
    thread A68* v154 = &v152->m1;
    thread int* v156 = &v154->at[1u];
    int v157 = *v156;
    float v158 = float(v157);
    thread S76* v161 = &v81.m7;
    thread uint* v162 = &v161->m3;
    uint v163 = *v162;
    float v164 = float(v163);
    S14 v165 = S14{v143, v151, v158, v164};
    thread S70* v166 = &v81.m3;
    thread uint* v167 = &v166->m0;
    uint v168 = *v167;
    constant S11* v169 = &v21->m1;
    constant ulong* v170 = &v169->m0;
    ulong v171 = *v170;
    device uint* v172 = reinterpret_cast<device uint*>(v171);
    device uint* v173 = &v172[0u];
    *v173 = v168;
    float v174 = v165.m0;
    float v175 = v165.m1;
    float v176 = v165.m2;
    float v177 = v165.m3;
    float4 v178 = float4(v174, v175, v176, v177);
    out.v9 = v178;
    return out;
}
// main.bare
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S11;
struct S14;
struct S15;
struct S29;
struct S46;
struct S48;
struct S11 {
    ulong m0;
};
struct S14 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S15 {
    S11 m0;
    S11 m1;
    uint m2;
    S14 m3;
};
struct S29 {
    uint m0;
    uint m1;
    uint m2;
};
struct S46 {
};
struct S48 {
    S14 m0;
};
static_assert(sizeof(S14) == 16, "it lies as the program has it");
struct Out {
    float4 v9 [[position]];
};
vertex Out main0(
    constant S15& v18 [[buffer(0)]],
    uint v23 [[vertex_id]],
    uint v25 [[instance_id]],
    constant uint& v27 [[buffer(3)]]
) {
    Out out;
    constant S15* v21 = &v18;
    uint v24 = v23;
    uint v26 = v25;
    uint v28 = v27;
    S29 v30 = S29{v24, v26, v28};
    constant S11* v32 = &v21->m0;
    uint v33 = v30.m0;
    constant ulong* v35 = &v32->m0;
    ulong v36 = *v35;
    device S14* v40 = reinterpret_cast<device S14*>(v36);
    device S14* v42 = &v40[v33];
    S14 v44 = *v42;
    S14 v45 = v44;
    S48 v49 = S48{v45};
    S14 v50 = v49.m0;
    float v51 = v50.m0;
    float v52 = v50.m1;
    float v53 = v50.m2;
    float v54 = v50.m3;
    float4 v56 = float4(v51, v52, v53, v54);
    out.v9 = v56;
    return out;
}
// main.one
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S13;
struct S16;
struct S17;
struct S31;
struct S33;
struct S13 {
    ulong m0;
};
struct S16 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S17 {
    S13 m0;
    S13 m1;
    uint m2;
    S16 m3;
};
struct S31 {
    float m0;
};
struct S33 {
    S16 m0;
    S31 m1;
};
struct Out {
    float4 v9 [[position]];
    float v11 [[user(locn0)]];
};
vertex Out main0(
    constant S17& v20 [[buffer(0)]]
) {
    Out out;
    constant S17* v23 = &v20;
    constant S16* v26 = &v23->m3;
    S16 v28 = *v26;
    S16 v29 = v28;
    S31 v32 = S31{0.5f};
    S33 v34 = S33{v29, v32};
    S16 v35 = v34.m0;
    float v36 = v35.m0;
    float v37 = v35.m1;
    float v38 = v35.m2;
    float v39 = v35.m3;
    S31 v40 = v34.m1;
    float v41 = v40.m0;
    float4 v42 = float4(v36, v37, v38, v39);
    out.v9 = v42;
    out.v11 = v41;
    return out;
}
// main.alone
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S14;
struct S16;
struct S17;
struct S38;
struct S59;
struct S61;
struct S14 {
    ulong m0;
};
struct S16 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S17 {
    S14 m0;
    S14 m1;
    uint m2;
    S16 m3;
};
struct S38 {
    uint m0;
    uint m1;
    uint m2;
};
struct S59 {
    uint m0;
};
struct S61 {
    S16 m0;
    S59 m1;
};
struct Out {
    float4 v9 [[position]];
    uint v12 [[user(locn0)]];
};
vertex Out main0(
    constant S17& v20 [[buffer(0)]],
    uint v32 [[vertex_id]],
    uint v34 [[instance_id]],
    constant uint& v36 [[buffer(3)]]
) {
    Out out;
    S17 v30;
    S38 v41;
    constant S17* v23 = &v20;
    S17 v27 = *v23;
    S17 v28 = v27;
    v30 = v28;
    uint v33 = v32;
    uint v35 = v34;
    uint v37 = v36;
    S38 v39 = S38{v33, v35, v37};
    v41 = v39;
    thread uint* v44 = &v30.m2;
    uint v46 = *v44;
    uint v47 = v46 + 1u;
    *v44 = v47;
    thread uint* v48 = &v41.m0;
    thread uint* v49 = &v30.m2;
    uint v50 = *v49;
    uint v51 = *v48;
    uint v52 = v51 + v50;
    *v48 = v52;
    thread S16* v55 = &v30.m3;
    S16 v56 = *v55;
    thread uint* v57 = &v41.m0;
    uint v58 = *v57;
    S59 v60 = S59{v58};
    S61 v62 = S61{v56, v60};
    S16 v63 = v62.m0;
    float v64 = v63.m0;
    float v65 = v63.m1;
    float v66 = v63.m2;
    float v67 = v63.m3;
    S59 v68 = v62.m1;
    uint v69 = v68.m0;
    float4 v70 = float4(v64, v65, v66, v67);
    out.v9 = v70;
    out.v12 = v69;
    return out;
}
// main.of_one
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S11;
struct S14;
struct S15;
struct S25;
struct S36;
struct S11 {
    ulong m0;
};
struct S14 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S15 {
    S11 m0;
    S11 m1;
    uint m2;
    S14 m3;
};
struct S25 {
    float m0;
};
struct S36 {
    uint m0;
    S14 m1;
};
struct Given {
    float v23 [[user(locn0)]];
};
struct Out {
    float4 v9 [[color(0)]];
};
fragment Out main0(
    Given given [[stage_in]],
    constant S15& v18 [[buffer(0)]]
) {
    Out out;
    constant S15* v21 = &v18;
    float v24 = given.v23;
    S25 v26 = S25{v24};
    float v27 = v26.m0;
    bool v30 = v27 < 0.5f;
    if (v30) {
        S36 v37 = S36{1u, S14{}};
        uint v38 = v37.m0;
        bool v39 = v38 == 0u;
        if (!v39) {
            discard_fragment();
            return out;
        }
        S14 v42 = v37.m1;
        float v43 = v42.m0;
        float v44 = v42.m1;
        float v45 = v42.m2;
        float v46 = v42.m3;
        float4 v47 = float4(v43, v44, v45, v46);
        out.v9 = v47;
        return out;
    }
    constant S14* v50 = &v21->m3;
    S14 v51 = *v50;
    S14 v52 = v51;
    S36 v53 = S36{0u, v52};
    uint v54 = v53.m0;
    bool v55 = v54 == 0u;
    if (!v55) {
        discard_fragment();
        return out;
    }
    S14 v58 = v53.m1;
    float v59 = v58.m0;
    float v60 = v58.m1;
    float v61 = v58.m2;
    float v62 = v58.m3;
    float4 v63 = float4(v59, v60, v61, v62);
    out.v9 = v63;
    return out;
}
// main.nothing
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S11;
struct S12;
struct S19;
struct S7 {
    ulong m0;
};
struct S11 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S12 {
    S7 m0;
    S7 m1;
    uint m2;
    S11 m3;
};
struct S19 {
};
fragment void main0(
    constant S12& v15 [[buffer(0)]]
) {
    constant S12* v18 = &v15;
    return;
}
// main.some
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S11;
struct S12;
struct S33;
struct S39;
struct S75;
struct S77;
struct S7 {
    ulong m0;
};
struct S11 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S12 {
    S7 m0;
    S7 m1;
    uint m2;
    S11 m3;
};
struct S33 {
    S11 m0;
    bool m1;
};
struct S39 {
    uint m0;
    uint m1;
};
struct S75 {
};
struct S77 {
    uint m0;
};
fragment void main0(
    constant S12& v15 [[buffer(0)]],
    float4 v21 [[position]],
    bool v29 [[front_facing]]
) {
    S39 v42;
    constant S12* v18 = &v15;
    float4 v22 = v21;
    float v23 = v22[0];
    float v24 = v22[1];
    float v25 = v22[2];
    float v26 = v22[3];
    bool v30 = v29;
    S11 v32 = S11{v23, v24, v25, v26};
    S33 v34 = S33{v32, v30};
    constant uint* v37 = &v18->m2;
    uint v38 = *v37;
    S39 v40 = S39{0u, v38};
    v42 = v40;
    while (true) {
        thread uint* v48 = &v42.m0;
        uint v49 = *v48;
        thread uint* v51 = &v42.m1;
        uint v52 = *v51;
        bool v53 = v49 < v52;
        if (!v53) {
            break;
        }
        thread uint* v55 = &v42.m0;
        uint v56 = *v55;
        thread uint* v57 = &v42.m0;
        uint v58 = *v57;
        uint v59 = v58 + 1u;
        *v57 = v59;
        constant S7* v61 = &v18->m1;
        constant ulong* v63 = &v61->m0;
        ulong v64 = *v63;
        device uint* v68 = reinterpret_cast<device uint*>(v64);
        device uint* v70 = &v68[v56];
        uint v71 = *v70;
        bool v72 = v71 == 1u;
        if (v72) {
            S77 v78 = S77{1u};
            uint v79 = v78.m0;
            bool v80 = v79 == 0u;
            if (!v80) {
                discard_fragment();
                return;
            }
            return;
        }
        constant S7* v83 = &v18->m1;
        constant ulong* v84 = &v83->m0;
        ulong v85 = *v84;
        device uint* v86 = reinterpret_cast<device uint*>(v85);
        device uint* v87 = &v86[v56];
        uint v88 = *v87;
        bool v89 = v88 == 2u;
        if (v89) {
            S77 v92 = S77{0u};
            uint v93 = v92.m0;
            bool v94 = v93 == 0u;
            if (!v94) {
                discard_fragment();
                return;
            }
            return;
        }
    }
    S77 v97 = S77{0u};
    uint v98 = v97.m0;
    bool v99 = v98 == 0u;
    if (!v99) {
        discard_fragment();
        return;
    }
    return;
}
// main.several
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S20;
struct S22;
struct S23;
struct S43;
struct S60;
struct S61;
struct S62;
struct S63;
struct S65;
struct S20 {
    ulong m0;
};
struct S22 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S23 {
    S20 m0;
    S20 m1;
    uint m2;
    S22 m3;
};
struct S43 {
    S22 m0;
    bool m1;
};
struct S60 {
    half m0;
    half m1;
    half m2;
    half m3;
};
struct S61 {
    uint m0;
    uint m1;
    uint m2;
    uint m3;
};
struct S62 {
    int m0;
    int m1;
    int m2;
    int m3;
};
struct S63 {
    S22 m0;
    S60 m1;
    S61 m2;
    S62 m3;
};
struct S65 {
    uint m0;
    S63 m1;
};
struct Out {
    float4 v9 [[color(0)]];
    float4 v10 [[color(1)]];
    uint4 v14 [[color(2)]];
    int4 v18 [[color(3)]];
};
fragment Out main0(
    constant S23& v26 [[buffer(0)]],
    float4 v31 [[position]],
    bool v39 [[front_facing]]
) {
    Out out;
    constant S23* v29 = &v26;
    float4 v32 = v31;
    float v33 = v32[0];
    float v34 = v32[1];
    float v35 = v32[2];
    float v36 = v32[3];
    bool v40 = v39;
    S22 v42 = S22{v33, v34, v35, v36};
    S43 v44 = S43{v42, v40};
    constant S22* v47 = &v29->m3;
    constant float* v49 = &v47->m0;
    float v50 = *v49;
    half v52 = half(v50);
    S22 v53 = v44.m0;
    float v54 = v53.m1;
    bool v56 = v54 < 1.0f;
    if (v56) {
        S65 v66 = S65{1u, S63{}};
        uint v67 = v66.m0;
        bool v68 = v67 == 0u;
        if (!v68) {
            discard_fragment();
            return out;
        }
        S63 v71 = v66.m1;
        S22 v72 = v71.m0;
        float v73 = v72.m0;
        float v74 = v72.m1;
        float v75 = v72.m2;
        float v76 = v72.m3;
        S60 v77 = v71.m1;
        half v78 = v77.m0;
        half v79 = v77.m1;
        half v80 = v77.m2;
        half v81 = v77.m3;
        S61 v82 = v71.m2;
        uint v83 = v82.m0;
        uint v84 = v82.m1;
        uint v85 = v82.m2;
        uint v86 = v82.m3;
        S62 v87 = v71.m3;
        int v88 = v87.m0;
        int v89 = v87.m1;
        int v90 = v87.m2;
        int v91 = v87.m3;
        float4 v92 = float4(v73, v74, v75, v76);
        out.v9 = v92;
        float v93 = float(v78);
        float v94 = float(v79);
        float v95 = float(v80);
        float v96 = float(v81);
        float4 v97 = float4(v93, v94, v95, v96);
        out.v10 = v97;
        uint4 v98 = uint4(v83, v84, v85, v86);
        out.v14 = v98;
        int4 v99 = int4(v88, v89, v90, v91);
        out.v18 = v99;
        return out;
    }
    constant S22* v100 = &v29->m3;
    S22 v101 = *v100;
    S22 v102 = v101;
    S60 v105 = S60{v52, v52, as_type<half>(ushort(14336)), as_type<half>(ushort(15360))};
    constant uint* v108 = &v29->m2;
    uint v109 = *v108;
    S61 v110 = S61{v109, 1u, 2u, 3u};
    S62 v115 = S62{-1, 0, 1, 2};
    S63 v116 = S63{v102, v105, v110, v115};
    S65 v117 = S65{0u, v116};
    uint v118 = v117.m0;
    bool v119 = v118 == 0u;
    if (!v119) {
        discard_fragment();
        return out;
    }
    S63 v122 = v117.m1;
    S22 v123 = v122.m0;
    float v124 = v123.m0;
    float v125 = v123.m1;
    float v126 = v123.m2;
    float v127 = v123.m3;
    S60 v128 = v122.m1;
    half v129 = v128.m0;
    half v130 = v128.m1;
    half v131 = v128.m2;
    half v132 = v128.m3;
    S61 v133 = v122.m2;
    uint v134 = v133.m0;
    uint v135 = v133.m1;
    uint v136 = v133.m2;
    uint v137 = v133.m3;
    S62 v138 = v122.m3;
    int v139 = v138.m0;
    int v140 = v138.m1;
    int v141 = v138.m2;
    int v142 = v138.m3;
    float4 v143 = float4(v124, v125, v126, v127);
    out.v9 = v143;
    float v144 = float(v129);
    float v145 = float(v130);
    float v146 = float(v131);
    float v147 = float(v132);
    float4 v148 = float4(v144, v145, v146, v147);
    out.v10 = v148;
    uint4 v149 = uint4(v134, v135, v136, v137);
    out.v14 = v149;
    int4 v150 = int4(v139, v140, v141, v142);
    out.v18 = v150;
    return out;
}
