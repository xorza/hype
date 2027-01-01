// main.of_addresses
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S18;
struct S32;
struct S36;
struct S18 {
    uint m0;
    uint m1;
    const device uint* m2;
};
struct S32 {
    device uint* m0;
    const device S36* m1;
    uint m2;
    int m3;
    float m4;
    device ushort* m5;
};
struct S36 {
    uint m0;
    uint m1;
};
static_assert(sizeof(S18) == 16, "it lies as the program has it");
static_assert(sizeof(S36) == 8, "it lies as the program has it");
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
kernel void main0(
    constant S32& v43 [[buffer(0)]]
) {
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S18* v23 = reinterpret_cast<device S18*>(v15);
    device S18* v26 = &v23[0u];
    constant S32* v45 = &v43;
    device uint* constant* v47 = &v45->m0;
    constant uint* v50 = &v45->m2;
    uint v51 = *v50;
    device uint* v52 = *v47;
    ulong v53 = reinterpret_cast<ulong>(v52);
    const device uint* device* v57 = &v26->m2;
    const device uint* v58 = *v57;
    const device uint* v60 = &v58[v51];
    uint v61 = *v60;
    bool v63 = 4u < v61;
    bool v64 = !(v63);
    if (v64) {
        device uint* v67 = &v26->m0;
        *v67 = uint(f18);
        device uint* v68 = &v26->m1;
        uint v69 = 0u / 1u;
        uint v70 = 1u + v69;
        *v68 = v70;
    }
    uint v71 = v51 * 4u;
    ulong v72 = ulong(v71);
    ulong v73 = v53 + v72;
    device uint* v74 = reinterpret_cast<device uint*>(v73);
    device uint* v75 = &v74[0u];
    const device S36* constant* v77 = &v45->m1;
    constant uint* v78 = &v45->m2;
    uint v79 = *v78;
    uint v80 = v79 + 1u;
    const device S36* v81 = *v77;
    ulong v82 = reinterpret_cast<ulong>(v81);
    const device uint* device* v85 = &v26->m2;
    const device uint* v86 = *v85;
    const device uint* v87 = &v86[v80];
    uint v88 = *v87;
    bool v89 = 8u < v88;
    bool v90 = !(v89);
    if (v90) {
        device uint* v93 = &v26->m0;
        *v93 = uint(f18);
        device uint* v94 = &v26->m1;
        uint v95 = 2u / 1u;
        uint v96 = 3u + v95;
        *v94 = v96;
    }
    uint v97 = v80 * 8u;
    ulong v98 = ulong(v97);
    ulong v99 = v82 + v98;
    const device S36* v100 = reinterpret_cast<const device S36*>(v99);
    const device S36* v102 = &v100[0u];
    const device uint* v103 = &v102->m1;
    uint v104 = *v103;
    *v75 = v104;
    return;
}
// check 0: src/main.hype:92:5: index out of bounds: {0} of {1}
// check 1: src/main.hype:92:5: the address leads to no buffer that is there
// check 2: src/main.hype:92:23: index out of bounds: {0} of {1}
// check 3: src/main.hype:92:23: the address leads to no buffer that is there
// main.of_arrays
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S18;
struct S32;
struct S36;
struct A47;
struct A56;
struct S18 {
    uint m0;
    uint m1;
    const device uint* m2;
};
struct S32 {
    device uint* m0;
    const device S36* m1;
    uint m2;
    int m3;
    float m4;
    device ushort* m5;
};
struct S36 {
    uint m0;
    uint m1;
};
struct A47 {
    uint at[8];
};
struct A56 {
    uint at[3];
};
static_assert(sizeof(S18) == 16, "it lies as the program has it");
static_assert(sizeof(S36) == 8, "it lies as the program has it");
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
kernel void main0(
    constant S32& v43 [[buffer(0)]]
) {
    threadgroup A47 v49;
    A56 v59;
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S18* v23 = reinterpret_cast<device S18*>(v15);
    device S18* v26 = &v23[0u];
    constant S32* v45 = &v43;
    constant uint* v53 = &v45->m2;
    uint v54 = *v53;
    A56 v57 = A56{{1u, 2u, v54}};
    v59 = v57;
    constant uint* v60 = &v45->m2;
    uint v61 = *v60;
    bool v63 = v61 < 8u;
    bool v64 = !(v63);
    if (v64) {
        device uint* v68 = &v26->m0;
        *v68 = uint(f18);
        device uint* v69 = &v26->m1;
        uint v70 = v61 / 8u;
        uint v71 = 0u + v70;
        *v69 = v71;
    }
    uint v72 = v63 ? v61 : 0u;
    threadgroup uint* v74 = &v49.at[v72];
    constant uint* v75 = &v45->m2;
    uint v76 = *v75;
    bool v77 = v76 < 3u;
    bool v78 = !(v77);
    if (v78) {
        device uint* v81 = &v26->m0;
        *v81 = uint(f18);
        device uint* v82 = &v26->m1;
        uint v83 = v76 / 3u;
        uint v84 = 1u + v83;
        *v82 = v84;
    }
    uint v85 = v77 ? v76 : 0u;
    thread uint* v87 = &v59.at[v85];
    uint v88 = *v87;
    *v74 = v88;
    threadgroup uint* v90 = &v49.at[7u];
    thread uint* v91 = &v59.at[2u];
    uint v92 = *v91;
    *v90 = v92;
    return;
}
// check 0: src/main.hype:97:5: index out of bounds: {0} of {1}
// check 1: src/main.hype:97:22: index out of bounds: {0} of {1}
// main.of_integers
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S18;
struct S32;
struct S36;
struct S18 {
    uint m0;
    uint m1;
    const device uint* m2;
};
struct S32 {
    device uint* m0;
    const device S36* m1;
    uint m2;
    int m3;
    float m4;
    device ushort* m5;
};
struct S36 {
    uint m0;
    uint m1;
};
static_assert(sizeof(S18) == 16, "it lies as the program has it");
static_assert(sizeof(S36) == 8, "it lies as the program has it");
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
kernel void main0(
    constant S32& v43 [[buffer(0)]]
) {
    uint v65;
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S18* v23 = reinterpret_cast<device S18*>(v15);
    device S18* v26 = &v23[0u];
    constant S32* v45 = &v43;
    constant uint* v49 = &v45->m2;
    uint v50 = *v49;
    bool v53 = v50 != 0u;
    bool v54 = !(v53);
    if (v54) {
        device uint* v58 = &v26->m0;
        *v58 = uint(f18);
        device uint* v59 = &v26->m1;
        uint v60 = 0u / 0u;
        uint v61 = 0u + v60;
        *v59 = v61;
    }
    uint v62 = v53 ? v50 : 1u;
    uint v63 = 7u / v62;
    v65 = v63;
    constant uint* v66 = &v45->m2;
    uint v67 = *v66;
    uint v68 = v65;
    bool v69 = v67 != 0u;
    bool v70 = !(v69);
    if (v70) {
        device uint* v73 = &v26->m0;
        *v73 = uint(f18);
        device uint* v74 = &v26->m1;
        uint v75 = 0u / 0u;
        uint v76 = 1u + v75;
        *v74 = v76;
    }
    uint v77 = v69 ? v67 : 1u;
    uint v78 = v68 % v77;
    v65 = v78;
    uint v79 = v65;
    constant uint* v80 = &v45->m2;
    uint v81 = *v80;
    bool v83 = v81 < 32u;
    bool v84 = !(v83);
    if (v84) {
        device uint* v87 = &v26->m0;
        *v87 = uint(f18);
        device uint* v88 = &v26->m1;
        uint v89 = 0u / 0u;
        uint v90 = 2u + v89;
        *v88 = v90;
    }
    uint v91 = v83 ? v81 : 0u;
    uint v92 = v79 << v91;
    v65 = v92;
    constant uint* v93 = &v45->m2;
    uint v94 = *v93;
    uint v95 = v65;
    bool v96 = v94 < 32u;
    bool v98 = !(v96);
    if (v98) {
        device uint* v101 = &v26->m0;
        *v101 = uint(f18);
        device uint* v102 = &v26->m1;
        uint v103 = 0u / 0u;
        uint v104 = 3u + v103;
        *v102 = v104;
    }
    uint v105 = v96 ? v94 : 0u;
    uint v106 = v95 >> v105;
    v65 = v106;
    uint v107 = v65;
    uint v108 = v107 / 3u;
    uint v109 = v65;
    uint v111 = v109 % 5u;
    uint v112 = v108 + v111;
    uint v113 = v65;
    uint v115 = v113 << 31u;
    uint v116 = v112 + v115;
    v65 = v116;
    constant int* v118 = &v45->m3;
    int v119 = *v118;
    constant int* v120 = &v45->m3;
    int v121 = *v120;
    bool v124 = v121 != 0;
    bool v126 = !(v124);
    if (v126) {
        device uint* v129 = &v26->m0;
        *v129 = uint(f18);
        device uint* v130 = &v26->m1;
        uint v131 = 0u / 0u;
        uint v132 = 4u + v131;
        *v130 = v132;
    }
    int v133 = v124 ? v121 : 1;
    bool v136 = v119 == int(2147483648u);
    bool v137 = v133 == -1;
    bool v138 = v136 && v137;
    bool v139 = !(v138);
    bool v140 = !(v139);
    if (v140) {
        device uint* v143 = &v26->m0;
        *v143 = uint(f18);
        device uint* v144 = &v26->m1;
        uint v145 = 0u / 0u;
        uint v146 = 5u + v145;
        *v144 = v146;
    }
    int v147 = v139 ? v133 : 1;
    int v148 = v119 / v147;
    device uint* constant* v150 = &v45->m0;
    device uint* v151 = *v150;
    ulong v152 = reinterpret_cast<ulong>(v151);
    const device uint* device* v155 = &v26->m2;
    const device uint* v156 = *v155;
    const device uint* v157 = &v156[0u];
    uint v158 = *v157;
    bool v159 = 4u < v158;
    bool v160 = !(v159);
    if (v160) {
        device uint* v163 = &v26->m0;
        *v163 = uint(f18);
        device uint* v164 = &v26->m1;
        uint v165 = 6u / 1u;
        uint v166 = 7u + v165;
        *v164 = v166;
    }
    uint v167 = 0u * 4u;
    ulong v168 = ulong(v167);
    ulong v169 = v152 + v168;
    device uint* v170 = reinterpret_cast<device uint*>(v169);
    device uint* v171 = &v170[0u];
    uint v172 = v65;
    bool v173 = -1 != 0;
    bool v175 = !(v173);
    if (v175) {
        device uint* v178 = &v26->m0;
        *v178 = uint(f18);
        device uint* v179 = &v26->m1;
        uint v180 = 0u / 0u;
        uint v181 = 8u + v180;
        *v179 = v181;
    }
    int v182 = v173 ? -1 : 1;
    bool v183 = v148 == int(2147483648u);
    bool v184 = v182 == -1;
    bool v185 = v183 && v184;
    bool v186 = !(v185);
    bool v188 = !(v186);
    if (v188) {
        device uint* v191 = &v26->m0;
        *v191 = uint(f18);
        device uint* v192 = &v26->m1;
        uint v193 = 0u / 0u;
        uint v194 = 9u + v193;
        *v192 = v194;
    }
    int v195 = v186 ? v182 : 1;
    int v196 = v148 / v195;
    uint v197 = as_type<uint>(v196);
    uint v198 = v172 + v197;
    *v171 = v198;
    return;
}
// check 0: src/main.hype:103:13: division by zero
// check 1: src/main.hype:104:5: division by zero
// check 2: src/main.hype:105:9: integer overflow
// check 3: src/main.hype:106:5: integer overflow
// check 4: src/main.hype:108:13: division by zero
// check 5: src/main.hype:108:13: integer overflow
// check 6: src/main.hype:109:5: index out of bounds: {0} of {1}
// check 7: src/main.hype:109:5: the address leads to no buffer that is there
// check 8: src/main.hype:109:40: division by zero
// check 9: src/main.hype:109:40: integer overflow
// main.of_conversions
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S18;
struct S32;
struct S36;
struct S18 {
    uint m0;
    uint m1;
    const device uint* m2;
};
struct S32 {
    device uint* m0;
    const device S36* m1;
    uint m2;
    int m3;
    float m4;
    device ushort* m5;
};
struct S36 {
    uint m0;
    uint m1;
};
static_assert(sizeof(S18) == 16, "it lies as the program has it");
static_assert(sizeof(S36) == 8, "it lies as the program has it");
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
kernel void main0(
    constant S32& v43 [[buffer(0)]]
) {
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S18* v23 = reinterpret_cast<device S18*>(v15);
    device S18* v26 = &v23[0u];
    constant S32* v45 = &v43;
    constant uint* v48 = &v45->m2;
    uint v49 = *v48;
    int v51 = as_type<int>(v49);
    uint v52 = as_type<uint>(v51);
    bool v53 = v52 == v49;
    bool v55 = v51 >= 0;
    bool v56 = v53 && v55;
    bool v57 = !(v56);
    if (v57) {
        device uint* v61 = &v26->m0;
        *v61 = uint(f18);
        device uint* v63 = &v26->m1;
        uint v64 = 0u / 0u;
        uint v65 = 0u + v64;
        *v63 = v65;
    }
    uint v66 = v56 ? v49 : 0u;
    int v67 = as_type<int>(v66);
    constant int* v70 = &v45->m3;
    int v71 = *v70;
    uint v72 = as_type<uint>(v71);
    int v73 = as_type<int>(v72);
    bool v74 = v73 == v71;
    bool v75 = v71 >= 0;
    bool v76 = v74 && v75;
    bool v77 = !(v76);
    if (v77) {
        device uint* v80 = &v26->m0;
        *v80 = uint(f18);
        device uint* v81 = &v26->m1;
        uint v82 = 0u / 0u;
        uint v83 = 1u + v82;
        *v81 = v83;
    }
    int v84 = v76 ? v71 : 0;
    uint v85 = as_type<uint>(v84);
    device ushort* constant* v88 = &v45->m5;
    device ushort* v89 = *v88;
    ulong v90 = reinterpret_cast<ulong>(v89);
    const device uint* device* v92 = &v26->m2;
    const device uint* v93 = *v92;
    const device uint* v94 = &v93[0u];
    uint v95 = *v94;
    bool v96 = 2u < v95;
    bool v97 = !(v96);
    if (v97) {
        device uint* v100 = &v26->m0;
        *v100 = uint(f18);
        device uint* v101 = &v26->m1;
        uint v102 = 2u / 1u;
        uint v103 = 3u + v102;
        *v101 = v103;
    }
    uint v104 = 0u * 2u;
    ulong v105 = ulong(v104);
    ulong v106 = v90 + v105;
    device ushort* v107 = reinterpret_cast<device ushort*>(v106);
    device ushort* v109 = &v107[0u];
    constant uint* v110 = &v45->m2;
    uint v111 = *v110;
    ushort v112 = ushort(v111);
    uint v113 = uint(v112);
    bool v114 = v113 == v111;
    bool v116 = !(v114);
    if (v116) {
        device uint* v119 = &v26->m0;
        *v119 = uint(f18);
        device uint* v120 = &v26->m1;
        uint v121 = 0u / 0u;
        uint v122 = 4u + v121;
        *v120 = v122;
    }
    uint v123 = v114 ? v111 : 0u;
    ushort v124 = ushort(v123);
    *v109 = v124;
    constant float* v126 = &v45->m4;
    float v127 = *v126;
    float v128;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v128 = trunc(v127);
    }
    bool v131;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v131 = v128 >= -2147483600.0f;
    }
    bool v132;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v132 = v128 < 2147483600.0f;
    }
    bool v133 = v131 && v132;
    bool v135 = !(v133);
    if (v135) {
        device uint* v138 = &v26->m0;
        *v138 = uint(f18);
        device uint* v139 = &v26->m1;
        uint v140 = 0u / 0u;
        uint v141 = 5u + v140;
        *v139 = v141;
    }
    float v142 = v133 ? v127 : 0.0f;
    int v143 = int(v142);
    int v144 = int(uint(v143) + uint(v67));
    constant float* v145 = &v45->m4;
    float v146 = *v145;
    float v147;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v147 = trunc(v146);
    }
    bool v149;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v149 = v147 >= 0.0f;
    }
    bool v150;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v150 = v147 < 4294967300.0f;
    }
    bool v151 = v149 && v150;
    bool v153 = !(v151);
    if (v153) {
        device uint* v156 = &v26->m0;
        *v156 = uint(f18);
        device uint* v157 = &v26->m1;
        uint v158 = 0u / 0u;
        uint v159 = 6u + v158;
        *v157 = v159;
    }
    float v160 = v151 ? v146 : 0.0f;
    uint v161 = uint(v160);
    uint v162 = v161 + v85;
    constant uint* v163 = &v45->m2;
    uint v164 = *v163;
    ulong v165 = ulong(v164);
    device ushort* constant* v166 = &v45->m5;
    device ushort* v167 = *v166;
    ulong v168 = reinterpret_cast<ulong>(v167);
    const device uint* device* v171 = &v26->m2;
    const device uint* v172 = *v171;
    const device uint* v173 = &v172[1u];
    uint v174 = *v173;
    bool v175 = 2u < v174;
    bool v176 = !(v175);
    if (v176) {
        device uint* v179 = &v26->m0;
        *v179 = uint(f18);
        device uint* v180 = &v26->m1;
        uint v181 = 7u / 1u;
        uint v182 = 8u + v181;
        *v180 = v182;
    }
    uint v183 = 1u * 2u;
    ulong v184 = ulong(v183);
    ulong v185 = v168 + v184;
    device ushort* v186 = reinterpret_cast<device ushort*>(v185);
    device ushort* v187 = &v186[0u];
    ushort v188 = *v187;
    ulong v189 = ulong(v188);
    ulong v190 = v165 + v189;
    constant uint* v191 = &v45->m2;
    uint v192 = *v191;
    float v193 = float(v192);
    device uint* constant* v195 = &v45->m0;
    device uint* v196 = *v195;
    ulong v197 = reinterpret_cast<ulong>(v196);
    const device uint* device* v200 = &v26->m2;
    const device uint* v201 = *v200;
    const device uint* v202 = &v201[0u];
    uint v203 = *v202;
    bool v204 = 4u < v203;
    bool v205 = !(v204);
    if (v205) {
        device uint* v208 = &v26->m0;
        *v208 = uint(f18);
        device uint* v209 = &v26->m1;
        uint v210 = 9u / 1u;
        uint v211 = 10u + v210;
        *v209 = v211;
    }
    uint v212 = 0u * 4u;
    ulong v213 = ulong(v212);
    ulong v214 = v197 + v213;
    device uint* v215 = reinterpret_cast<device uint*>(v214);
    device uint* v216 = &v215[0u];
    uint v217 = as_type<uint>(v144);
    uint v218 = v162 + v217;
    uint v219 = uint(v190);
    uint v220 = v218 + v219;
    constant int* v221 = &v45->m3;
    int v222 = *v221;
    uint v223 = as_type<uint>(v222);
    uint v224 = v220 + v223;
    *v216 = v224;
    bool v226 = v193 < 9.0f;
    bool v228 = !(v226);
    if (v228) {
        device uint* v231 = &v26->m0;
        *v231 = uint(f18);
        device uint* v232 = &v26->m1;
        uint v233 = 0u / 0u;
        uint v234 = 11u + v233;
        *v232 = v234;
    }
    return;
}
// check 0: src/main.hype:113:18: integer overflow
// check 1: src/main.hype:114:20: integer overflow
// check 2: src/main.hype:115:5: index out of bounds: {0} of {1}
// check 3: src/main.hype:115:5: the address leads to no buffer that is there
// check 4: src/main.hype:115:22: integer overflow
// check 5: src/main.hype:116:17: integer overflow
// check 6: src/main.hype:117:16: integer overflow
// check 7: src/main.hype:118:44: index out of bounds: {0} of {1}
// check 8: src/main.hype:118:44: the address leads to no buffer that is there
// check 9: src/main.hype:120:5: index out of bounds: {0} of {1}
// check 10: src/main.hype:120:5: the address leads to no buffer that is there
// check 11: src/main.hype:124:5: assertion failed
// main.of_halves
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S18;
struct S32;
struct S36;
struct S18 {
    uint m0;
    uint m1;
    const device uint* m2;
};
struct S32 {
    device uint* m0;
    const device S36* m1;
    uint m2;
    int m3;
    float m4;
    device ushort* m5;
};
struct S36 {
    uint m0;
    uint m1;
};
static_assert(sizeof(S18) == 16, "it lies as the program has it");
static_assert(sizeof(S36) == 8, "it lies as the program has it");
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
kernel void main0(
    constant S32& v43 [[buffer(0)]]
) {
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S18* v23 = reinterpret_cast<device S18*>(v15);
    device S18* v26 = &v23[0u];
    constant S32* v45 = &v43;
    constant float* v48 = &v45->m4;
    float v49 = *v48;
    float v53;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v53 = fabs(v49);
    }
    bool v54;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v54 = v53 >= 65520.0f;
    }
    bool v55;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v55 = v53 < as_type<float>(2139095040u);
    }
    bool v56 = v54 && v55;
    bool v57 = !(v56);
    bool v59 = !(v57);
    if (v59) {
        device uint* v63 = &v26->m0;
        *v63 = uint(f18);
        device uint* v65 = &v26->m1;
        uint v66 = 0u / 0u;
        uint v67 = 0u + v66;
        *v65 = v67;
    }
    float v68 = v57 ? v49 : 0.0f;
    half v70 = half(v68);
    constant int* v73 = &v45->m3;
    int v74 = *v73;
    float v75 = float(v74);
    float v76;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v76 = fabs(v75);
    }
    bool v77;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v77 = v76 >= 65520.0f;
    }
    bool v78;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v78 = v76 < as_type<float>(2139095040u);
    }
    bool v79 = v77 && v78;
    bool v80 = !(v79);
    bool v82 = !(v80);
    if (v82) {
        device uint* v85 = &v26->m0;
        *v85 = uint(f18);
        device uint* v86 = &v26->m1;
        uint v87 = 0u / 0u;
        uint v88 = 1u + v87;
        *v86 = v88;
    }
    int v89 = v80 ? v74 : 0;
    half v90 = half(v89);
    device uint* constant* v92 = &v45->m0;
    device uint* v93 = *v92;
    ulong v94 = reinterpret_cast<ulong>(v93);
    const device uint* device* v97 = &v26->m2;
    const device uint* v98 = *v97;
    const device uint* v99 = &v98[0u];
    uint v100 = *v99;
    bool v101 = 4u < v100;
    bool v102 = !(v101);
    if (v102) {
        device uint* v105 = &v26->m0;
        *v105 = uint(f18);
        device uint* v106 = &v26->m1;
        uint v107 = 2u / 1u;
        uint v108 = 3u + v107;
        *v106 = v108;
    }
    uint v109 = 0u * 4u;
    ulong v110 = ulong(v109);
    ulong v111 = v94 + v110;
    device uint* v112 = reinterpret_cast<device uint*>(v111);
    device uint* v113 = &v112[0u];
    float v114 = float(v70);
    float v115;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v115 = trunc(v114);
    }
    bool v118;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v118 = v115 >= -128.0f;
    }
    bool v119;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v119 = v115 < 128.0f;
    }
    bool v120 = v118 && v119;
    bool v122 = !(v120);
    if (v122) {
        device uint* v125 = &v26->m0;
        *v125 = uint(f18);
        device uint* v126 = &v26->m1;
        uint v127 = 0u / 0u;
        uint v128 = 4u + v127;
        *v126 = v128;
    }
    half v129 = v120 ? v70 : as_type<half>(ushort(0));
    char v131 = char(v129);
    float v132 = float(v90);
    float v133;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v133 = trunc(v132);
    }
    bool v134;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v134 = v133 >= -128.0f;
    }
    bool v135;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v135 = v133 < 128.0f;
    }
    bool v136 = v134 && v135;
    bool v138 = !(v136);
    if (v138) {
        device uint* v141 = &v26->m0;
        *v141 = uint(f18);
        device uint* v142 = &v26->m1;
        uint v143 = 0u / 0u;
        uint v144 = 5u + v143;
        *v142 = v144;
    }
    half v145 = v136 ? v90 : as_type<half>(ushort(0));
    char v146 = char(v145);
    bool v147 = v131 < v146;
    uint v151;
    if (v147) {
        v151 = 1u;
    } else {
        v151 = 0u;
    }
    *v113 = v151;
    return;
}
// check 0: src/main.hype:128:20: integer overflow
// check 1: src/main.hype:129:18: integer overflow
// check 2: src/main.hype:130:5: index out of bounds: {0} of {1}
// check 3: src/main.hype:130:5: the address leads to no buffer that is there
// check 4: src/main.hype:130:21: integer overflow
// check 5: src/main.hype:130:41: integer overflow
// main.of_textures
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S18;
struct S27;
struct S30;
struct S32;
struct S51;
struct S120;
struct S18 {
    uint m0;
    uint m1;
    const device uint* m2;
};
struct S27 {
    uint m0;
};
struct S30 {
    S27 m0;
    S27 m1;
    S27 m2;
    device S32* m3;
};
struct S32 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S51 {
    float m0;
    float m1;
};
struct S120 {
    uint m0;
    uint m1;
};
static_assert(sizeof(S18) == 16, "it lies as the program has it");
static_assert(sizeof(S32) == 16, "it lies as the program has it");
struct T89 { texture2d<float> it; };
struct T96 { sampler it; };
struct T137 { texture2d<float, access::write> it; };
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
kernel void main0(
    constant S30& v37 [[buffer(0)]],
    constant ulong* textures [[buffer(1)]],
    constant ulong* samplers [[buffer(2)]]
) {
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S18* v23 = reinterpret_cast<device S18*>(v15);
    device S18* v26 = &v23[0u];
    constant S30* v39 = &v37;
    constant S27* v41 = &v39->m0;
    S27 v43 = *v41;
    S27 v44 = v43;
    constant S27* v47 = &v39->m2;
    S27 v48 = *v47;
    S27 v49 = v48;
    S51 v52 = S51{0.5f, 0.5f};
    uint v54 = v44.m0;
    uint v55 = v49.m0;
    const device uint* device* v57 = &v26->m2;
    const device uint* v58 = *v57;
    const device uint* v60 = &v58[0u];
    uint v61 = *v60;
    bool v63 = v54 < v61;
    bool v65 = !(v63);
    if (v65) {
        device uint* v68 = &v26->m0;
        *v68 = uint(f18);
        device uint* v69 = &v26->m1;
        uint v70 = v54 / 1u;
        uint v71 = 0u + v70;
        *v69 = v71;
    }
    const device uint* device* v72 = &v26->m2;
    const device uint* v73 = *v72;
    const device uint* v74 = &v73[2u];
    uint v75 = *v74;
    bool v76 = v55 < v75;
    bool v77 = !(v76);
    if (v77) {
        device uint* v80 = &v26->m0;
        *v80 = uint(f18);
        device uint* v81 = &v26->m1;
        uint v82 = v55 / 1u;
        uint v83 = 1u + v82;
        *v81 = v83;
    }
    bool v84 = v63 && v76;
    S32 v86 = S32{0.0f, 0.0f, 0.0f, 0.0f};
    S32 v116;
    if (v84) {
        float v106 = v52.m0;
        float v107 = v52.m1;
        float2 v108 = float2(v106, v107);
        float4 v110 = reinterpret_cast<constant T89*>(textures)[v54].it.sample(reinterpret_cast<constant T96*>(samplers)[v55].it, v108, level(0.0f));
        float v111 = v110[0];
        float v112 = v110[1];
        float v113 = v110[2];
        float v114 = v110[3];
        S32 v115 = S32{v111, v112, v113, v114};
        v116 = v115;
    } else {
        v116 = v86;
    }
    constant S27* v117 = &v39->m1;
    S27 v118 = *v117;
    S27 v119 = v118;
    S120 v121 = S120{1u, 2u};
    uint v122 = v119.m0;
    const device uint* device* v123 = &v26->m2;
    const device uint* v124 = *v123;
    const device uint* v125 = &v124[1u];
    uint v126 = *v125;
    bool v127 = v122 < v126;
    bool v128 = !(v127);
    if (v128) {
        device uint* v131 = &v26->m0;
        *v131 = uint(f18);
        device uint* v132 = &v26->m1;
        uint v133 = v122 / 1u;
        uint v134 = 2u + v133;
        *v132 = v134;
    }
    if (v127) {
        uint v145 = v121.m0;
        uint v146 = v121.m1;
        uint2 v147 = uint2(v145, v146);
        float v148 = v116.m0;
        float v149 = v116.m1;
        float v150 = v116.m2;
        float v151 = v116.m3;
        float4 v152 = float4(v148, v149, v150, v151);
        reinterpret_cast<constant T137*>(textures)[v122].it.write(v152, v147);
    }
    device S32* constant* v155 = &v39->m3;
    device S32* v156 = *v155;
    ulong v157 = reinterpret_cast<ulong>(v156);
    const device uint* device* v160 = &v26->m2;
    const device uint* v161 = *v160;
    const device uint* v162 = &v161[0u];
    uint v163 = *v162;
    bool v164 = 16u < v163;
    bool v165 = !(v164);
    if (v165) {
        device uint* v168 = &v26->m0;
        *v168 = uint(f18);
        device uint* v169 = &v26->m1;
        uint v170 = 3u / 1u;
        uint v171 = 4u + v170;
        *v169 = v171;
    }
    uint v172 = 0u * 16u;
    ulong v173 = ulong(v172);
    ulong v174 = v157 + v173;
    device S32* v175 = reinterpret_cast<device S32*>(v174);
    device S32* v177 = &v175[0u];
    S32 v178 = v116;
    *v177 = v178;
    return;
}
// check 0: src/main.hype:154:17: there is no texture at {0}
// check 1: src/main.hype:154:17: there is no sampler at {0}
// check 2: src/main.hype:155:5: there is no texture to write to at {0}
// check 3: src/main.hype:156:5: index out of bounds: {0} of {1}
// check 4: src/main.hype:156:5: the address leads to no buffer that is there
// main.of_corners
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S18;
struct S34;
struct S35;
struct S50;
struct S85;
struct S87;
struct S18 {
    uint m0;
    uint m1;
    const device uint* m2;
};
struct S34 {
    const device S35* m0;
    const device S35* m1;
};
struct S35 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S50 {
    uint m0;
    uint m1;
    uint m2;
};
struct S85 {
    float m0;
};
struct S87 {
    S35 m0;
    S85 m1;
};
static_assert(sizeof(S18) == 16, "it lies as the program has it");
static_assert(sizeof(S35) == 16, "it lies as the program has it");
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
struct Out {
    float4 v30 [[position]];
    float v32 [[user(locn0)]];
};
vertex Out main0(
    constant S34& v40 [[buffer(0)]],
    uint v44 [[vertex_id]],
    uint v46 [[instance_id]],
    constant uint& v48 [[buffer(3)]]
) {
    Out out;
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S18* v23 = reinterpret_cast<device S18*>(v15);
    device S18* v26 = &v23[0u];
    constant S34* v42 = &v40;
    uint v45 = v44;
    uint v47 = v46;
    uint v49 = v48;
    S50 v51 = S50{v45, v47, v49};
    const device S35* constant* v53 = &v42->m0;
    uint v54 = v51.m0;
    const device S35* v55 = *v53;
    ulong v56 = reinterpret_cast<ulong>(v55);
    const device uint* device* v61 = &v26->m2;
    const device uint* v62 = *v61;
    const device uint* v64 = &v62[v54];
    uint v65 = *v64;
    bool v67 = 16u < v65;
    bool v68 = !(v67);
    if (v68) {
        device uint* v71 = &v26->m0;
        *v71 = uint(f18);
        device uint* v72 = &v26->m1;
        uint v73 = 0u / 1u;
        uint v74 = 1u + v73;
        *v72 = v74;
    }
    uint v75 = v54 * 16u;
    ulong v76 = ulong(v75);
    ulong v77 = v56 + v76;
    const device S35* v78 = reinterpret_cast<const device S35*>(v77);
    const device S35* v80 = &v78[0u];
    S35 v82 = *v80;
    S35 v83 = v82;
    S85 v86 = S85{1.0f};
    S87 v88 = S87{v83, v86};
    S35 v89 = v88.m0;
    float v90 = v89.m0;
    float v91 = v89.m1;
    float v92 = v89.m2;
    float v93 = v89.m3;
    S85 v94 = v88.m1;
    float v95 = v94.m0;
    float4 v96 = float4(v90, v91, v92, v93);
    out.v30 = v96;
    out.v32 = v95;
    return out;
}
// check 0: src/main.hype:164:19: index out of bounds: {0} of {1}
// check 1: src/main.hype:164:19: the address leads to no buffer that is there
// main.of_pixels
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S18;
struct S32;
struct S33;
struct S44;
struct S18 {
    uint m0;
    uint m1;
    const device uint* m2;
};
struct S32 {
    const device S33* m0;
    const device S33* m1;
};
struct S33 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S44 {
    float m0;
};
static_assert(sizeof(S18) == 16, "it lies as the program has it");
static_assert(sizeof(S33) == 16, "it lies as the program has it");
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
struct Given {
    float v42 [[user(locn0)]];
};
struct Out {
    float4 v30 [[color(0)]];
};
fragment Out main0(
    Given given [[stage_in]],
    constant S32& v38 [[buffer(0)]]
) {
    Out out;
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S18* v23 = reinterpret_cast<device S18*>(v15);
    device S18* v26 = &v23[0u];
    constant S32* v40 = &v38;
    float v43 = given.v42;
    S44 v45 = S44{v43};
    const device S33* constant* v48 = &v40->m1;
    float v49 = v45.m0;
    float v51;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v51 = trunc(v49);
    }
    bool v54;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v54 = v51 >= 0.0f;
    }
    bool v55;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v55 = v51 < 4294967300.0f;
    }
    bool v56 = v54 && v55;
    bool v57 = !(v56);
    if (v57) {
        device uint* v61 = &v26->m0;
        *v61 = uint(f18);
        device uint* v62 = &v26->m1;
        uint v63 = 0u / 0u;
        uint v64 = 0u + v63;
        *v62 = v64;
    }
    float v65 = v56 ? v49 : 0.0f;
    uint v66 = uint(v65);
    const device S33* v67 = *v48;
    ulong v68 = reinterpret_cast<ulong>(v67);
    const device uint* device* v72 = &v26->m2;
    const device uint* v73 = *v72;
    const device uint* v74 = &v73[v66];
    uint v75 = *v74;
    bool v76 = 16u < v75;
    bool v77 = !(v76);
    if (v77) {
        device uint* v80 = &v26->m0;
        *v80 = uint(f18);
        device uint* v81 = &v26->m1;
        uint v82 = 1u / 1u;
        uint v83 = 2u + v82;
        *v81 = v83;
    }
    uint v84 = v66 * 16u;
    ulong v85 = ulong(v84);
    ulong v86 = v68 + v85;
    const device S33* v87 = reinterpret_cast<const device S33*>(v86);
    const device S33* v89 = &v87[0u];
    S33 v91 = *v89;
    S33 v92 = v91;
    float v93 = v92.m0;
    float v94 = v92.m1;
    float v95 = v92.m2;
    float v96 = v92.m3;
    float4 v97 = float4(v93, v94, v95, v96);
    out.v30 = v97;
    return out;
}
// check 0: src/main.hype:168:17: integer overflow
// check 1: src/main.hype:168:5: index out of bounds: {0} of {1}
// check 2: src/main.hype:168:5: the address leads to no buffer that is there
