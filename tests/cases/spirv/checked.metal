// main.of_addresses
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S16;
struct S17;
struct S30;
struct S104;
struct S16 {
    ulong m0;
};
struct S17 {
    uint m0;
    uint m1;
    S16 m2;
};
struct S30 {
    S16 m0;
    S16 m1;
    uint m2;
    int m3;
    float m4;
    S16 m5;
};
struct S104 {
    uint m0;
    uint m1;
};
static_assert(sizeof(S17) == 16, "it lies as the program has it");
static_assert(sizeof(S104) == 8, "it lies as the program has it");
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
kernel void main0(
    constant S30& v33 [[buffer(0)]]
) {
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S17* v21 = reinterpret_cast<device S17*>(v15);
    device S17* v24 = &v21[0u];
    constant S30* v35 = &v33;
    constant S16* v37 = &v35->m0;
    constant uint* v40 = &v35->m2;
    uint v41 = *v40;
    constant ulong* v43 = &v37->m0;
    ulong v44 = *v43;
    device S16* v48 = &v24->m2;
    S16 v50 = *v48;
    S16 v51 = v50;
    ulong v52 = v51.m0;
    const device uint* v56 = reinterpret_cast<const device uint*>(v52);
    const device uint* v58 = &v56[v41];
    uint v59 = *v58;
    bool v61 = 4u < v59;
    bool v62 = !(v61);
    if (v62) {
        device uint* v65 = &v24->m0;
        *v65 = uint(f18);
        device uint* v66 = &v24->m1;
        uint v67 = 0u / 1u;
        uint v68 = 1u + v67;
        *v66 = v68;
    }
    uint v69 = v41 * 4u;
    ulong v70 = ulong(v69);
    ulong v71 = v44 + v70;
    device uint* v75 = reinterpret_cast<device uint*>(v71);
    device uint* v76 = &v75[0u];
    constant S16* v78 = &v35->m1;
    constant uint* v79 = &v35->m2;
    uint v80 = *v79;
    uint v81 = v80 + 1u;
    constant ulong* v82 = &v78->m0;
    ulong v83 = *v82;
    device S16* v86 = &v24->m2;
    S16 v87 = *v86;
    S16 v88 = v87;
    ulong v89 = v88.m0;
    const device uint* v90 = reinterpret_cast<const device uint*>(v89);
    const device uint* v91 = &v90[v81];
    uint v92 = *v91;
    bool v93 = 8u < v92;
    bool v94 = !(v93);
    if (v94) {
        device uint* v97 = &v24->m0;
        *v97 = uint(f18);
        device uint* v98 = &v24->m1;
        uint v99 = 2u / 1u;
        uint v100 = 3u + v99;
        *v98 = v100;
    }
    uint v101 = v81 * 8u;
    ulong v102 = ulong(v101);
    ulong v103 = v83 + v102;
    const device S104* v108 = reinterpret_cast<const device S104*>(v103);
    const device S104* v110 = &v108[0u];
    const device uint* v111 = &v110->m1;
    uint v112 = *v111;
    *v76 = v112;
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
struct S16;
struct S17;
struct S30;
struct A37;
struct A46;
struct S16 {
    ulong m0;
};
struct S17 {
    uint m0;
    uint m1;
    S16 m2;
};
struct S30 {
    S16 m0;
    S16 m1;
    uint m2;
    int m3;
    float m4;
    S16 m5;
};
struct A37 {
    uint at[8];
};
struct A46 {
    uint at[3];
};
static_assert(sizeof(S17) == 16, "it lies as the program has it");
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
kernel void main0(
    constant S30& v33 [[buffer(0)]]
) {
    threadgroup A37 v39;
    A46 v49;
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S17* v21 = reinterpret_cast<device S17*>(v15);
    device S17* v24 = &v21[0u];
    constant S30* v35 = &v33;
    constant uint* v43 = &v35->m2;
    uint v44 = *v43;
    A46 v47 = A46{{1u, 2u, v44}};
    v49 = v47;
    constant uint* v50 = &v35->m2;
    uint v51 = *v50;
    bool v53 = v51 < 8u;
    bool v54 = !(v53);
    if (v54) {
        device uint* v58 = &v24->m0;
        *v58 = uint(f18);
        device uint* v59 = &v24->m1;
        uint v60 = v51 / 8u;
        uint v61 = 0u + v60;
        *v59 = v61;
    }
    uint v62 = v53 ? v51 : 0u;
    threadgroup uint* v64 = &v39.at[v62];
    constant uint* v65 = &v35->m2;
    uint v66 = *v65;
    bool v67 = v66 < 3u;
    bool v68 = !(v67);
    if (v68) {
        device uint* v71 = &v24->m0;
        *v71 = uint(f18);
        device uint* v72 = &v24->m1;
        uint v73 = v66 / 3u;
        uint v74 = 1u + v73;
        *v72 = v74;
    }
    uint v75 = v67 ? v66 : 0u;
    thread uint* v77 = &v49.at[v75];
    uint v78 = *v77;
    *v64 = v78;
    threadgroup uint* v80 = &v39.at[7u];
    thread uint* v81 = &v49.at[2u];
    uint v82 = *v81;
    *v80 = v82;
    return;
}
// check 0: src/main.hype:97:5: index out of bounds: {0} of {1}
// check 1: src/main.hype:97:22: index out of bounds: {0} of {1}
// main.of_integers
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S16;
struct S17;
struct S30;
struct S16 {
    ulong m0;
};
struct S17 {
    uint m0;
    uint m1;
    S16 m2;
};
struct S30 {
    S16 m0;
    S16 m1;
    uint m2;
    int m3;
    float m4;
    S16 m5;
};
static_assert(sizeof(S17) == 16, "it lies as the program has it");
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
kernel void main0(
    constant S30& v33 [[buffer(0)]]
) {
    uint v55;
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S17* v21 = reinterpret_cast<device S17*>(v15);
    device S17* v24 = &v21[0u];
    constant S30* v35 = &v33;
    constant uint* v39 = &v35->m2;
    uint v40 = *v39;
    bool v43 = v40 != 0u;
    bool v44 = !(v43);
    if (v44) {
        device uint* v48 = &v24->m0;
        *v48 = uint(f18);
        device uint* v49 = &v24->m1;
        uint v50 = 0u / 0u;
        uint v51 = 0u + v50;
        *v49 = v51;
    }
    uint v52 = v43 ? v40 : 1u;
    uint v53 = 7u / v52;
    v55 = v53;
    constant uint* v56 = &v35->m2;
    uint v57 = *v56;
    uint v58 = v55;
    bool v59 = v57 != 0u;
    bool v60 = !(v59);
    if (v60) {
        device uint* v63 = &v24->m0;
        *v63 = uint(f18);
        device uint* v64 = &v24->m1;
        uint v65 = 0u / 0u;
        uint v66 = 1u + v65;
        *v64 = v66;
    }
    uint v67 = v59 ? v57 : 1u;
    uint v68 = v58 % v67;
    v55 = v68;
    uint v69 = v55;
    constant uint* v70 = &v35->m2;
    uint v71 = *v70;
    bool v73 = v71 < 32u;
    bool v74 = !(v73);
    if (v74) {
        device uint* v77 = &v24->m0;
        *v77 = uint(f18);
        device uint* v78 = &v24->m1;
        uint v79 = 0u / 0u;
        uint v80 = 2u + v79;
        *v78 = v80;
    }
    uint v81 = v73 ? v71 : 0u;
    uint v82 = v69 << v81;
    v55 = v82;
    constant uint* v83 = &v35->m2;
    uint v84 = *v83;
    uint v85 = v55;
    bool v86 = v84 < 32u;
    bool v88 = !(v86);
    if (v88) {
        device uint* v91 = &v24->m0;
        *v91 = uint(f18);
        device uint* v92 = &v24->m1;
        uint v93 = 0u / 0u;
        uint v94 = 3u + v93;
        *v92 = v94;
    }
    uint v95 = v86 ? v84 : 0u;
    uint v96 = v85 >> v95;
    v55 = v96;
    uint v97 = v55;
    uint v98 = v97 / 3u;
    uint v99 = v55;
    uint v101 = v99 % 5u;
    uint v102 = v98 + v101;
    uint v103 = v55;
    uint v105 = v103 << 31u;
    uint v106 = v102 + v105;
    v55 = v106;
    constant int* v108 = &v35->m3;
    int v109 = *v108;
    constant int* v110 = &v35->m3;
    int v111 = *v110;
    bool v114 = v111 != 0;
    bool v116 = !(v114);
    if (v116) {
        device uint* v119 = &v24->m0;
        *v119 = uint(f18);
        device uint* v120 = &v24->m1;
        uint v121 = 0u / 0u;
        uint v122 = 4u + v121;
        *v120 = v122;
    }
    int v123 = v114 ? v111 : 1;
    bool v126 = v109 == int(2147483648u);
    bool v127 = v123 == -1;
    bool v128 = v126 && v127;
    bool v129 = !(v128);
    bool v130 = !(v129);
    if (v130) {
        device uint* v133 = &v24->m0;
        *v133 = uint(f18);
        device uint* v134 = &v24->m1;
        uint v135 = 0u / 0u;
        uint v136 = 5u + v135;
        *v134 = v136;
    }
    int v137 = v129 ? v123 : 1;
    int v138 = v109 / v137;
    constant S16* v140 = &v35->m0;
    constant ulong* v142 = &v140->m0;
    ulong v143 = *v142;
    device S16* v146 = &v24->m2;
    S16 v148 = *v146;
    S16 v149 = v148;
    ulong v150 = v149.m0;
    const device uint* v154 = reinterpret_cast<const device uint*>(v150);
    const device uint* v155 = &v154[0u];
    uint v156 = *v155;
    bool v157 = 4u < v156;
    bool v158 = !(v157);
    if (v158) {
        device uint* v161 = &v24->m0;
        *v161 = uint(f18);
        device uint* v162 = &v24->m1;
        uint v163 = 6u / 1u;
        uint v164 = 7u + v163;
        *v162 = v164;
    }
    uint v165 = 0u * 4u;
    ulong v166 = ulong(v165);
    ulong v167 = v143 + v166;
    device uint* v171 = reinterpret_cast<device uint*>(v167);
    device uint* v172 = &v171[0u];
    uint v173 = v55;
    bool v174 = -1 != 0;
    bool v176 = !(v174);
    if (v176) {
        device uint* v179 = &v24->m0;
        *v179 = uint(f18);
        device uint* v180 = &v24->m1;
        uint v181 = 0u / 0u;
        uint v182 = 8u + v181;
        *v180 = v182;
    }
    int v183 = v174 ? -1 : 1;
    bool v184 = v138 == int(2147483648u);
    bool v185 = v183 == -1;
    bool v186 = v184 && v185;
    bool v187 = !(v186);
    bool v189 = !(v187);
    if (v189) {
        device uint* v192 = &v24->m0;
        *v192 = uint(f18);
        device uint* v193 = &v24->m1;
        uint v194 = 0u / 0u;
        uint v195 = 9u + v194;
        *v193 = v195;
    }
    int v196 = v187 ? v183 : 1;
    int v197 = v138 / v196;
    uint v198 = as_type<uint>(v197);
    uint v199 = v173 + v198;
    *v172 = v199;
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
struct S16;
struct S17;
struct S30;
struct S16 {
    ulong m0;
};
struct S17 {
    uint m0;
    uint m1;
    S16 m2;
};
struct S30 {
    S16 m0;
    S16 m1;
    uint m2;
    int m3;
    float m4;
    S16 m5;
};
static_assert(sizeof(S17) == 16, "it lies as the program has it");
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
kernel void main0(
    constant S30& v33 [[buffer(0)]]
) {
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S17* v21 = reinterpret_cast<device S17*>(v15);
    device S17* v24 = &v21[0u];
    constant S30* v35 = &v33;
    constant uint* v38 = &v35->m2;
    uint v39 = *v38;
    int v41 = as_type<int>(v39);
    uint v42 = as_type<uint>(v41);
    bool v43 = v42 == v39;
    bool v45 = v41 >= 0;
    bool v46 = v43 && v45;
    bool v47 = !(v46);
    if (v47) {
        device uint* v51 = &v24->m0;
        *v51 = uint(f18);
        device uint* v53 = &v24->m1;
        uint v54 = 0u / 0u;
        uint v55 = 0u + v54;
        *v53 = v55;
    }
    uint v56 = v46 ? v39 : 0u;
    int v57 = as_type<int>(v56);
    constant int* v60 = &v35->m3;
    int v61 = *v60;
    uint v62 = as_type<uint>(v61);
    int v63 = as_type<int>(v62);
    bool v64 = v63 == v61;
    bool v65 = v61 >= 0;
    bool v66 = v64 && v65;
    bool v67 = !(v66);
    if (v67) {
        device uint* v70 = &v24->m0;
        *v70 = uint(f18);
        device uint* v71 = &v24->m1;
        uint v72 = 0u / 0u;
        uint v73 = 1u + v72;
        *v71 = v73;
    }
    int v74 = v66 ? v61 : 0;
    uint v75 = as_type<uint>(v74);
    constant S16* v78 = &v35->m5;
    constant ulong* v80 = &v78->m0;
    ulong v81 = *v80;
    device S16* v83 = &v24->m2;
    S16 v85 = *v83;
    S16 v86 = v85;
    ulong v87 = v86.m0;
    const device uint* v91 = reinterpret_cast<const device uint*>(v87);
    const device uint* v92 = &v91[0u];
    uint v93 = *v92;
    bool v94 = 2u < v93;
    bool v95 = !(v94);
    if (v95) {
        device uint* v98 = &v24->m0;
        *v98 = uint(f18);
        device uint* v99 = &v24->m1;
        uint v100 = 2u / 1u;
        uint v101 = 3u + v100;
        *v99 = v101;
    }
    uint v102 = 0u * 2u;
    ulong v103 = ulong(v102);
    ulong v104 = v81 + v103;
    device ushort* v109 = reinterpret_cast<device ushort*>(v104);
    device ushort* v111 = &v109[0u];
    constant uint* v112 = &v35->m2;
    uint v113 = *v112;
    ushort v114 = ushort(v113);
    uint v115 = uint(v114);
    bool v116 = v115 == v113;
    bool v118 = !(v116);
    if (v118) {
        device uint* v121 = &v24->m0;
        *v121 = uint(f18);
        device uint* v122 = &v24->m1;
        uint v123 = 0u / 0u;
        uint v124 = 4u + v123;
        *v122 = v124;
    }
    uint v125 = v116 ? v113 : 0u;
    ushort v126 = ushort(v125);
    *v111 = v126;
    constant float* v128 = &v35->m4;
    float v129 = *v128;
    float v130;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v130 = trunc(v129);
    }
    bool v133;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v133 = v130 >= -2147483600.0f;
    }
    bool v134;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v134 = v130 < 2147483600.0f;
    }
    bool v135 = v133 && v134;
    bool v137 = !(v135);
    if (v137) {
        device uint* v140 = &v24->m0;
        *v140 = uint(f18);
        device uint* v141 = &v24->m1;
        uint v142 = 0u / 0u;
        uint v143 = 5u + v142;
        *v141 = v143;
    }
    float v144 = v135 ? v129 : 0.0f;
    int v145 = int(v144);
    int v146 = int(uint(v145) + uint(v57));
    constant float* v147 = &v35->m4;
    float v148 = *v147;
    float v149;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v149 = trunc(v148);
    }
    bool v151;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v151 = v149 >= 0.0f;
    }
    bool v152;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v152 = v149 < 4294967300.0f;
    }
    bool v153 = v151 && v152;
    bool v155 = !(v153);
    if (v155) {
        device uint* v158 = &v24->m0;
        *v158 = uint(f18);
        device uint* v159 = &v24->m1;
        uint v160 = 0u / 0u;
        uint v161 = 6u + v160;
        *v159 = v161;
    }
    float v162 = v153 ? v148 : 0.0f;
    uint v163 = uint(v162);
    uint v164 = v163 + v75;
    constant uint* v165 = &v35->m2;
    uint v166 = *v165;
    ulong v167 = ulong(v166);
    constant S16* v168 = &v35->m5;
    constant ulong* v169 = &v168->m0;
    ulong v170 = *v169;
    device S16* v173 = &v24->m2;
    S16 v174 = *v173;
    S16 v175 = v174;
    ulong v176 = v175.m0;
    const device uint* v177 = reinterpret_cast<const device uint*>(v176);
    const device uint* v178 = &v177[1u];
    uint v179 = *v178;
    bool v180 = 2u < v179;
    bool v181 = !(v180);
    if (v181) {
        device uint* v184 = &v24->m0;
        *v184 = uint(f18);
        device uint* v185 = &v24->m1;
        uint v186 = 7u / 1u;
        uint v187 = 8u + v186;
        *v185 = v187;
    }
    uint v188 = 1u * 2u;
    ulong v189 = ulong(v188);
    ulong v190 = v170 + v189;
    device ushort* v191 = reinterpret_cast<device ushort*>(v190);
    device ushort* v192 = &v191[0u];
    ushort v193 = *v192;
    ulong v194 = ulong(v193);
    ulong v195 = v167 + v194;
    constant uint* v196 = &v35->m2;
    uint v197 = *v196;
    float v198 = float(v197);
    constant S16* v200 = &v35->m0;
    constant ulong* v201 = &v200->m0;
    ulong v202 = *v201;
    device S16* v205 = &v24->m2;
    S16 v206 = *v205;
    S16 v207 = v206;
    ulong v208 = v207.m0;
    const device uint* v209 = reinterpret_cast<const device uint*>(v208);
    const device uint* v210 = &v209[0u];
    uint v211 = *v210;
    bool v212 = 4u < v211;
    bool v213 = !(v212);
    if (v213) {
        device uint* v216 = &v24->m0;
        *v216 = uint(f18);
        device uint* v217 = &v24->m1;
        uint v218 = 9u / 1u;
        uint v219 = 10u + v218;
        *v217 = v219;
    }
    uint v220 = 0u * 4u;
    ulong v221 = ulong(v220);
    ulong v222 = v202 + v221;
    device uint* v226 = reinterpret_cast<device uint*>(v222);
    device uint* v227 = &v226[0u];
    uint v228 = as_type<uint>(v146);
    uint v229 = v164 + v228;
    uint v230 = uint(v195);
    uint v231 = v229 + v230;
    constant int* v232 = &v35->m3;
    int v233 = *v232;
    uint v234 = as_type<uint>(v233);
    uint v235 = v231 + v234;
    *v227 = v235;
    bool v237 = v198 < 9.0f;
    bool v239 = !(v237);
    if (v239) {
        device uint* v242 = &v24->m0;
        *v242 = uint(f18);
        device uint* v243 = &v24->m1;
        uint v244 = 0u / 0u;
        uint v245 = 11u + v244;
        *v243 = v245;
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
struct S16;
struct S17;
struct S30;
struct S16 {
    ulong m0;
};
struct S17 {
    uint m0;
    uint m1;
    S16 m2;
};
struct S30 {
    S16 m0;
    S16 m1;
    uint m2;
    int m3;
    float m4;
    S16 m5;
};
static_assert(sizeof(S17) == 16, "it lies as the program has it");
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
kernel void main0(
    constant S30& v33 [[buffer(0)]]
) {
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S17* v21 = reinterpret_cast<device S17*>(v15);
    device S17* v24 = &v21[0u];
    constant S30* v35 = &v33;
    constant float* v38 = &v35->m4;
    float v39 = *v38;
    float v43;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v43 = fabs(v39);
    }
    bool v44;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v44 = v43 >= 65520.0f;
    }
    bool v45;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v45 = v43 < as_type<float>(2139095040u);
    }
    bool v46 = v44 && v45;
    bool v47 = !(v46);
    bool v49 = !(v47);
    if (v49) {
        device uint* v53 = &v24->m0;
        *v53 = uint(f18);
        device uint* v55 = &v24->m1;
        uint v56 = 0u / 0u;
        uint v57 = 0u + v56;
        *v55 = v57;
    }
    float v58 = v47 ? v39 : 0.0f;
    half v60 = half(v58);
    constant int* v63 = &v35->m3;
    int v64 = *v63;
    float v65 = float(v64);
    float v66;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v66 = fabs(v65);
    }
    bool v67;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v67 = v66 >= 65520.0f;
    }
    bool v68;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v68 = v66 < as_type<float>(2139095040u);
    }
    bool v69 = v67 && v68;
    bool v70 = !(v69);
    bool v72 = !(v70);
    if (v72) {
        device uint* v75 = &v24->m0;
        *v75 = uint(f18);
        device uint* v76 = &v24->m1;
        uint v77 = 0u / 0u;
        uint v78 = 1u + v77;
        *v76 = v78;
    }
    int v79 = v70 ? v64 : 0;
    half v80 = half(v79);
    constant S16* v82 = &v35->m0;
    constant ulong* v84 = &v82->m0;
    ulong v85 = *v84;
    device S16* v88 = &v24->m2;
    S16 v90 = *v88;
    S16 v91 = v90;
    ulong v92 = v91.m0;
    const device uint* v96 = reinterpret_cast<const device uint*>(v92);
    const device uint* v97 = &v96[0u];
    uint v98 = *v97;
    bool v99 = 4u < v98;
    bool v100 = !(v99);
    if (v100) {
        device uint* v103 = &v24->m0;
        *v103 = uint(f18);
        device uint* v104 = &v24->m1;
        uint v105 = 2u / 1u;
        uint v106 = 3u + v105;
        *v104 = v106;
    }
    uint v107 = 0u * 4u;
    ulong v108 = ulong(v107);
    ulong v109 = v85 + v108;
    device uint* v113 = reinterpret_cast<device uint*>(v109);
    device uint* v114 = &v113[0u];
    float v115 = float(v60);
    float v116;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v116 = trunc(v115);
    }
    bool v119;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v119 = v116 >= -128.0f;
    }
    bool v120;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v120 = v116 < 128.0f;
    }
    bool v121 = v119 && v120;
    bool v123 = !(v121);
    if (v123) {
        device uint* v126 = &v24->m0;
        *v126 = uint(f18);
        device uint* v127 = &v24->m1;
        uint v128 = 0u / 0u;
        uint v129 = 4u + v128;
        *v127 = v129;
    }
    half v130 = v121 ? v60 : as_type<half>(ushort(0));
    char v132 = char(v130);
    float v133 = float(v80);
    float v134;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v134 = trunc(v133);
    }
    bool v135;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v135 = v134 >= -128.0f;
    }
    bool v136;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v136 = v134 < 128.0f;
    }
    bool v137 = v135 && v136;
    bool v139 = !(v137);
    if (v139) {
        device uint* v142 = &v24->m0;
        *v142 = uint(f18);
        device uint* v143 = &v24->m1;
        uint v144 = 0u / 0u;
        uint v145 = 5u + v144;
        *v143 = v145;
    }
    half v146 = v137 ? v80 : as_type<half>(ushort(0));
    char v147 = char(v146);
    bool v148 = v132 < v147;
    uint v152;
    if (v148) {
        v152 = 1u;
    } else {
        v152 = 0u;
    }
    *v114 = v152;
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
struct S16;
struct S17;
struct S25;
struct S28;
struct S46;
struct S90;
struct S125;
struct S16 {
    ulong m0;
};
struct S17 {
    uint m0;
    uint m1;
    S16 m2;
};
struct S25 {
    uint m0;
};
struct S28 {
    S25 m0;
    S25 m1;
    S25 m2;
    S16 m3;
};
struct S46 {
    float m0;
    float m1;
};
struct S90 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S125 {
    uint m0;
    uint m1;
};
static_assert(sizeof(S17) == 16, "it lies as the program has it");
static_assert(sizeof(S90) == 16, "it lies as the program has it");
struct T94 { texture2d<float> it; };
struct T101 { sampler it; };
struct T145 { texture2d<float, access::write> it; };
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
kernel void main0(
    constant S28& v31 [[buffer(0)]],
    constant ulong* textures [[buffer(1)]],
    constant ulong* samplers [[buffer(2)]]
) {
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S17* v21 = reinterpret_cast<device S17*>(v15);
    device S17* v24 = &v21[0u];
    constant S28* v33 = &v31;
    constant S25* v35 = &v33->m0;
    S25 v37 = *v35;
    S25 v38 = v37;
    constant S25* v41 = &v33->m2;
    S25 v42 = *v41;
    S25 v43 = v42;
    S46 v47 = S46{0.5f, 0.5f};
    uint v49 = v38.m0;
    uint v50 = v43.m0;
    device S16* v52 = &v24->m2;
    S16 v54 = *v52;
    S16 v55 = v54;
    ulong v56 = v55.m0;
    const device uint* v60 = reinterpret_cast<const device uint*>(v56);
    const device uint* v62 = &v60[0u];
    uint v63 = *v62;
    bool v65 = v49 < v63;
    bool v67 = !(v65);
    if (v67) {
        device uint* v70 = &v24->m0;
        *v70 = uint(f18);
        device uint* v71 = &v24->m1;
        uint v72 = v49 / 1u;
        uint v73 = 0u + v72;
        *v71 = v73;
    }
    device S16* v74 = &v24->m2;
    S16 v75 = *v74;
    S16 v76 = v75;
    ulong v77 = v76.m0;
    const device uint* v78 = reinterpret_cast<const device uint*>(v77);
    const device uint* v79 = &v78[2u];
    uint v80 = *v79;
    bool v81 = v50 < v80;
    bool v82 = !(v81);
    if (v82) {
        device uint* v85 = &v24->m0;
        *v85 = uint(f18);
        device uint* v86 = &v24->m1;
        uint v87 = v50 / 1u;
        uint v88 = 1u + v87;
        *v86 = v88;
    }
    bool v89 = v65 && v81;
    S90 v91 = S90{0.0f, 0.0f, 0.0f, 0.0f};
    S90 v121;
    if (v89) {
        float v111 = v47.m0;
        float v112 = v47.m1;
        float2 v113 = float2(v111, v112);
        float4 v115 = reinterpret_cast<constant T94*>(textures)[v49].it.sample(reinterpret_cast<constant T101*>(samplers)[v50].it, v113, level(0.0f));
        float v116 = v115[0];
        float v117 = v115[1];
        float v118 = v115[2];
        float v119 = v115[3];
        S90 v120 = S90{v116, v117, v118, v119};
        v121 = v120;
    } else {
        v121 = v91;
    }
    constant S25* v122 = &v33->m1;
    S25 v123 = *v122;
    S25 v124 = v123;
    S125 v126 = S125{1u, 2u};
    uint v127 = v124.m0;
    device S16* v128 = &v24->m2;
    S16 v129 = *v128;
    S16 v130 = v129;
    ulong v131 = v130.m0;
    const device uint* v132 = reinterpret_cast<const device uint*>(v131);
    const device uint* v133 = &v132[1u];
    uint v134 = *v133;
    bool v135 = v127 < v134;
    bool v136 = !(v135);
    if (v136) {
        device uint* v139 = &v24->m0;
        *v139 = uint(f18);
        device uint* v140 = &v24->m1;
        uint v141 = v127 / 1u;
        uint v142 = 2u + v141;
        *v140 = v142;
    }
    if (v135) {
        uint v153 = v126.m0;
        uint v154 = v126.m1;
        uint2 v155 = uint2(v153, v154);
        float v156 = v121.m0;
        float v157 = v121.m1;
        float v158 = v121.m2;
        float v159 = v121.m3;
        float4 v160 = float4(v156, v157, v158, v159);
        reinterpret_cast<constant T145*>(textures)[v127].it.write(v160, v155);
    }
    constant S16* v163 = &v33->m3;
    constant ulong* v165 = &v163->m0;
    ulong v166 = *v165;
    device S16* v169 = &v24->m2;
    S16 v170 = *v169;
    S16 v171 = v170;
    ulong v172 = v171.m0;
    const device uint* v173 = reinterpret_cast<const device uint*>(v172);
    const device uint* v174 = &v173[0u];
    uint v175 = *v174;
    bool v176 = 16u < v175;
    bool v177 = !(v176);
    if (v177) {
        device uint* v180 = &v24->m0;
        *v180 = uint(f18);
        device uint* v181 = &v24->m1;
        uint v182 = 3u / 1u;
        uint v183 = 4u + v182;
        *v181 = v183;
    }
    uint v184 = 0u * 16u;
    ulong v185 = ulong(v184);
    ulong v186 = v166 + v185;
    device S90* v191 = reinterpret_cast<device S90*>(v186);
    device S90* v193 = &v191[0u];
    S90 v194 = v121;
    *v193 = v194;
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
struct S16;
struct S17;
struct S32;
struct S45;
struct S81;
struct S92;
struct S94;
struct S16 {
    ulong m0;
};
struct S17 {
    uint m0;
    uint m1;
    S16 m2;
};
struct S32 {
    S16 m0;
    S16 m1;
};
struct S45 {
    uint m0;
    uint m1;
    uint m2;
};
struct S81 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S92 {
    float m0;
};
struct S94 {
    S81 m0;
    S92 m1;
};
static_assert(sizeof(S17) == 16, "it lies as the program has it");
static_assert(sizeof(S81) == 16, "it lies as the program has it");
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
struct Out {
    float4 v28 [[position]];
    float v30 [[user(locn0)]];
};
vertex Out main0(
    constant S32& v35 [[buffer(0)]],
    uint v39 [[vertex_id]],
    uint v41 [[instance_id]],
    constant uint& v43 [[buffer(3)]]
) {
    Out out;
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S17* v21 = reinterpret_cast<device S17*>(v15);
    device S17* v24 = &v21[0u];
    constant S32* v37 = &v35;
    uint v40 = v39;
    uint v42 = v41;
    uint v44 = v43;
    S45 v46 = S45{v40, v42, v44};
    constant S16* v48 = &v37->m0;
    uint v49 = v46.m0;
    constant ulong* v51 = &v48->m0;
    ulong v52 = *v51;
    device S16* v57 = &v24->m2;
    S16 v59 = *v57;
    S16 v60 = v59;
    ulong v61 = v60.m0;
    const device uint* v65 = reinterpret_cast<const device uint*>(v61);
    const device uint* v67 = &v65[v49];
    uint v68 = *v67;
    bool v70 = 16u < v68;
    bool v71 = !(v70);
    if (v71) {
        device uint* v74 = &v24->m0;
        *v74 = uint(f18);
        device uint* v75 = &v24->m1;
        uint v76 = 0u / 1u;
        uint v77 = 1u + v76;
        *v75 = v77;
    }
    uint v78 = v49 * 16u;
    ulong v79 = ulong(v78);
    ulong v80 = v52 + v79;
    const device S81* v85 = reinterpret_cast<const device S81*>(v80);
    const device S81* v87 = &v85[0u];
    S81 v89 = *v87;
    S81 v90 = v89;
    S92 v93 = S92{1.0f};
    S94 v95 = S94{v90, v93};
    S81 v96 = v95.m0;
    float v97 = v96.m0;
    float v98 = v96.m1;
    float v99 = v96.m2;
    float v100 = v96.m3;
    S92 v101 = v95.m1;
    float v102 = v101.m0;
    float4 v103 = float4(v97, v98, v99, v100);
    out.v28 = v103;
    out.v30 = v102;
    return out;
}
// check 0: src/main.hype:164:19: index out of bounds: {0} of {1}
// check 1: src/main.hype:164:19: the address leads to no buffer that is there
// main.of_pixels
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S16;
struct S17;
struct S30;
struct S39;
struct S90;
struct S16 {
    ulong m0;
};
struct S17 {
    uint m0;
    uint m1;
    S16 m2;
};
struct S30 {
    S16 m0;
    S16 m1;
};
struct S39 {
    float m0;
};
struct S90 {
    float m0;
    float m1;
    float m2;
    float m3;
};
static_assert(sizeof(S17) == 16, "it lies as the program has it");
static_assert(sizeof(S90) == 16, "it lies as the program has it");
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
struct Given {
    float v37 [[user(locn0)]];
};
struct Out {
    float4 v28 [[color(0)]];
};
fragment Out main0(
    Given given [[stage_in]],
    constant S30& v33 [[buffer(0)]]
) {
    Out out;
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S17* v21 = reinterpret_cast<device S17*>(v15);
    device S17* v24 = &v21[0u];
    constant S30* v35 = &v33;
    float v38 = given.v37;
    S39 v40 = S39{v38};
    constant S16* v43 = &v35->m1;
    float v44 = v40.m0;
    float v46;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v46 = trunc(v44);
    }
    bool v49;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v49 = v46 >= 0.0f;
    }
    bool v50;
    {
        #pragma METAL fp math_mode(safe)
        #pragma METAL fp contract(off)
        v50 = v46 < 4294967300.0f;
    }
    bool v51 = v49 && v50;
    bool v52 = !(v51);
    if (v52) {
        device uint* v56 = &v24->m0;
        *v56 = uint(f18);
        device uint* v57 = &v24->m1;
        uint v58 = 0u / 0u;
        uint v59 = 0u + v58;
        *v57 = v59;
    }
    float v60 = v51 ? v44 : 0.0f;
    uint v61 = uint(v60);
    constant ulong* v63 = &v43->m0;
    ulong v64 = *v63;
    device S16* v68 = &v24->m2;
    S16 v70 = *v68;
    S16 v71 = v70;
    ulong v72 = v71.m0;
    const device uint* v76 = reinterpret_cast<const device uint*>(v72);
    const device uint* v77 = &v76[v61];
    uint v78 = *v77;
    bool v79 = 16u < v78;
    bool v80 = !(v79);
    if (v80) {
        device uint* v83 = &v24->m0;
        *v83 = uint(f18);
        device uint* v84 = &v24->m1;
        uint v85 = 1u / 1u;
        uint v86 = 2u + v85;
        *v84 = v86;
    }
    uint v87 = v61 * 16u;
    ulong v88 = ulong(v87);
    ulong v89 = v64 + v88;
    const device S90* v94 = reinterpret_cast<const device S90*>(v89);
    const device S90* v96 = &v94[0u];
    S90 v98 = *v96;
    S90 v99 = v98;
    float v100 = v99.m0;
    float v101 = v99.m1;
    float v102 = v99.m2;
    float v103 = v99.m3;
    float4 v104 = float4(v100, v101, v102, v103);
    out.v28 = v104;
    return out;
}
// check 0: src/main.hype:168:17: integer overflow
// check 1: src/main.hype:168:5: index out of bounds: {0} of {1}
// check 2: src/main.hype:168:5: the address leads to no buffer that is there
