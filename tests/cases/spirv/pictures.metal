// main.alike
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S20;
struct S22;
struct S25;
struct S26;
struct S40;
struct A63;
struct S67;
struct S71;
struct S7 {
    uint m0;
};
struct S20 {
    S7 m0;
    S7 m1;
    device S26* m2;
    const device S26* m3;
    device S22* m4;
    S7 m5;
    S7 m6;
    S7 m7;
    S7 m8;
    S7 m9;
    S7 m10;
    S7 m11;
    S7 m12;
};
struct S22 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S25 {
    float m0;
    float m1;
    float m2;
};
struct S26 {
    S7 m0;
    S7 m1;
    S25 m2;
    float m3;
};
struct S40 {
    S7 m0;
};
struct A63 {
    uint at[3];
};
struct S67 {
    A63 m0;
    A63 m1;
    A63 m2;
    uint m3;
};
struct S71 {
    float m0;
    float m1;
};
static_assert(sizeof(S22) == 16, "it lies as the program has it");
static_assert(sizeof(S26) == 24, "it lies as the program has it");
static_assert(sizeof(S26) == 24, "it lies as the program has it");
struct T85 { texture2d<float> it; };
struct T92 { sampler it; };
constant uint f0 [[function_constant(0)]];
kernel void main0(
    constant S20& v33 [[buffer(0)]],
    uint3 v44 [[thread_position_in_grid]],
    uint3 v49 [[threadgroup_position_in_grid]],
    uint3 v54 [[thread_position_in_threadgroup]],
    uint v60 [[thread_index_in_threadgroup]],
    constant ulong* textures [[buffer(1)]],
    constant ulong* samplers [[buffer(2)]]
) {
    S22 v114;
    A63 v214;
    constant S20* v36 = &v33;
    S7 v39 = S7{uint(f0)};
    S40 v41 = S40{v39};
    uint3 v45 = v44;
    uint v46 = v45[0];
    uint v47 = v45[1];
    uint v48 = v45[2];
    uint3 v50 = v49;
    uint v51 = v50[0];
    uint v52 = v50[1];
    uint v53 = v50[2];
    uint3 v55 = v54;
    uint v56 = v55[0];
    uint v57 = v55[1];
    uint v58 = v55[2];
    uint v61 = v60;
    A63 v64 = A63{{v46, v47, v48}};
    A63 v65 = A63{{v51, v52, v53}};
    A63 v66 = A63{{v56, v57, v58}};
    S67 v68 = S67{v64, v65, v66, v61};
    S71 v72 = S71{0.5f, 0.25f};
    constant S7* v74 = &v36->m0;
    S7 v75 = *v74;
    S7 v76 = v75;
    constant S7* v79 = &v36->m1;
    S7 v80 = *v79;
    S7 v81 = v80;
    uint v83 = v76.m0;
    uint v84 = v81.m0;
    float v102 = v72.m0;
    float v103 = v72.m1;
    float2 v104 = float2(v102, v103);
    float4 v106 = reinterpret_cast<constant T85*>(textures)[v83].it.sample(reinterpret_cast<constant T92*>(samplers)[v84].it, v104, level(0.0f));
    float v107 = v106[0];
    float v108 = v106[1];
    float v109 = v106[2];
    float v110 = v106[3];
    S22 v112 = S22{v107, v108, v109, v110};
    v114 = v112;
    thread float* v116 = &v114.m0;
    constant S7* v117 = &v36->m0;
    constant uint* v119 = &v117->m0;
    uint v120 = *v119;
    uint v121 = v120 + 1u;
    S7 v122 = S7{v121};
    constant S7* v123 = &v36->m1;
    S7 v124 = *v123;
    S7 v125 = v124;
    uint v126 = v122.m0;
    uint v127 = v125.m0;
    float v133 = v72.m0;
    float v134 = v72.m1;
    float2 v135 = float2(v133, v134);
    float4 v136 = reinterpret_cast<constant T85*>(textures)[v126].it.sample(reinterpret_cast<constant T92*>(samplers)[v127].it, v135, level(0.0f));
    float v137 = v136[0];
    float v138 = v136[1];
    float v139 = v136[2];
    float v140 = v136[3];
    S22 v141 = S22{v137, v138, v139, v140};
    float v142 = v141.m0;
    float v143 = *v116;
    float v144 = v143 + v142;
    *v116 = v144;
    thread float* v145 = &v114.m1;
    S7 v146 = v41.m0;
    uint v147 = v146.m0;
    S7 v148 = S7{v147};
    S7 v149 = S7{3u};
    uint v150 = v148.m0;
    uint v151 = v149.m0;
    float v157 = v72.m0;
    float v158 = v72.m1;
    float2 v159 = float2(v157, v158);
    float4 v160 = reinterpret_cast<constant T85*>(textures)[v150].it.sample(reinterpret_cast<constant T92*>(samplers)[v151].it, v159, level(0.0f));
    float v161 = v160[0];
    float v162 = v160[1];
    float v163 = v160[2];
    float v164 = v160[3];
    S22 v165 = S22{v161, v162, v163, v164};
    float v166 = v165.m1;
    float v167 = *v145;
    float v168 = v167 + v166;
    *v145 = v168;
    const device S26* constant* v170 = &v36->m3;
    S7 v171 = v41.m0;
    uint v172 = v171.m0;
    const device S26* v173 = *v170;
    const device S26* v175 = &v173[v172];
    S26 v178 = *v175;
    S26 v179 = v178;
    thread float* v181 = &v114.m2;
    S7 v182 = v179.m0;
    S7 v183 = v179.m1;
    uint v184 = v182.m0;
    uint v185 = v183.m0;
    float v191 = v72.m0;
    float v192 = v72.m1;
    float2 v193 = float2(v191, v192);
    float v194 = v72.m0;
    float v195 = v72.m1;
    float2 v196 = float2(v194, v195);
    float v197 = v72.m0;
    float v198 = v72.m1;
    float2 v199 = float2(v197, v198);
    float4 v200 = reinterpret_cast<constant T85*>(textures)[v184].it.sample(reinterpret_cast<constant T92*>(samplers)[v185].it, v193, gradient2d(v196, v199));
    float v201 = v200[0];
    float v202 = v200[1];
    float v203 = v200[2];
    float v204 = v200[3];
    S22 v205 = S22{v201, v202, v203, v204};
    float v206 = v205.m2;
    float v207 = *v181;
    float v208 = v207 + v206;
    *v181 = v208;
    device S22* constant* v211 = &v36->m4;
    A63 v212 = v68.m0;
    v214 = v212;
    thread uint* v216 = &v214.at[0u];
    uint v217 = *v216;
    device S22* v218 = *v211;
    device S22* v220 = &v218[v217];
    S22 v221 = v114;
    S22 v222 = v221;
    *v220 = v222;
    return;
}
// main.differing
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S20;
struct S22;
struct S25;
struct S26;
struct A58;
struct S62;
struct S79;
struct S227;
struct S7 {
    uint m0;
};
struct S20 {
    S7 m0;
    S7 m1;
    device S26* m2;
    const device S26* m3;
    device S22* m4;
    S7 m5;
    S7 m6;
    S7 m7;
    S7 m8;
    S7 m9;
    S7 m10;
    S7 m11;
    S7 m12;
};
struct S22 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S25 {
    float m0;
    float m1;
    float m2;
};
struct S26 {
    S7 m0;
    S7 m1;
    S25 m2;
    float m3;
};
struct A58 {
    uint at[3];
};
struct S62 {
    A58 m0;
    A58 m1;
    A58 m2;
    uint m3;
};
struct S79 {
    float m0;
    float m1;
};
struct S227 {
    uint m0;
    uint m1;
};
static_assert(sizeof(S22) == 16, "it lies as the program has it");
static_assert(sizeof(S26) == 24, "it lies as the program has it");
static_assert(sizeof(S26) == 24, "it lies as the program has it");
struct T90 { texture2d<float> it; };
struct T97 { sampler it; };
struct T231 { texture2d<float, access::write> it; };
kernel void main0(
    constant S20& v33 [[buffer(0)]],
    uint3 v39 [[thread_position_in_grid]],
    uint3 v44 [[threadgroup_position_in_grid]],
    uint3 v49 [[thread_position_in_threadgroup]],
    uint v55 [[thread_index_in_threadgroup]],
    constant ulong* textures [[buffer(1)]],
    constant ulong* samplers [[buffer(2)]]
) {
    S22 v119;
    A58 v152;
    uint v185;
    A58 v223;
    constant S20* v36 = &v33;
    uint3 v40 = v39;
    uint v41 = v40[0];
    uint v42 = v40[1];
    uint v43 = v40[2];
    uint3 v45 = v44;
    uint v46 = v45[0];
    uint v47 = v45[1];
    uint v48 = v45[2];
    uint3 v50 = v49;
    uint v51 = v50[0];
    uint v52 = v50[1];
    uint v53 = v50[2];
    uint v56 = v55;
    A58 v59 = A58{{v41, v42, v43}};
    A58 v60 = A58{{v46, v47, v48}};
    A58 v61 = A58{{v51, v52, v53}};
    S62 v63 = S62{v59, v60, v61, v56};
    device S26* constant* v66 = &v36->m2;
    device S26* v67 = *v66;
    device S26* v69 = &v67[0u];
    S26 v73 = *v69;
    S26 v74 = v73;
    S25 v75 = v74.m2;
    float v76 = v75.m0;
    S25 v77 = v74.m2;
    float v78 = v77.m1;
    S79 v80 = S79{v76, v78};
    S7 v81 = v74.m0;
    constant S7* v84 = &v36->m1;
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
    S22 v117 = S22{v112, v113, v114, v115};
    v119 = v117;
    thread float* v121 = &v119.m0;
    constant S7* v123 = &v36->m0;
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
    S22 v143 = S22{v139, v140, v141, v142};
    float v144 = v143.m0;
    float v145 = *v121;
    float v146 = v145 + v144;
    *v121 = v146;
    thread float* v147 = &v119.m1;
    const device S26* constant* v149 = &v36->m3;
    A58 v150 = v63.m0;
    v152 = v150;
    thread uint* v154 = &v152.at[0u];
    uint v155 = *v154;
    const device S26* v156 = *v149;
    const device S26* v157 = &v156[v155];
    const device S7* v159 = &v157->m0;
    S7 v160 = *v159;
    S7 v161 = v160;
    constant S7* v162 = &v36->m1;
    S7 v163 = *v162;
    S7 v164 = v163;
    float v165 = v74.m3;
    uint v166 = v161.m0;
    uint v167 = v164.m0;
    float v173 = v80.m0;
    float v174 = v80.m1;
    float2 v175 = float2(v173, v174);
    float4 v176 = reinterpret_cast<constant T90*>(textures)[v166].it.sample(reinterpret_cast<constant T97*>(samplers)[v167].it, v175, level(v165));
    float v177 = v176[0];
    float v178 = v176[1];
    float v179 = v176[2];
    float v180 = v176[3];
    S22 v181 = S22{v177, v178, v179, v180};
    float v182 = v181.m1;
    float v183 = *v147;
    float v184 = v183 + v182;
    *v147 = v184;
    v185 = 0u;
    while (true) {
        uint v190 = v185;
        bool v192 = v190 < 2u;
        if (!v192) {
            break;
        }
        thread float* v194 = &v119.m2;
        uint v195 = v185;
        S7 v196 = S7{v195};
        constant S7* v197 = &v36->m1;
        S7 v198 = *v197;
        S7 v199 = v198;
        uint v201 = v196.m0;
        uint v202 = v199.m0;
        float v208 = v80.m0;
        float v209 = v80.m1;
        float2 v210 = float2(v208, v209);
        float4 v211 = reinterpret_cast<constant T90*>(textures)[v201].it.sample(reinterpret_cast<constant T97*>(samplers)[v202].it, v210, level(0.0f));
        float v212 = v211[0];
        float v213 = v211[1];
        float v214 = v211[2];
        float v215 = v211[3];
        S22 v216 = S22{v212, v213, v214, v215};
        float v217 = v216.m2;
        float v218 = *v194;
        float v219 = v218 + v217;
        *v194 = v219;
        uint v220 = v185;
        uint v221 = v220 + 1u;
        v185 = v221;
    }
    A58 v222 = v63.m0;
    v223 = v222;
    thread uint* v224 = &v223.at[1u];
    uint v225 = *v224;
    S7 v226 = S7{v225};
    S227 v228 = S227{0u, 1u};
    S22 v229 = v119;
    uint v230 = v226.m0;
    uint v239 = v228.m0;
    uint v240 = v228.m1;
    uint2 v241 = uint2(v239, v240);
    float v242 = v229.m0;
    float v243 = v229.m1;
    float v244 = v229.m2;
    float v245 = v229.m3;
    float4 v246 = float4(v242, v243, v244, v245);
    reinterpret_cast<constant T231*>(textures)[v230].it.write(v246, v241);
    return;
}
// main.shapes
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S20;
struct S22;
struct S25;
struct S26;
struct A58;
struct S62;
struct S207;
struct S7 {
    uint m0;
};
struct S20 {
    S7 m0;
    S7 m1;
    device S26* m2;
    const device S26* m3;
    device S22* m4;
    S7 m5;
    S7 m6;
    S7 m7;
    S7 m8;
    S7 m9;
    S7 m10;
    S7 m11;
    S7 m12;
};
struct S22 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S25 {
    float m0;
    float m1;
    float m2;
};
struct S26 {
    S7 m0;
    S7 m1;
    S25 m2;
    float m3;
};
struct A58 {
    uint at[3];
};
struct S62 {
    A58 m0;
    A58 m1;
    A58 m2;
    uint m3;
};
struct S207 {
    float m0;
    float m1;
};
static_assert(sizeof(S22) == 16, "it lies as the program has it");
static_assert(sizeof(S26) == 24, "it lies as the program has it");
static_assert(sizeof(S26) == 24, "it lies as the program has it");
struct T107 { texture2d_array<float> it; };
struct T114 { sampler it; };
struct T149 { texturecube<float> it; };
struct T183 { texture3d<float> it; };
struct T224 { depth2d<float> it; };
kernel void main0(
    constant S20& v33 [[buffer(0)]],
    uint3 v39 [[thread_position_in_grid]],
    uint3 v44 [[threadgroup_position_in_grid]],
    uint3 v49 [[thread_position_in_threadgroup]],
    uint v55 [[thread_index_in_threadgroup]],
    constant ulong* textures [[buffer(1)]],
    constant ulong* samplers [[buffer(2)]]
) {
    A58 v69;
    constant S20* v36 = &v33;
    uint3 v40 = v39;
    uint v41 = v40[0];
    uint v42 = v40[1];
    uint v43 = v40[2];
    uint3 v45 = v44;
    uint v46 = v45[0];
    uint v47 = v45[1];
    uint v48 = v45[2];
    uint3 v50 = v49;
    uint v51 = v50[0];
    uint v52 = v50[1];
    uint v53 = v50[2];
    uint v56 = v55;
    A58 v59 = A58{{v41, v42, v43}};
    A58 v60 = A58{{v46, v47, v48}};
    A58 v61 = A58{{v51, v52, v53}};
    S62 v63 = S62{v59, v60, v61, v56};
    device S26* constant* v66 = &v36->m2;
    A58 v67 = v63.m0;
    v69 = v67;
    thread uint* v71 = &v69.at[0u];
    uint v72 = *v71;
    device S26* v73 = *v66;
    device S26* v75 = &v73[v72];
    S26 v79 = *v75;
    S26 v80 = v79;
    S25 v81 = v80.m2;
    float v83 = v81.m0;
    float v84 = v81.m1;
    float v85 = v81.m2;
    float3 v86 = float3(v83, v84, v85);
    float3 v87 = fract(v86);
    float v88 = v87[0];
    float v89 = v87[1];
    float v90 = v87[2];
    S25 v91 = S25{v88, v89, v90};
    device S22* constant* v94 = &v36->m4;
    device S22* v95 = *v94;
    device S22* v97 = &v95[0u];
    constant S7* v100 = &v36->m9;
    S7 v101 = *v100;
    S7 v102 = v101;
    S7 v103 = v80.m1;
    float v104 = v80.m3;
    uint v105 = v102.m0;
    uint v106 = v103.m0;
    float v123 = v91.m0;
    float v124 = v91.m1;
    float v125 = v91.m2;
    float3 v126 = float3(v123, v124, v125);
    float4 v128 = reinterpret_cast<constant T107*>(textures)[v105].it.sample(reinterpret_cast<constant T114*>(samplers)[v106].it, v126.xy, uint(rint(v126.z)), level(v104));
    float v129 = v128[0];
    float v130 = v128[1];
    float v131 = v128[2];
    float v132 = v128[3];
    S22 v134 = S22{v129, v130, v131, v132};
    S22 v135 = v134;
    *v97 = v135;
    device S22* constant* v136 = &v36->m4;
    device S22* v138 = *v136;
    device S22* v139 = &v138[1u];
    constant S7* v142 = &v36->m10;
    S7 v143 = *v142;
    S7 v144 = v143;
    S7 v145 = v80.m1;
    float v146 = v80.m3;
    uint v147 = v144.m0;
    uint v148 = v145.m0;
    float v160 = v91.m0;
    float v161 = v91.m1;
    float v162 = v91.m2;
    float3 v163 = float3(v160, v161, v162);
    float4 v164 = reinterpret_cast<constant T149*>(textures)[v147].it.sample(reinterpret_cast<constant T114*>(samplers)[v148].it, v163, level(v146));
    float v165 = v164[0];
    float v166 = v164[1];
    float v167 = v164[2];
    float v168 = v164[3];
    S22 v169 = S22{v165, v166, v167, v168};
    S22 v170 = v169;
    *v139 = v170;
    device S22* constant* v171 = &v36->m4;
    device S22* v172 = *v171;
    device S22* v173 = &v172[2u];
    constant S7* v176 = &v36->m11;
    S7 v177 = *v176;
    S7 v178 = v177;
    S7 v179 = v80.m1;
    float v180 = v80.m3;
    uint v181 = v178.m0;
    uint v182 = v179.m0;
    float v194 = v91.m0;
    float v195 = v91.m1;
    float v196 = v91.m2;
    float3 v197 = float3(v194, v195, v196);
    float4 v198 = reinterpret_cast<constant T183*>(textures)[v181].it.sample(reinterpret_cast<constant T114*>(samplers)[v182].it, v197, level(v180));
    float v199 = v198[0];
    float v200 = v198[1];
    float v201 = v198[2];
    float v202 = v198[3];
    S22 v203 = S22{v199, v200, v201, v202};
    S22 v204 = v203;
    *v173 = v204;
    float v205 = v91.m0;
    float v206 = v91.m1;
    S207 v208 = S207{v205, v206};
    device S22* constant* v209 = &v36->m4;
    device S22* v210 = *v209;
    device S22* v211 = &v210[3u];
    device float* v213 = &v211->m0;
    constant S7* v216 = &v36->m12;
    S7 v217 = *v216;
    S7 v218 = v217;
    S7 v219 = v80.m1;
    float v220 = v91.m2;
    float v221 = v80.m3;
    uint v222 = v218.m0;
    uint v223 = v219.m0;
    float v236 = v208.m0;
    float v237 = v208.m1;
    float2 v238 = float2(v236, v237);
    float v239 = reinterpret_cast<constant T224*>(textures)[v222].it.sample_compare(reinterpret_cast<constant T114*>(samplers)[v223].it, v238, v220, level(v221));
    *v213 = v239;
    return;
}
// main.numbers
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S20;
struct S22;
struct S25;
struct S26;
struct A58;
struct S62;
struct S75;
struct S121;
struct S146;
struct S7 {
    uint m0;
};
struct S20 {
    S7 m0;
    S7 m1;
    device S26* m2;
    const device S26* m3;
    device S22* m4;
    S7 m5;
    S7 m6;
    S7 m7;
    S7 m8;
    S7 m9;
    S7 m10;
    S7 m11;
    S7 m12;
};
struct S22 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S25 {
    float m0;
    float m1;
    float m2;
};
struct S26 {
    S7 m0;
    S7 m1;
    S25 m2;
    float m3;
};
struct A58 {
    uint at[3];
};
struct S62 {
    A58 m0;
    A58 m1;
    A58 m2;
    uint m3;
};
struct S75 {
    uint m0;
    uint m1;
};
struct S121 {
    uint m0;
    uint m1;
    uint m2;
    uint m3;
};
struct S146 {
    int m0;
    int m1;
    int m2;
    int m3;
};
static_assert(sizeof(S22) == 16, "it lies as the program has it");
static_assert(sizeof(S26) == 24, "it lies as the program has it");
static_assert(sizeof(S26) == 24, "it lies as the program has it");
struct T84 { texture2d<uint> it; };
struct T130 { texture2d<int> it; };
struct T158 { texture2d<uint, access::write> it; };
struct T183 { texture2d<float> it; };
struct T202 { texture2d<float, access::write> it; };
kernel void main0(
    constant S20& v33 [[buffer(0)]],
    uint3 v39 [[thread_position_in_grid]],
    uint3 v44 [[threadgroup_position_in_grid]],
    uint3 v49 [[thread_position_in_threadgroup]],
    uint v55 [[thread_index_in_threadgroup]],
    constant ulong* textures [[buffer(1)]]
) {
    A58 v66;
    A58 v72;
    constant S20* v36 = &v33;
    uint3 v40 = v39;
    uint v41 = v40[0];
    uint v42 = v40[1];
    uint v43 = v40[2];
    uint3 v45 = v44;
    uint v46 = v45[0];
    uint v47 = v45[1];
    uint v48 = v45[2];
    uint3 v50 = v49;
    uint v51 = v50[0];
    uint v52 = v50[1];
    uint v53 = v50[2];
    uint v56 = v55;
    A58 v59 = A58{{v41, v42, v43}};
    A58 v60 = A58{{v46, v47, v48}};
    A58 v61 = A58{{v51, v52, v53}};
    S62 v63 = S62{v59, v60, v61, v56};
    A58 v64 = v63.m0;
    v66 = v64;
    thread uint* v68 = &v66.at[0u];
    uint v69 = *v68;
    A58 v70 = v63.m0;
    v72 = v70;
    thread uint* v73 = &v72.at[1u];
    uint v74 = *v73;
    S75 v76 = S75{v69, v74};
    constant S7* v79 = &v36->m5;
    S7 v81 = *v79;
    S7 v82 = v81;
    uint v83 = v82.m0;
    uint2 v92 = uint2(reinterpret_cast<constant T84*>(textures)[v83].it.get_width(0u), reinterpret_cast<constant T84*>(textures)[v83].it.get_height(0u));
    uint v93 = v92[0];
    uint v94 = v92[1];
    S75 v95 = S75{v93, v94};
    uint v96 = v76.m0;
    uint v97 = v95.m0;
    bool v99 = v96 < v97;
    uint v100 = v76.m1;
    uint v101 = v95.m1;
    bool v102 = v100 < v101;
    bool v103 = v99 && v102;
    if (v103) {
        constant S7* v106 = &v36->m5;
        S7 v107 = *v106;
        S7 v108 = v107;
        uint v109 = v108.m0;
        uint v112 = v76.m0;
        uint v113 = v76.m1;
        uint2 v114 = uint2(v112, v113);
        uint4 v116 = reinterpret_cast<constant T84*>(textures)[v109].it.read(v114, 0u);
        uint v117 = v116[0];
        uint v118 = v116[1];
        uint v119 = v116[2];
        uint v120 = v116[3];
        S121 v122 = S121{v117, v118, v119, v120};
        constant S7* v125 = &v36->m6;
        S7 v126 = *v125;
        S7 v127 = v126;
        uint v128 = v127.m0;
        uint v137 = v76.m0;
        uint v138 = v76.m1;
        uint2 v139 = uint2(v137, v138);
        int4 v141 = reinterpret_cast<constant T130*>(textures)[v128].it.read(v139, 1u);
        int v142 = v141[0];
        int v143 = v141[1];
        int v144 = v141[2];
        int v145 = v141[3];
        S146 v147 = S146{v142, v143, v144, v145};
        constant S7* v150 = &v36->m8;
        S7 v151 = *v150;
        S7 v152 = v151;
        uint v153 = v122.m0;
        int v154 = v147.m1;
        uint v155 = as_type<uint>(v154);
        S121 v156 = S121{v153, v155, 0u, 1u};
        uint v157 = v152.m0;
        uint v165 = v76.m0;
        uint v166 = v76.m1;
        uint2 v167 = uint2(v165, v166);
        uint v168 = v156.m0;
        uint v169 = v156.m1;
        uint v170 = v156.m2;
        uint v171 = v156.m3;
        uint4 v172 = uint4(v168, v169, v170, v171);
        reinterpret_cast<constant T158*>(textures)[v157].it.write(v172, v167);
        constant S7* v175 = &v36->m7;
        S7 v176 = *v175;
        S7 v177 = v176;
        constant S7* v179 = &v36->m0;
        S7 v180 = *v179;
        S7 v181 = v180;
        uint v182 = v181.m0;
        uint v190 = v76.m0;
        uint v191 = v76.m1;
        uint2 v192 = uint2(v190, v191);
        float4 v194 = reinterpret_cast<constant T183*>(textures)[v182].it.read(v192, 0u);
        float v195 = v194[0];
        float v196 = v194[1];
        float v197 = v194[2];
        float v198 = v194[3];
        S22 v200 = S22{v195, v196, v197, v198};
        uint v201 = v177.m0;
        uint v209 = v76.m0;
        uint v210 = v76.m1;
        uint2 v211 = uint2(v209, v210);
        float v212 = v200.m0;
        float v213 = v200.m1;
        float v214 = v200.m2;
        float v215 = v200.m3;
        float4 v216 = float4(v212, v213, v214, v215);
        reinterpret_cast<constant T202*>(textures)[v201].it.write(v216, v211);
    }
    return;
}
// main.corner
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S16;
struct S29;
struct S30;
struct S33;
struct S34;
struct S52;
struct S66;
struct S69;
struct S71;
struct S16 {
    uint m0;
};
struct S29 {
    S16 m0;
    S16 m1;
    device S34* m2;
    const device S34* m3;
    device S30* m4;
    S16 m5;
    S16 m6;
    S16 m7;
    S16 m8;
    S16 m9;
    S16 m10;
    S16 m11;
    S16 m12;
};
struct S30 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S33 {
    float m0;
    float m1;
    float m2;
};
struct S34 {
    S16 m0;
    S16 m1;
    S33 m2;
    float m3;
};
struct S52 {
    uint m0;
    uint m1;
    uint m2;
};
struct S66 {
    float m0;
    float m1;
};
struct S69 {
    S66 m0;
    uint m1;
};
struct S71 {
    S30 m0;
    S69 m1;
};
static_assert(sizeof(S30) == 16, "it lies as the program has it");
static_assert(sizeof(S34) == 24, "it lies as the program has it");
static_assert(sizeof(S34) == 24, "it lies as the program has it");
struct Out {
    float4 v9 [[position]];
    float2 v12 [[user(locn0)]];
    uint v15 [[user(locn1)]];
};
vertex Out main0(
    constant S29& v41 [[buffer(0)]],
    uint v46 [[vertex_id]],
    uint v48 [[instance_id]],
    constant uint& v50 [[buffer(3)]]
) {
    Out out;
    constant S29* v44 = &v41;
    uint v47 = v46;
    uint v49 = v48;
    uint v51 = v50;
    S52 v53 = S52{v47, v49, v51};
    device S30* constant* v56 = &v44->m4;
    uint v57 = v53.m0;
    device S30* v58 = *v56;
    device S30* v60 = &v58[v57];
    S30 v62 = *v60;
    S30 v63 = v62;
    S66 v67 = S66{0.0f, 1.0f};
    uint v68 = v53.m1;
    S69 v70 = S69{v67, v68};
    S71 v72 = S71{v63, v70};
    S30 v73 = v72.m0;
    float v74 = v73.m0;
    float v75 = v73.m1;
    float v76 = v73.m2;
    float v77 = v73.m3;
    S69 v78 = v72.m1;
    S66 v79 = v78.m0;
    float v80 = v79.m0;
    float v81 = v79.m1;
    uint v82 = v78.m1;
    float4 v83 = float4(v74, v75, v76, v77);
    out.v9 = v83;
    float2 v84 = float2(v80, v81);
    out.v12 = v84;
    out.v15 = v82;
    return out;
}
// main.pixel
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S11;
struct S24;
struct S25;
struct S28;
struct S29;
struct S49;
struct S51;
struct S11 {
    uint m0;
};
struct S24 {
    S11 m0;
    S11 m1;
    device S29* m2;
    const device S29* m3;
    device S25* m4;
    S11 m5;
    S11 m6;
    S11 m7;
    S11 m8;
    S11 m9;
    S11 m10;
    S11 m11;
    S11 m12;
};
struct S25 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S28 {
    float m0;
    float m1;
    float m2;
};
struct S29 {
    S11 m0;
    S11 m1;
    S28 m2;
    float m3;
};
struct S49 {
    float m0;
    float m1;
};
struct S51 {
    S49 m0;
    uint m1;
};
static_assert(sizeof(S25) == 16, "it lies as the program has it");
static_assert(sizeof(S29) == 24, "it lies as the program has it");
static_assert(sizeof(S29) == 24, "it lies as the program has it");
struct T71 { texture2d<float> it; };
struct T78 { sampler it; };
struct Given {
    float2 v42 [[user(locn0)]];
    uint v47 [[user(locn1)]] [[flat]];
};
struct Out {
    float4 v9 [[color(0)]];
};
fragment Out main0(
    Given given [[stage_in]],
    constant S24& v36 [[buffer(0)]],
    constant ulong* textures [[buffer(1)]],
    constant ulong* samplers [[buffer(2)]]
) {
    Out out;
    constant S24* v39 = &v36;
    float2 v43 = given.v42;
    float v44 = v43[0];
    float v45 = v43[1];
    uint v48 = given.v47;
    S49 v50 = S49{v44, v45};
    S51 v52 = S51{v50, v48};
    uint v53 = v52.m1;
    bool v55 = v53 == 0u;
    if (v55) {
        constant S11* v59 = &v39->m0;
        S11 v61 = *v59;
        S11 v62 = v61;
        constant S11* v65 = &v39->m1;
        S11 v66 = *v65;
        S11 v67 = v66;
        S49 v68 = v52.m0;
        uint v69 = v62.m0;
        uint v70 = v67.m0;
        float v87 = v68.m0;
        float v88 = v68.m1;
        float2 v89 = float2(v87, v88);
        float4 v90 = reinterpret_cast<constant T71*>(textures)[v69].it.sample(reinterpret_cast<constant T78*>(samplers)[v70].it, v89);
        float v91 = v90[0];
        float v92 = v90[1];
        float v93 = v90[2];
        float v94 = v90[3];
        S25 v96 = S25{v91, v92, v93, v94};
        float v97 = v96.m0;
        float v98 = v96.m1;
        float v99 = v96.m2;
        float v100 = v96.m3;
        float4 v101 = float4(v97, v98, v99, v100);
        out.v9 = v101;
        return out;
    }
    uint v102 = v52.m1;
    S11 v103 = S11{v102};
    constant S11* v104 = &v39->m1;
    S11 v105 = *v104;
    S11 v106 = v105;
    S49 v107 = v52.m0;
    uint v108 = v103.m0;
    uint v109 = v106.m0;
    float v115 = v107.m0;
    float v116 = v107.m1;
    float2 v117 = float2(v115, v116);
    float4 v118 = reinterpret_cast<constant T71*>(textures)[v108].it.sample(reinterpret_cast<constant T78*>(samplers)[v109].it, v117);
    float v119 = v118[0];
    float v120 = v118[1];
    float v121 = v118[2];
    float v122 = v118[3];
    S25 v123 = S25{v119, v120, v121, v122};
    float v124 = v123.m0;
    float v125 = v123.m1;
    float v126 = v123.m2;
    float v127 = v123.m3;
    float4 v128 = float4(v124, v125, v126, v127);
    out.v9 = v128;
    return out;
}
