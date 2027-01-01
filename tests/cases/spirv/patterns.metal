// main.matches
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S9;
struct S27;
struct A29;
struct S109;
struct S7 {
    ulong m0;
};
struct S9 {
    S7 m0;
    uint m1;
};
struct S27 {
    uint m0;
    uint m1;
    uint m2;
    uint m3;
    uint m4;
};
struct A29 {
    S27 at[4];
};
struct S109 {
    uint m0;
    uint m1;
};
constant A29 c41 = {{{1u, 7u, uint(0), uint(0), uint(0)}, {0u, uint(0), uint(0), uint(0), uint(0)}, {2u, uint(0), 2u, 5u, uint(0)}, {3u, uint(0), uint(0), uint(0), 9u}}};
constant S109 c138 = {0u, 11u};
kernel void main0(
    constant S9& v12 [[buffer(0)]]
) {
    uint v162;
    uint v68;
    uint v79;
    uint v81;
    uint v124;
    uint v142;
    constant S9* v15 = &v12;
    constant S7* v17 = &v15->m0;
    constant ulong* v19 = &v17->m0;
    ulong v20 = *v19;
    device uint* v24 = reinterpret_cast<device uint*>(v20);
    device uint* v26 = &v24[0u];
    constant uint* v45 = &v15->m1;
    uint v46 = *v45;
    constant S27* v48 = &c41.at[v46];
    S27 v49 = *v48;
    uint v51 = v49.m0;
    bool v52 = v51 == 0u;
    uint v101;
    if (v52) {
        v101 = 0u;
    } else {
        uint v57 = v49.m0;
        bool v58 = v57 == 1u;
        bool v59 = false || v58;
        uint v60 = v49.m0;
        bool v61 = v60 == 3u;
        bool v62 = v59 || v61;
        uint v100;
        if (v62) {
            uint v66 = v49.m4;
            v68 = v66;
            uint v69 = v49.m0;
            bool v70 = v69 == 1u;
            if (v70) {
                uint v73 = v49.m1;
                v68 = v73;
            }
            uint v74 = v68;
            uint v75 = v74 * 3u;
            v100 = v75;
        } else {
            uint v76 = v49.m0;
            bool v77 = v76 == 2u;
            uint v78 = v49.m2;
            v79 = v78;
            uint v80 = v49.m3;
            v81 = v80;
            bool v87;
            if (v77) {
                uint v84 = v79;
                bool v86 = v84 > 100u;
                v87 = v86;
            } else {
                v87 = false;
            }
            uint v99;
            if (v87) {
                uint v91 = v79;
                uint v92 = v81;
                uint v93 = v91 - v92;
                v99 = v93;
            } else {
                uint v94 = v49.m0;
                bool v95 = v94 == 2u;
                uint v96 = v49.m2;
                uint v97 = v49.m3;
                uint v98 = v96 * v97;
                v99 = v98;
            }
            v100 = v99;
        }
        v101 = v100;
    }
    *v26 = v101;
    constant S7* v102 = &v15->m0;
    constant ulong* v103 = &v102->m0;
    ulong v104 = *v103;
    device uint* v105 = reinterpret_cast<device uint*>(v104);
    device uint* v106 = &v105[1u];
    constant uint* v107 = &v15->m1;
    uint v108 = *v107;
    S109 v110 = S109{v108, 5u};
    uint v112 = v110.m0;
    bool v113 = v112 == 0u;
    bool v114 = true && v113;
    bool v115 = false || v114;
    uint v116 = v110.m1;
    bool v117 = v116 == 0u;
    bool v118 = true && v117;
    bool v119 = v115 || v118;
    uint v136;
    if (v119) {
        uint v123 = v110.m0;
        v124 = v123;
        uint v125 = v110.m0;
        bool v126 = v125 == 0u;
        bool v127 = true && v126;
        if (v127) {
            uint v130 = v110.m1;
            v124 = v130;
        }
        uint v131 = v124;
        uint v132 = v131 + 100u;
        v136 = v132;
    } else {
        uint v133 = v110.m0;
        uint v134 = v110.m1;
        uint v135 = v133 + v134;
        v136 = v135;
    }
    *v106 = v136;
    uint v139 = c138.m0;
    bool v140 = v139 == 0u;
    uint v141 = c138.m1;
    v142 = v141;
    uint v143 = v142;
    bool v145 = v143 > 10u;
    bool v146 = v140 && v145;
    if (v146) {
        constant S7* v149 = &v15->m0;
        constant ulong* v150 = &v149->m0;
        ulong v151 = *v150;
        device uint* v152 = reinterpret_cast<device uint*>(v151);
        device uint* v153 = &v152[2u];
        uint v154 = v142;
        *v153 = v154;
    }
    constant S27* v155 = &c41.at[2u];
    S27 v156 = *v155;
    uint v157 = v156.m0;
    bool v158 = v157 == 2u;
    if (v158) {
        v162 = v156.m2;
    } else {
        return;
    }
    constant S7* v163 = &v15->m0;
    constant ulong* v164 = &v163->m0;
    ulong v165 = *v164;
    device uint* v166 = reinterpret_cast<device uint*>(v165);
    device uint* v167 = &v166[3u];
    *v167 = v162;
    return;
}
// main.made
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S9;
struct S27;
struct S7 {
    ulong m0;
};
struct S9 {
    S7 m0;
    uint m1;
};
struct S27 {
    uint m0;
    uint m1;
    uint m2;
    uint m3;
    uint m4;
};
kernel void main0(
    constant S9& v12 [[buffer(0)]]
) {
    S27 v35;
    uint v74;
    uint v86;
    uint v88;
    constant S9* v15 = &v12;
    constant uint* v18 = &v15->m1;
    uint v19 = *v18;
    bool v22 = v19 > 100u;
    S27 v33;
    if (v22) {
        S27 v28 = S27{0u, uint(0), uint(0), uint(0), uint(0)};
        v33 = v28;
    } else {
        constant uint* v30 = &v15->m1;
        uint v31 = *v30;
        S27 v32 = S27{3u, uint(0), uint(0), uint(0), v31};
        v33 = v32;
    }
    v35 = v33;
    thread uint* v37 = &v35.m0;
    uint v38 = *v37;
    bool v39 = v38 == 3u;
    thread uint* v41 = &v35.m4;
    if (v39) {
        uint v44 = *v41;
        uint v45 = v44 + 1u;
        *v41 = v45;
    }
    constant S7* v47 = &v15->m0;
    constant ulong* v49 = &v47->m0;
    ulong v50 = *v49;
    device uint* v54 = reinterpret_cast<device uint*>(v50);
    device uint* v56 = &v54[0u];
    S27 v57 = v35;
    uint v58 = v57.m0;
    bool v59 = v58 == 0u;
    uint v107;
    if (v59) {
        v107 = 0u;
    } else {
        uint v64 = v57.m0;
        bool v65 = v64 == 1u;
        bool v66 = false || v65;
        uint v67 = v57.m0;
        bool v68 = v67 == 3u;
        bool v69 = v66 || v68;
        uint v106;
        if (v69) {
            uint v73 = v57.m4;
            v74 = v73;
            uint v75 = v57.m0;
            bool v76 = v75 == 1u;
            if (v76) {
                uint v79 = v57.m1;
                v74 = v79;
            }
            uint v80 = v74;
            uint v81 = v80 * 3u;
            v106 = v81;
        } else {
            uint v82 = v57.m0;
            bool v84 = v82 == 2u;
            uint v85 = v57.m2;
            v86 = v85;
            uint v87 = v57.m3;
            v88 = v87;
            bool v93;
            if (v84) {
                uint v91 = v86;
                bool v92 = v91 > 100u;
                v93 = v92;
            } else {
                v93 = false;
            }
            uint v105;
            if (v93) {
                uint v97 = v86;
                uint v98 = v88;
                uint v99 = v97 - v98;
                v105 = v99;
            } else {
                uint v100 = v57.m0;
                bool v101 = v100 == 2u;
                uint v102 = v57.m2;
                uint v103 = v57.m3;
                uint v104 = v102 * v103;
                v105 = v104;
            }
            v106 = v105;
        }
        v107 = v106;
    }
    *v56 = v107;
    return;
}
