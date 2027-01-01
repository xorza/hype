// main.alike
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S10;
struct S21;
struct S31;
struct A54;
struct S58;
struct S63;
struct S103;
struct S168;
struct S169;
struct S7 {
    uint m0;
};
struct S10 {
    ulong m0;
};
struct S21 {
    S7 m0;
    S7 m1;
    S10 m2;
    S10 m3;
    S10 m4;
    S7 m5;
    S7 m6;
    S7 m7;
    S7 m8;
    S7 m9;
    S7 m10;
    S7 m11;
    S7 m12;
};
struct S31 {
    S7 m0;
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
struct S63 {
    float m0;
    float m1;
};
struct S103 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S168 {
    float m0;
    float m1;
    float m2;
};
struct S169 {
    S7 m0;
    S7 m1;
    S168 m2;
    float m3;
};
static_assert(sizeof(S169) == 24, "it lies as the program has it");
static_assert(sizeof(S103) == 16, "it lies as the program has it");
struct T77 { texture2d<float> it; };
struct T84 { sampler it; };
constant uint f0 [[function_constant(0)]];
kernel void main0(
    constant S21& v24 [[buffer(0)]],
    uint3 v35 [[thread_position_in_grid]],
    uint3 v40 [[threadgroup_position_in_grid]],
    uint3 v45 [[thread_position_in_threadgroup]],
    uint v51 [[thread_index_in_threadgroup]],
    constant ulong* textures [[buffer(1)]],
    constant ulong* samplers [[buffer(2)]]
) {
    S103 v106;
    A54 v214;
    constant S21* v27 = &v24;
    S7 v30 = S7{uint(f0)};
    S31 v32 = S31{v30};
    uint3 v36 = v35;
    uint v37 = v36[0];
    uint v38 = v36[1];
    uint v39 = v36[2];
    uint3 v41 = v40;
    uint v42 = v41[0];
    uint v43 = v41[1];
    uint v44 = v41[2];
    uint3 v46 = v45;
    uint v47 = v46[0];
    uint v48 = v46[1];
    uint v49 = v46[2];
    uint v52 = v51;
    A54 v55 = A54{{v37, v38, v39}};
    A54 v56 = A54{{v42, v43, v44}};
    A54 v57 = A54{{v47, v48, v49}};
    S58 v59 = S58{v55, v56, v57, v52};
    S63 v64 = S63{0.5f, 0.25f};
    constant S7* v66 = &v27->m0;
    S7 v67 = *v66;
    S7 v68 = v67;
    constant S7* v71 = &v27->m1;
    S7 v72 = *v71;
    S7 v73 = v72;
    uint v75 = v68.m0;
    uint v76 = v73.m0;
    float v94 = v64.m0;
    float v95 = v64.m1;
    float2 v96 = float2(v94, v95);
    float4 v98 = reinterpret_cast<constant T77*>(textures)[v75].it.sample(reinterpret_cast<constant T84*>(samplers)[v76].it, v96, level(0.0f));
    float v99 = v98[0];
    float v100 = v98[1];
    float v101 = v98[2];
    float v102 = v98[3];
    S103 v104 = S103{v99, v100, v101, v102};
    v106 = v104;
    thread float* v108 = &v106.m0;
    constant S7* v109 = &v27->m0;
    constant uint* v111 = &v109->m0;
    uint v112 = *v111;
    uint v113 = v112 + 1u;
    S7 v114 = S7{v113};
    constant S7* v115 = &v27->m1;
    S7 v116 = *v115;
    S7 v117 = v116;
    uint v118 = v114.m0;
    uint v119 = v117.m0;
    float v125 = v64.m0;
    float v126 = v64.m1;
    float2 v127 = float2(v125, v126);
    float4 v128 = reinterpret_cast<constant T77*>(textures)[v118].it.sample(reinterpret_cast<constant T84*>(samplers)[v119].it, v127, level(0.0f));
    float v129 = v128[0];
    float v130 = v128[1];
    float v131 = v128[2];
    float v132 = v128[3];
    S103 v133 = S103{v129, v130, v131, v132};
    float v134 = v133.m0;
    float v135 = *v108;
    float v136 = v135 + v134;
    *v108 = v136;
    thread float* v137 = &v106.m1;
    S7 v138 = v32.m0;
    uint v139 = v138.m0;
    S7 v140 = S7{v139};
    S7 v141 = S7{3u};
    uint v142 = v140.m0;
    uint v143 = v141.m0;
    float v149 = v64.m0;
    float v150 = v64.m1;
    float2 v151 = float2(v149, v150);
    float4 v152 = reinterpret_cast<constant T77*>(textures)[v142].it.sample(reinterpret_cast<constant T84*>(samplers)[v143].it, v151, level(0.0f));
    float v153 = v152[0];
    float v154 = v152[1];
    float v155 = v152[2];
    float v156 = v152[3];
    S103 v157 = S103{v153, v154, v155, v156};
    float v158 = v157.m1;
    float v159 = *v137;
    float v160 = v159 + v158;
    *v137 = v160;
    constant S10* v162 = &v27->m3;
    S7 v163 = v32.m0;
    uint v164 = v163.m0;
    constant ulong* v166 = &v162->m0;
    ulong v167 = *v166;
    const device S169* v173 = reinterpret_cast<const device S169*>(v167);
    const device S169* v175 = &v173[v164];
    S169 v178 = *v175;
    S169 v179 = v178;
    thread float* v181 = &v106.m2;
    S7 v182 = v179.m0;
    S7 v183 = v179.m1;
    uint v184 = v182.m0;
    uint v185 = v183.m0;
    float v191 = v64.m0;
    float v192 = v64.m1;
    float2 v193 = float2(v191, v192);
    float v194 = v64.m0;
    float v195 = v64.m1;
    float2 v196 = float2(v194, v195);
    float v197 = v64.m0;
    float v198 = v64.m1;
    float2 v199 = float2(v197, v198);
    float4 v200 = reinterpret_cast<constant T77*>(textures)[v184].it.sample(reinterpret_cast<constant T84*>(samplers)[v185].it, v193, gradient2d(v196, v199));
    float v201 = v200[0];
    float v202 = v200[1];
    float v203 = v200[2];
    float v204 = v200[3];
    S103 v205 = S103{v201, v202, v203, v204};
    float v206 = v205.m2;
    float v207 = *v181;
    float v208 = v207 + v206;
    *v181 = v208;
    constant S10* v211 = &v27->m4;
    A54 v212 = v59.m0;
    v214 = v212;
    thread uint* v216 = &v214.at[0u];
    uint v217 = *v216;
    constant ulong* v218 = &v211->m0;
    ulong v219 = *v218;
    device S103* v224 = reinterpret_cast<device S103*>(v219);
    device S103* v226 = &v224[v217];
    S103 v227 = v106;
    S103 v228 = v227;
    *v226 = v228;
    return;
}
// main.differing
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S10;
struct S21;
struct A49;
struct S53;
struct S62;
struct S63;
struct S79;
struct S116;
struct S232;
struct S7 {
    uint m0;
};
struct S10 {
    ulong m0;
};
struct S21 {
    S7 m0;
    S7 m1;
    S10 m2;
    S10 m3;
    S10 m4;
    S7 m5;
    S7 m6;
    S7 m7;
    S7 m8;
    S7 m9;
    S7 m10;
    S7 m11;
    S7 m12;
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
struct S62 {
    float m0;
    float m1;
    float m2;
};
struct S63 {
    S7 m0;
    S7 m1;
    S62 m2;
    float m3;
};
struct S79 {
    float m0;
    float m1;
};
struct S116 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S232 {
    uint m0;
    uint m1;
};
static_assert(sizeof(S63) == 24, "it lies as the program has it");
static_assert(sizeof(S63) == 24, "it lies as the program has it");
struct T90 { texture2d<float> it; };
struct T97 { sampler it; };
struct T236 { texture2d<float, access::write> it; };
kernel void main0(
    constant S21& v24 [[buffer(0)]],
    uint3 v30 [[thread_position_in_grid]],
    uint3 v35 [[threadgroup_position_in_grid]],
    uint3 v40 [[thread_position_in_threadgroup]],
    uint v46 [[thread_index_in_threadgroup]],
    constant ulong* textures [[buffer(1)]],
    constant ulong* samplers [[buffer(2)]]
) {
    S116 v119;
    A49 v152;
    uint v190;
    A49 v228;
    constant S21* v27 = &v24;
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
    constant S10* v57 = &v27->m2;
    constant ulong* v59 = &v57->m0;
    ulong v60 = *v59;
    device S63* v67 = reinterpret_cast<device S63*>(v60);
    device S63* v69 = &v67[0u];
    S63 v73 = *v69;
    S63 v74 = v73;
    S62 v75 = v74.m2;
    float v76 = v75.m0;
    S62 v77 = v74.m2;
    float v78 = v77.m1;
    S79 v80 = S79{v76, v78};
    S7 v81 = v74.m0;
    constant S7* v84 = &v27->m1;
    S7 v85 = *v84;
    S7 v86 = v85;
    float v87 = v74.m3;
    uint v88 = v81.m0;
    uint v89 = v86.m0;
    float v107 = v80.m0;
    float v108 = v80.m1;
    float2 v109 = float2(v107, v108);
    float4 v111 = reinterpret_cast<constant T90*>(textures)[v88].it.sample(reinterpret_cast<constant T97*>(samplers)[v89].it, v109, level(v87));
    float v112 = v111[0];
    float v113 = v111[1];
    float v114 = v111[2];
    float v115 = v111[3];
    S116 v117 = S116{v112, v113, v114, v115};
    v119 = v117;
    thread float* v121 = &v119.m0;
    constant S7* v123 = &v27->m0;
    S7 v124 = *v123;
    S7 v125 = v124;
    S7 v126 = v74.m1;
    float v127 = v74.m3;
    uint v128 = v125.m0;
    uint v129 = v126.m0;
    float v135 = v80.m0;
    float v136 = v80.m1;
    float2 v137 = float2(v135, v136);
    float4 v138 = reinterpret_cast<constant T90*>(textures)[v128].it.sample(reinterpret_cast<constant T97*>(samplers)[v129].it, v137, level(v127));
    float v139 = v138[0];
    float v140 = v138[1];
    float v141 = v138[2];
    float v142 = v138[3];
    S116 v143 = S116{v139, v140, v141, v142};
    float v144 = v143.m0;
    float v145 = *v121;
    float v146 = v145 + v144;
    *v121 = v146;
    thread float* v147 = &v119.m1;
    constant S10* v149 = &v27->m3;
    A49 v150 = v54.m0;
    v152 = v150;
    thread uint* v154 = &v152.at[0u];
    uint v155 = *v154;
    constant ulong* v156 = &v149->m0;
    ulong v157 = *v156;
    const device S63* v161 = reinterpret_cast<const device S63*>(v157);
    const device S63* v162 = &v161[v155];
    const device S7* v164 = &v162->m0;
    S7 v165 = *v164;
    S7 v166 = v165;
    constant S7* v167 = &v27->m1;
    S7 v168 = *v167;
    S7 v169 = v168;
    float v170 = v74.m3;
    uint v171 = v166.m0;
    uint v172 = v169.m0;
    float v178 = v80.m0;
    float v179 = v80.m1;
    float2 v180 = float2(v178, v179);
    float4 v181 = reinterpret_cast<constant T90*>(textures)[v171].it.sample(reinterpret_cast<constant T97*>(samplers)[v172].it, v180, level(v170));
    float v182 = v181[0];
    float v183 = v181[1];
    float v184 = v181[2];
    float v185 = v181[3];
    S116 v186 = S116{v182, v183, v184, v185};
    float v187 = v186.m1;
    float v188 = *v147;
    float v189 = v188 + v187;
    *v147 = v189;
    v190 = 0u;
    while (true) {
        uint v195 = v190;
        bool v197 = v195 < 2u;
        if (!v197) {
            break;
        }
        thread float* v199 = &v119.m2;
        uint v200 = v190;
        S7 v201 = S7{v200};
        constant S7* v202 = &v27->m1;
        S7 v203 = *v202;
        S7 v204 = v203;
        uint v206 = v201.m0;
        uint v207 = v204.m0;
        float v213 = v80.m0;
        float v214 = v80.m1;
        float2 v215 = float2(v213, v214);
        float4 v216 = reinterpret_cast<constant T90*>(textures)[v206].it.sample(reinterpret_cast<constant T97*>(samplers)[v207].it, v215, level(0.0f));
        float v217 = v216[0];
        float v218 = v216[1];
        float v219 = v216[2];
        float v220 = v216[3];
        S116 v221 = S116{v217, v218, v219, v220};
        float v222 = v221.m2;
        float v223 = *v199;
        float v224 = v223 + v222;
        *v199 = v224;
        uint v225 = v190;
        uint v226 = v225 + 1u;
        v190 = v226;
    }
    A49 v227 = v54.m0;
    v228 = v227;
    thread uint* v229 = &v228.at[1u];
    uint v230 = *v229;
    S7 v231 = S7{v230};
    S232 v233 = S232{0u, 1u};
    S116 v234 = v119;
    uint v235 = v231.m0;
    uint v244 = v233.m0;
    uint v245 = v233.m1;
    uint2 v246 = uint2(v244, v245);
    float v247 = v234.m0;
    float v248 = v234.m1;
    float v249 = v234.m2;
    float v250 = v234.m3;
    float4 v251 = float4(v247, v248, v249, v250);
    reinterpret_cast<constant T236*>(textures)[v235].it.write(v251, v246);
    return;
}
// main.shapes
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S10;
struct S21;
struct A49;
struct S53;
struct S68;
struct S69;
struct S97;
struct S217;
struct S7 {
    uint m0;
};
struct S10 {
    ulong m0;
};
struct S21 {
    S7 m0;
    S7 m1;
    S10 m2;
    S10 m3;
    S10 m4;
    S7 m5;
    S7 m6;
    S7 m7;
    S7 m8;
    S7 m9;
    S7 m10;
    S7 m11;
    S7 m12;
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
struct S68 {
    float m0;
    float m1;
    float m2;
};
struct S69 {
    S7 m0;
    S7 m1;
    S68 m2;
    float m3;
};
struct S97 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S217 {
    float m0;
    float m1;
};
static_assert(sizeof(S69) == 24, "it lies as the program has it");
static_assert(sizeof(S97) == 16, "it lies as the program has it");
struct T113 { texture2d_array<float> it; };
struct T120 { sampler it; };
struct T157 { texturecube<float> it; };
struct T193 { texture3d<float> it; };
struct T236 { depth2d<float> it; };
kernel void main0(
    constant S21& v24 [[buffer(0)]],
    uint3 v30 [[thread_position_in_grid]],
    uint3 v35 [[threadgroup_position_in_grid]],
    uint3 v40 [[thread_position_in_threadgroup]],
    uint v46 [[thread_index_in_threadgroup]],
    constant ulong* textures [[buffer(1)]],
    constant ulong* samplers [[buffer(2)]]
) {
    A49 v60;
    constant S21* v27 = &v24;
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
    constant S10* v57 = &v27->m2;
    A49 v58 = v54.m0;
    v60 = v58;
    thread uint* v62 = &v60.at[0u];
    uint v63 = *v62;
    constant ulong* v65 = &v57->m0;
    ulong v66 = *v65;
    device S69* v73 = reinterpret_cast<device S69*>(v66);
    device S69* v75 = &v73[v63];
    S69 v79 = *v75;
    S69 v80 = v79;
    S68 v81 = v80.m2;
    float v83 = v81.m0;
    float v84 = v81.m1;
    float v85 = v81.m2;
    float3 v86 = float3(v83, v84, v85);
    float3 v87 = fract(v86);
    float v88 = v87[0];
    float v89 = v87[1];
    float v90 = v87[2];
    S68 v91 = S68{v88, v89, v90};
    constant S10* v94 = &v27->m4;
    constant ulong* v95 = &v94->m0;
    ulong v96 = *v95;
    device S97* v101 = reinterpret_cast<device S97*>(v96);
    device S97* v103 = &v101[0u];
    constant S7* v106 = &v27->m9;
    S7 v107 = *v106;
    S7 v108 = v107;
    S7 v109 = v80.m1;
    float v110 = v80.m3;
    uint v111 = v108.m0;
    uint v112 = v109.m0;
    float v129 = v91.m0;
    float v130 = v91.m1;
    float v131 = v91.m2;
    float3 v132 = float3(v129, v130, v131);
    float4 v134 = reinterpret_cast<constant T113*>(textures)[v111].it.sample(reinterpret_cast<constant T120*>(samplers)[v112].it, v132.xy, uint(rint(v132.z)), level(v110));
    float v135 = v134[0];
    float v136 = v134[1];
    float v137 = v134[2];
    float v138 = v134[3];
    S97 v140 = S97{v135, v136, v137, v138};
    S97 v141 = v140;
    *v103 = v141;
    constant S10* v142 = &v27->m4;
    constant ulong* v144 = &v142->m0;
    ulong v145 = *v144;
    device S97* v146 = reinterpret_cast<device S97*>(v145);
    device S97* v147 = &v146[1u];
    constant S7* v150 = &v27->m10;
    S7 v151 = *v150;
    S7 v152 = v151;
    S7 v153 = v80.m1;
    float v154 = v80.m3;
    uint v155 = v152.m0;
    uint v156 = v153.m0;
    float v168 = v91.m0;
    float v169 = v91.m1;
    float v170 = v91.m2;
    float3 v171 = float3(v168, v169, v170);
    float4 v172 = reinterpret_cast<constant T157*>(textures)[v155].it.sample(reinterpret_cast<constant T120*>(samplers)[v156].it, v171, level(v154));
    float v173 = v172[0];
    float v174 = v172[1];
    float v175 = v172[2];
    float v176 = v172[3];
    S97 v177 = S97{v173, v174, v175, v176};
    S97 v178 = v177;
    *v147 = v178;
    constant S10* v179 = &v27->m4;
    constant ulong* v180 = &v179->m0;
    ulong v181 = *v180;
    device S97* v182 = reinterpret_cast<device S97*>(v181);
    device S97* v183 = &v182[2u];
    constant S7* v186 = &v27->m11;
    S7 v187 = *v186;
    S7 v188 = v187;
    S7 v189 = v80.m1;
    float v190 = v80.m3;
    uint v191 = v188.m0;
    uint v192 = v189.m0;
    float v204 = v91.m0;
    float v205 = v91.m1;
    float v206 = v91.m2;
    float3 v207 = float3(v204, v205, v206);
    float4 v208 = reinterpret_cast<constant T193*>(textures)[v191].it.sample(reinterpret_cast<constant T120*>(samplers)[v192].it, v207, level(v190));
    float v209 = v208[0];
    float v210 = v208[1];
    float v211 = v208[2];
    float v212 = v208[3];
    S97 v213 = S97{v209, v210, v211, v212};
    S97 v214 = v213;
    *v183 = v214;
    float v215 = v91.m0;
    float v216 = v91.m1;
    S217 v218 = S217{v215, v216};
    constant S10* v219 = &v27->m4;
    constant ulong* v220 = &v219->m0;
    ulong v221 = *v220;
    device S97* v222 = reinterpret_cast<device S97*>(v221);
    device S97* v223 = &v222[3u];
    device float* v225 = &v223->m0;
    constant S7* v228 = &v27->m12;
    S7 v229 = *v228;
    S7 v230 = v229;
    S7 v231 = v80.m1;
    float v232 = v91.m2;
    float v233 = v80.m3;
    uint v234 = v230.m0;
    uint v235 = v231.m0;
    float v248 = v218.m0;
    float v249 = v218.m1;
    float2 v250 = float2(v248, v249);
    float v251 = reinterpret_cast<constant T236*>(textures)[v234].it.sample_compare(reinterpret_cast<constant T120*>(samplers)[v235].it, v250, v232, level(v233));
    *v225 = v251;
    return;
}
// main.numbers
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S10;
struct S21;
struct A49;
struct S53;
struct S66;
struct S112;
struct S137;
struct S191;
struct S7 {
    uint m0;
};
struct S10 {
    ulong m0;
};
struct S21 {
    S7 m0;
    S7 m1;
    S10 m2;
    S10 m3;
    S10 m4;
    S7 m5;
    S7 m6;
    S7 m7;
    S7 m8;
    S7 m9;
    S7 m10;
    S7 m11;
    S7 m12;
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
struct S66 {
    uint m0;
    uint m1;
};
struct S112 {
    uint m0;
    uint m1;
    uint m2;
    uint m3;
};
struct S137 {
    int m0;
    int m1;
    int m2;
    int m3;
};
struct S191 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct T75 { texture2d<uint> it; };
struct T121 { texture2d<int> it; };
struct T149 { texture2d<uint, access::write> it; };
struct T175 { texture2d<float> it; };
struct T194 { texture2d<float, access::write> it; };
kernel void main0(
    constant S21& v24 [[buffer(0)]],
    uint3 v30 [[thread_position_in_grid]],
    uint3 v35 [[threadgroup_position_in_grid]],
    uint3 v40 [[thread_position_in_threadgroup]],
    uint v46 [[thread_index_in_threadgroup]],
    constant ulong* textures [[buffer(1)]]
) {
    A49 v57;
    A49 v63;
    constant S21* v27 = &v24;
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
    A49 v55 = v54.m0;
    v57 = v55;
    thread uint* v59 = &v57.at[0u];
    uint v60 = *v59;
    A49 v61 = v54.m0;
    v63 = v61;
    thread uint* v64 = &v63.at[1u];
    uint v65 = *v64;
    S66 v67 = S66{v60, v65};
    constant S7* v70 = &v27->m5;
    S7 v72 = *v70;
    S7 v73 = v72;
    uint v74 = v73.m0;
    uint2 v83 = uint2(reinterpret_cast<constant T75*>(textures)[v74].it.get_width(0u), reinterpret_cast<constant T75*>(textures)[v74].it.get_height(0u));
    uint v84 = v83[0];
    uint v85 = v83[1];
    S66 v86 = S66{v84, v85};
    uint v87 = v67.m0;
    uint v88 = v86.m0;
    bool v90 = v87 < v88;
    uint v91 = v67.m1;
    uint v92 = v86.m1;
    bool v93 = v91 < v92;
    bool v94 = v90 && v93;
    if (v94) {
        constant S7* v97 = &v27->m5;
        S7 v98 = *v97;
        S7 v99 = v98;
        uint v100 = v99.m0;
        uint v103 = v67.m0;
        uint v104 = v67.m1;
        uint2 v105 = uint2(v103, v104);
        uint4 v107 = reinterpret_cast<constant T75*>(textures)[v100].it.read(v105, 0u);
        uint v108 = v107[0];
        uint v109 = v107[1];
        uint v110 = v107[2];
        uint v111 = v107[3];
        S112 v113 = S112{v108, v109, v110, v111};
        constant S7* v116 = &v27->m6;
        S7 v117 = *v116;
        S7 v118 = v117;
        uint v119 = v118.m0;
        uint v128 = v67.m0;
        uint v129 = v67.m1;
        uint2 v130 = uint2(v128, v129);
        int4 v132 = reinterpret_cast<constant T121*>(textures)[v119].it.read(v130, 1u);
        int v133 = v132[0];
        int v134 = v132[1];
        int v135 = v132[2];
        int v136 = v132[3];
        S137 v138 = S137{v133, v134, v135, v136};
        constant S7* v141 = &v27->m8;
        S7 v142 = *v141;
        S7 v143 = v142;
        uint v144 = v113.m0;
        int v145 = v138.m1;
        uint v146 = as_type<uint>(v145);
        S112 v147 = S112{v144, v146, 0u, 1u};
        uint v148 = v143.m0;
        uint v156 = v67.m0;
        uint v157 = v67.m1;
        uint2 v158 = uint2(v156, v157);
        uint v159 = v147.m0;
        uint v160 = v147.m1;
        uint v161 = v147.m2;
        uint v162 = v147.m3;
        uint4 v163 = uint4(v159, v160, v161, v162);
        reinterpret_cast<constant T149*>(textures)[v148].it.write(v163, v158);
        constant S7* v166 = &v27->m7;
        S7 v167 = *v166;
        S7 v168 = v167;
        constant S7* v170 = &v27->m0;
        S7 v171 = *v170;
        S7 v172 = v171;
        uint v173 = v172.m0;
        uint v182 = v67.m0;
        uint v183 = v67.m1;
        uint2 v184 = uint2(v182, v183);
        float4 v186 = reinterpret_cast<constant T175*>(textures)[v173].it.read(v184, 0u);
        float v187 = v186[0];
        float v188 = v186[1];
        float v189 = v186[2];
        float v190 = v186[3];
        S191 v192 = S191{v187, v188, v189, v190};
        uint v193 = v168.m0;
        uint v201 = v67.m0;
        uint v202 = v67.m1;
        uint2 v203 = uint2(v201, v202);
        float v204 = v192.m0;
        float v205 = v192.m1;
        float v206 = v192.m2;
        float v207 = v192.m3;
        float4 v208 = float4(v204, v205, v206, v207);
        reinterpret_cast<constant T194*>(textures)[v193].it.write(v208, v203);
    }
    return;
}
// main.corner
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S16;
struct S19;
struct S30;
struct S44;
struct S53;
struct S65;
struct S68;
struct S70;
struct S16 {
    uint m0;
};
struct S19 {
    ulong m0;
};
struct S30 {
    S16 m0;
    S16 m1;
    S19 m2;
    S19 m3;
    S19 m4;
    S16 m5;
    S16 m6;
    S16 m7;
    S16 m8;
    S16 m9;
    S16 m10;
    S16 m11;
    S16 m12;
};
struct S44 {
    uint m0;
    uint m1;
    uint m2;
};
struct S53 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S65 {
    float m0;
    float m1;
};
struct S68 {
    S65 m0;
    uint m1;
};
struct S70 {
    S53 m0;
    S68 m1;
};
static_assert(sizeof(S53) == 16, "it lies as the program has it");
struct Out {
    float4 v9 [[position]];
    float2 v12 [[user(locn0)]];
    uint v15 [[user(locn1)]];
};
vertex Out main0(
    constant S30& v33 [[buffer(0)]],
    uint v38 [[vertex_id]],
    uint v40 [[instance_id]],
    constant uint& v42 [[buffer(3)]]
) {
    Out out;
    constant S30* v36 = &v33;
    uint v39 = v38;
    uint v41 = v40;
    uint v43 = v42;
    S44 v45 = S44{v39, v41, v43};
    constant S19* v48 = &v36->m4;
    uint v49 = v45.m0;
    constant ulong* v51 = &v48->m0;
    ulong v52 = *v51;
    device S53* v57 = reinterpret_cast<device S53*>(v52);
    device S53* v59 = &v57[v49];
    S53 v61 = *v59;
    S53 v62 = v61;
    S65 v66 = S65{0.0f, 1.0f};
    uint v67 = v45.m1;
    S68 v69 = S68{v66, v67};
    S70 v71 = S70{v62, v69};
    S53 v72 = v71.m0;
    float v73 = v72.m0;
    float v74 = v72.m1;
    float v75 = v72.m2;
    float v76 = v72.m3;
    S68 v77 = v71.m1;
    S65 v78 = v77.m0;
    float v79 = v78.m0;
    float v80 = v78.m1;
    uint v81 = v77.m1;
    float4 v82 = float4(v73, v74, v75, v76);
    out.v9 = v82;
    float2 v83 = float2(v79, v80);
    out.v12 = v83;
    out.v15 = v81;
    return out;
}
// main.pixel
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S11;
struct S14;
struct S25;
struct S41;
struct S43;
struct S87;
struct S11 {
    uint m0;
};
struct S14 {
    ulong m0;
};
struct S25 {
    S11 m0;
    S11 m1;
    S14 m2;
    S14 m3;
    S14 m4;
    S11 m5;
    S11 m6;
    S11 m7;
    S11 m8;
    S11 m9;
    S11 m10;
    S11 m11;
    S11 m12;
};
struct S41 {
    float m0;
    float m1;
};
struct S43 {
    S41 m0;
    uint m1;
};
struct S87 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct T63 { texture2d<float> it; };
struct T70 { sampler it; };
struct Given {
    float2 v34 [[user(locn0)]];
    uint v39 [[user(locn1)]] [[flat]];
};
struct Out {
    float4 v9 [[color(0)]];
};
fragment Out main0(
    Given given [[stage_in]],
    constant S25& v28 [[buffer(0)]],
    constant ulong* textures [[buffer(1)]],
    constant ulong* samplers [[buffer(2)]]
) {
    Out out;
    constant S25* v31 = &v28;
    float2 v35 = given.v34;
    float v36 = v35[0];
    float v37 = v35[1];
    uint v40 = given.v39;
    S41 v42 = S41{v36, v37};
    S43 v44 = S43{v42, v40};
    uint v45 = v44.m1;
    bool v47 = v45 == 0u;
    if (v47) {
        constant S11* v51 = &v31->m0;
        S11 v53 = *v51;
        S11 v54 = v53;
        constant S11* v57 = &v31->m1;
        S11 v58 = *v57;
        S11 v59 = v58;
        S41 v60 = v44.m0;
        uint v61 = v54.m0;
        uint v62 = v59.m0;
        float v79 = v60.m0;
        float v80 = v60.m1;
        float2 v81 = float2(v79, v80);
        float4 v82 = reinterpret_cast<constant T63*>(textures)[v61].it.sample(reinterpret_cast<constant T70*>(samplers)[v62].it, v81);
        float v83 = v82[0];
        float v84 = v82[1];
        float v85 = v82[2];
        float v86 = v82[3];
        S87 v88 = S87{v83, v84, v85, v86};
        float v89 = v88.m0;
        float v90 = v88.m1;
        float v91 = v88.m2;
        float v92 = v88.m3;
        float4 v93 = float4(v89, v90, v91, v92);
        out.v9 = v93;
        return out;
    }
    uint v94 = v44.m1;
    S11 v95 = S11{v94};
    constant S11* v96 = &v31->m1;
    S11 v97 = *v96;
    S11 v98 = v97;
    S41 v99 = v44.m0;
    uint v100 = v95.m0;
    uint v101 = v98.m0;
    float v107 = v99.m0;
    float v108 = v99.m1;
    float2 v109 = float2(v107, v108);
    float4 v110 = reinterpret_cast<constant T63*>(textures)[v100].it.sample(reinterpret_cast<constant T70*>(samplers)[v101].it, v109);
    float v111 = v110[0];
    float v112 = v110[1];
    float v113 = v110[2];
    float v114 = v110[3];
    S87 v115 = S87{v111, v112, v113, v114};
    float v116 = v115.m0;
    float v117 = v115.m1;
    float v118 = v115.m2;
    float v119 = v115.m3;
    float4 v120 = float4(v116, v117, v118, v119);
    out.v9 = v120;
    return out;
}
