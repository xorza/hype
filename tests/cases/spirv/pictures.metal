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
struct S65;
struct S105;
struct S170;
struct S171;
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
struct S65 {
    float m0;
    float m1;
};
struct S105 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S170 {
    float m0;
    float m1;
    float m2;
};
struct S171 {
    S7 m0;
    S7 m1;
    S170 m2;
    float m3;
};
static_assert(sizeof(S171) == 24, "it lies as the program has it");
static_assert(sizeof(S105) == 16, "it lies as the program has it");
struct T79 { texture2d<float> it; };
struct T86 { sampler it; };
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
    S58 v61;
    S105 v108;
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
    v61 = v59;
    S65 v66 = S65{0.5f, 0.25f};
    constant S7* v68 = &v27->m0;
    S7 v69 = *v68;
    S7 v70 = v69;
    constant S7* v73 = &v27->m1;
    S7 v74 = *v73;
    S7 v75 = v74;
    uint v77 = v70.m0;
    uint v78 = v75.m0;
    float v96 = v66.m0;
    float v97 = v66.m1;
    float2 v98 = float2(v96, v97);
    float4 v100 = reinterpret_cast<constant T79*>(textures)[v77].it.sample(reinterpret_cast<constant T86*>(samplers)[v78].it, v98, level(0.0f));
    float v101 = v100[0];
    float v102 = v100[1];
    float v103 = v100[2];
    float v104 = v100[3];
    S105 v106 = S105{v101, v102, v103, v104};
    v108 = v106;
    thread float* v110 = &v108.m0;
    constant S7* v111 = &v27->m0;
    constant uint* v113 = &v111->m0;
    uint v114 = *v113;
    uint v115 = v114 + 1u;
    S7 v116 = S7{v115};
    constant S7* v117 = &v27->m1;
    S7 v118 = *v117;
    S7 v119 = v118;
    uint v120 = v116.m0;
    uint v121 = v119.m0;
    float v127 = v66.m0;
    float v128 = v66.m1;
    float2 v129 = float2(v127, v128);
    float4 v130 = reinterpret_cast<constant T79*>(textures)[v120].it.sample(reinterpret_cast<constant T86*>(samplers)[v121].it, v129, level(0.0f));
    float v131 = v130[0];
    float v132 = v130[1];
    float v133 = v130[2];
    float v134 = v130[3];
    S105 v135 = S105{v131, v132, v133, v134};
    float v136 = v135.m0;
    float v137 = *v110;
    float v138 = v137 + v136;
    *v110 = v138;
    thread float* v139 = &v108.m1;
    S7 v140 = v32.m0;
    uint v141 = v140.m0;
    S7 v142 = S7{v141};
    S7 v143 = S7{3u};
    uint v144 = v142.m0;
    uint v145 = v143.m0;
    float v151 = v66.m0;
    float v152 = v66.m1;
    float2 v153 = float2(v151, v152);
    float4 v154 = reinterpret_cast<constant T79*>(textures)[v144].it.sample(reinterpret_cast<constant T86*>(samplers)[v145].it, v153, level(0.0f));
    float v155 = v154[0];
    float v156 = v154[1];
    float v157 = v154[2];
    float v158 = v154[3];
    S105 v159 = S105{v155, v156, v157, v158};
    float v160 = v159.m1;
    float v161 = *v139;
    float v162 = v161 + v160;
    *v139 = v162;
    constant S10* v164 = &v27->m3;
    S7 v165 = v32.m0;
    uint v166 = v165.m0;
    constant ulong* v168 = &v164->m0;
    ulong v169 = *v168;
    const device S171* v175 = reinterpret_cast<const device S171*>(v169);
    const device S171* v177 = &v175[v166];
    S171 v180 = *v177;
    S171 v181 = v180;
    thread float* v183 = &v108.m2;
    S7 v184 = v181.m0;
    S7 v185 = v181.m1;
    uint v186 = v184.m0;
    uint v187 = v185.m0;
    float v193 = v66.m0;
    float v194 = v66.m1;
    float2 v195 = float2(v193, v194);
    float v196 = v66.m0;
    float v197 = v66.m1;
    float2 v198 = float2(v196, v197);
    float v199 = v66.m0;
    float v200 = v66.m1;
    float2 v201 = float2(v199, v200);
    float4 v202 = reinterpret_cast<constant T79*>(textures)[v186].it.sample(reinterpret_cast<constant T86*>(samplers)[v187].it, v195, gradient2d(v198, v201));
    float v203 = v202[0];
    float v204 = v202[1];
    float v205 = v202[2];
    float v206 = v202[3];
    S105 v207 = S105{v203, v204, v205, v206};
    float v208 = v207.m2;
    float v209 = *v183;
    float v210 = v209 + v208;
    *v183 = v210;
    constant S10* v213 = &v27->m4;
    thread A54* v215 = &v61.m0;
    thread uint* v217 = &v215->at[0u];
    uint v218 = *v217;
    constant ulong* v219 = &v213->m0;
    ulong v220 = *v219;
    device S105* v225 = reinterpret_cast<device S105*>(v220);
    device S105* v227 = &v225[v218];
    S105 v228 = v108;
    S105 v229 = v228;
    *v227 = v229;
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
struct S64;
struct S65;
struct S81;
struct S118;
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
struct S64 {
    float m0;
    float m1;
    float m2;
};
struct S65 {
    S7 m0;
    S7 m1;
    S64 m2;
    float m3;
};
struct S81 {
    float m0;
    float m1;
};
struct S118 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S232 {
    uint m0;
    uint m1;
};
static_assert(sizeof(S65) == 24, "it lies as the program has it");
static_assert(sizeof(S65) == 24, "it lies as the program has it");
struct T92 { texture2d<float> it; };
struct T99 { sampler it; };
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
    S53 v56;
    S118 v121;
    uint v191;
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
    v56 = v54;
    constant S10* v59 = &v27->m2;
    constant ulong* v61 = &v59->m0;
    ulong v62 = *v61;
    device S65* v69 = reinterpret_cast<device S65*>(v62);
    device S65* v71 = &v69[0u];
    S65 v75 = *v71;
    S65 v76 = v75;
    S64 v77 = v76.m2;
    float v78 = v77.m0;
    S64 v79 = v76.m2;
    float v80 = v79.m1;
    S81 v82 = S81{v78, v80};
    S7 v83 = v76.m0;
    constant S7* v86 = &v27->m1;
    S7 v87 = *v86;
    S7 v88 = v87;
    float v89 = v76.m3;
    uint v90 = v83.m0;
    uint v91 = v88.m0;
    float v109 = v82.m0;
    float v110 = v82.m1;
    float2 v111 = float2(v109, v110);
    float4 v113 = reinterpret_cast<constant T92*>(textures)[v90].it.sample(reinterpret_cast<constant T99*>(samplers)[v91].it, v111, level(v89));
    float v114 = v113[0];
    float v115 = v113[1];
    float v116 = v113[2];
    float v117 = v113[3];
    S118 v119 = S118{v114, v115, v116, v117};
    v121 = v119;
    thread float* v123 = &v121.m0;
    constant S7* v125 = &v27->m0;
    S7 v126 = *v125;
    S7 v127 = v126;
    S7 v128 = v76.m1;
    float v129 = v76.m3;
    uint v130 = v127.m0;
    uint v131 = v128.m0;
    float v137 = v82.m0;
    float v138 = v82.m1;
    float2 v139 = float2(v137, v138);
    float4 v140 = reinterpret_cast<constant T92*>(textures)[v130].it.sample(reinterpret_cast<constant T99*>(samplers)[v131].it, v139, level(v129));
    float v141 = v140[0];
    float v142 = v140[1];
    float v143 = v140[2];
    float v144 = v140[3];
    S118 v145 = S118{v141, v142, v143, v144};
    float v146 = v145.m0;
    float v147 = *v123;
    float v148 = v147 + v146;
    *v123 = v148;
    thread float* v149 = &v121.m1;
    constant S10* v151 = &v27->m3;
    thread A49* v153 = &v56.m0;
    thread uint* v155 = &v153->at[0u];
    uint v156 = *v155;
    constant ulong* v157 = &v151->m0;
    ulong v158 = *v157;
    const device S65* v162 = reinterpret_cast<const device S65*>(v158);
    const device S65* v163 = &v162[v156];
    const device S7* v165 = &v163->m0;
    S7 v166 = *v165;
    S7 v167 = v166;
    constant S7* v168 = &v27->m1;
    S7 v169 = *v168;
    S7 v170 = v169;
    float v171 = v76.m3;
    uint v172 = v167.m0;
    uint v173 = v170.m0;
    float v179 = v82.m0;
    float v180 = v82.m1;
    float2 v181 = float2(v179, v180);
    float4 v182 = reinterpret_cast<constant T92*>(textures)[v172].it.sample(reinterpret_cast<constant T99*>(samplers)[v173].it, v181, level(v171));
    float v183 = v182[0];
    float v184 = v182[1];
    float v185 = v182[2];
    float v186 = v182[3];
    S118 v187 = S118{v183, v184, v185, v186};
    float v188 = v187.m1;
    float v189 = *v149;
    float v190 = v189 + v188;
    *v149 = v190;
    v191 = 0u;
    while (true) {
        uint v196 = v191;
        bool v198 = v196 < 2u;
        if (!v198) {
            break;
        }
        thread float* v200 = &v121.m2;
        uint v201 = v191;
        S7 v202 = S7{v201};
        constant S7* v203 = &v27->m1;
        S7 v204 = *v203;
        S7 v205 = v204;
        uint v207 = v202.m0;
        uint v208 = v205.m0;
        float v214 = v82.m0;
        float v215 = v82.m1;
        float2 v216 = float2(v214, v215);
        float4 v217 = reinterpret_cast<constant T92*>(textures)[v207].it.sample(reinterpret_cast<constant T99*>(samplers)[v208].it, v216, level(0.0f));
        float v218 = v217[0];
        float v219 = v217[1];
        float v220 = v217[2];
        float v221 = v217[3];
        S118 v222 = S118{v218, v219, v220, v221};
        float v223 = v222.m2;
        float v224 = *v200;
        float v225 = v224 + v223;
        *v200 = v225;
        uint v226 = v191;
        uint v227 = v226 + 1u;
        v191 = v227;
    }
    thread A49* v228 = &v56.m0;
    thread uint* v229 = &v228->at[1u];
    uint v230 = *v229;
    S7 v231 = S7{v230};
    S232 v233 = S232{0u, 1u};
    S118 v234 = v121;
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
struct S69;
struct S70;
struct S98;
struct S218;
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
struct S69 {
    float m0;
    float m1;
    float m2;
};
struct S70 {
    S7 m0;
    S7 m1;
    S69 m2;
    float m3;
};
struct S98 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S218 {
    float m0;
    float m1;
};
static_assert(sizeof(S70) == 24, "it lies as the program has it");
static_assert(sizeof(S98) == 16, "it lies as the program has it");
struct T114 { texture2d_array<float> it; };
struct T121 { sampler it; };
struct T158 { texturecube<float> it; };
struct T194 { texture3d<float> it; };
struct T237 { depth2d<float> it; };
kernel void main0(
    constant S21& v24 [[buffer(0)]],
    uint3 v30 [[thread_position_in_grid]],
    uint3 v35 [[threadgroup_position_in_grid]],
    uint3 v40 [[thread_position_in_threadgroup]],
    uint v46 [[thread_index_in_threadgroup]],
    constant ulong* textures [[buffer(1)]],
    constant ulong* samplers [[buffer(2)]]
) {
    S53 v56;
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
    v56 = v54;
    constant S10* v59 = &v27->m2;
    thread A49* v61 = &v56.m0;
    thread uint* v63 = &v61->at[0u];
    uint v64 = *v63;
    constant ulong* v66 = &v59->m0;
    ulong v67 = *v66;
    device S70* v74 = reinterpret_cast<device S70*>(v67);
    device S70* v76 = &v74[v64];
    S70 v80 = *v76;
    S70 v81 = v80;
    S69 v82 = v81.m2;
    float v84 = v82.m0;
    float v85 = v82.m1;
    float v86 = v82.m2;
    float3 v87 = float3(v84, v85, v86);
    float3 v88 = fract(v87);
    float v89 = v88[0];
    float v90 = v88[1];
    float v91 = v88[2];
    S69 v92 = S69{v89, v90, v91};
    constant S10* v95 = &v27->m4;
    constant ulong* v96 = &v95->m0;
    ulong v97 = *v96;
    device S98* v102 = reinterpret_cast<device S98*>(v97);
    device S98* v104 = &v102[0u];
    constant S7* v107 = &v27->m9;
    S7 v108 = *v107;
    S7 v109 = v108;
    S7 v110 = v81.m1;
    float v111 = v81.m3;
    uint v112 = v109.m0;
    uint v113 = v110.m0;
    float v130 = v92.m0;
    float v131 = v92.m1;
    float v132 = v92.m2;
    float3 v133 = float3(v130, v131, v132);
    float4 v135 = reinterpret_cast<constant T114*>(textures)[v112].it.sample(reinterpret_cast<constant T121*>(samplers)[v113].it, v133.xy, uint(rint(v133.z)), level(v111));
    float v136 = v135[0];
    float v137 = v135[1];
    float v138 = v135[2];
    float v139 = v135[3];
    S98 v141 = S98{v136, v137, v138, v139};
    S98 v142 = v141;
    *v104 = v142;
    constant S10* v143 = &v27->m4;
    constant ulong* v145 = &v143->m0;
    ulong v146 = *v145;
    device S98* v147 = reinterpret_cast<device S98*>(v146);
    device S98* v148 = &v147[1u];
    constant S7* v151 = &v27->m10;
    S7 v152 = *v151;
    S7 v153 = v152;
    S7 v154 = v81.m1;
    float v155 = v81.m3;
    uint v156 = v153.m0;
    uint v157 = v154.m0;
    float v169 = v92.m0;
    float v170 = v92.m1;
    float v171 = v92.m2;
    float3 v172 = float3(v169, v170, v171);
    float4 v173 = reinterpret_cast<constant T158*>(textures)[v156].it.sample(reinterpret_cast<constant T121*>(samplers)[v157].it, v172, level(v155));
    float v174 = v173[0];
    float v175 = v173[1];
    float v176 = v173[2];
    float v177 = v173[3];
    S98 v178 = S98{v174, v175, v176, v177};
    S98 v179 = v178;
    *v148 = v179;
    constant S10* v180 = &v27->m4;
    constant ulong* v181 = &v180->m0;
    ulong v182 = *v181;
    device S98* v183 = reinterpret_cast<device S98*>(v182);
    device S98* v184 = &v183[2u];
    constant S7* v187 = &v27->m11;
    S7 v188 = *v187;
    S7 v189 = v188;
    S7 v190 = v81.m1;
    float v191 = v81.m3;
    uint v192 = v189.m0;
    uint v193 = v190.m0;
    float v205 = v92.m0;
    float v206 = v92.m1;
    float v207 = v92.m2;
    float3 v208 = float3(v205, v206, v207);
    float4 v209 = reinterpret_cast<constant T194*>(textures)[v192].it.sample(reinterpret_cast<constant T121*>(samplers)[v193].it, v208, level(v191));
    float v210 = v209[0];
    float v211 = v209[1];
    float v212 = v209[2];
    float v213 = v209[3];
    S98 v214 = S98{v210, v211, v212, v213};
    S98 v215 = v214;
    *v184 = v215;
    float v216 = v92.m0;
    float v217 = v92.m1;
    S218 v219 = S218{v216, v217};
    constant S10* v220 = &v27->m4;
    constant ulong* v221 = &v220->m0;
    ulong v222 = *v221;
    device S98* v223 = reinterpret_cast<device S98*>(v222);
    device S98* v224 = &v223[3u];
    device float* v226 = &v224->m0;
    constant S7* v229 = &v27->m12;
    S7 v230 = *v229;
    S7 v231 = v230;
    S7 v232 = v81.m1;
    float v233 = v92.m2;
    float v234 = v81.m3;
    uint v235 = v231.m0;
    uint v236 = v232.m0;
    float v249 = v219.m0;
    float v250 = v219.m1;
    float2 v251 = float2(v249, v250);
    float v252 = reinterpret_cast<constant T237*>(textures)[v235].it.sample_compare(reinterpret_cast<constant T121*>(samplers)[v236].it, v251, v233, level(v234));
    *v226 = v252;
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
    S53 v56;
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
    v56 = v54;
    thread A49* v58 = &v56.m0;
    thread uint* v60 = &v58->at[0u];
    uint v61 = *v60;
    thread A49* v62 = &v56.m0;
    thread uint* v64 = &v62->at[1u];
    uint v65 = *v64;
    S66 v67 = S66{v61, v65};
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
