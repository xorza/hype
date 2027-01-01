// main.matches
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S8;
struct S22;
struct A24;
struct S102;
struct S8 {
    device uint* m0;
    uint m1;
};
struct S22 {
    uint m0;
    uint m1;
    uint m2;
    uint m3;
    uint m4;
};
struct A24 {
    S22 at[4];
};
struct S102 {
    uint m0;
    uint m1;
};
constant A24 c36 = {{{1u, 7u, uint(0), uint(0), uint(0)}, {0u, uint(0), uint(0), uint(0), uint(0)}, {2u, uint(0), 2u, 5u, uint(0)}, {3u, uint(0), uint(0), uint(0), 9u}}};
constant S102 c131 = {0u, 11u};
kernel void main0(
    constant S8& v13 [[buffer(0)]]
) {
    uint v153;
    uint v63;
    uint v74;
    uint v76;
    uint v117;
    uint v135;
    constant S8* v16 = &v13;
    device uint* constant* v18 = &v16->m0;
    device uint* v19 = *v18;
    device uint* v21 = &v19[0u];
    constant uint* v40 = &v16->m1;
    uint v41 = *v40;
    constant S22* v43 = &c36.at[v41];
    S22 v44 = *v43;
    uint v46 = v44.m0;
    bool v47 = v46 == 0u;
    uint v96;
    if (v47) {
        v96 = 0u;
    } else {
        uint v52 = v44.m0;
        bool v53 = v52 == 1u;
        bool v54 = false || v53;
        uint v55 = v44.m0;
        bool v56 = v55 == 3u;
        bool v57 = v54 || v56;
        uint v95;
        if (v57) {
            uint v61 = v44.m4;
            v63 = v61;
            uint v64 = v44.m0;
            bool v65 = v64 == 1u;
            if (v65) {
                uint v68 = v44.m1;
                v63 = v68;
            }
            uint v69 = v63;
            uint v70 = v69 * 3u;
            v95 = v70;
        } else {
            uint v71 = v44.m0;
            bool v72 = v71 == 2u;
            uint v73 = v44.m2;
            v74 = v73;
            uint v75 = v44.m3;
            v76 = v75;
            bool v82;
            if (v72) {
                uint v79 = v74;
                bool v81 = v79 > 100u;
                v82 = v81;
            } else {
                v82 = false;
            }
            uint v94;
            if (v82) {
                uint v86 = v74;
                uint v87 = v76;
                uint v88 = v86 - v87;
                v94 = v88;
            } else {
                uint v89 = v44.m0;
                bool v90 = v89 == 2u;
                uint v91 = v44.m2;
                uint v92 = v44.m3;
                uint v93 = v91 * v92;
                v94 = v93;
            }
            v95 = v94;
        }
        v96 = v95;
    }
    *v21 = v96;
    device uint* constant* v97 = &v16->m0;
    device uint* v98 = *v97;
    device uint* v99 = &v98[1u];
    constant uint* v100 = &v16->m1;
    uint v101 = *v100;
    S102 v103 = S102{v101, 5u};
    uint v105 = v103.m0;
    bool v106 = v105 == 0u;
    bool v107 = true && v106;
    bool v108 = false || v107;
    uint v109 = v103.m1;
    bool v110 = v109 == 0u;
    bool v111 = true && v110;
    bool v112 = v108 || v111;
    uint v129;
    if (v112) {
        uint v116 = v103.m0;
        v117 = v116;
        uint v118 = v103.m0;
        bool v119 = v118 == 0u;
        bool v120 = true && v119;
        if (v120) {
            uint v123 = v103.m1;
            v117 = v123;
        }
        uint v124 = v117;
        uint v125 = v124 + 100u;
        v129 = v125;
    } else {
        uint v126 = v103.m0;
        uint v127 = v103.m1;
        uint v128 = v126 + v127;
        v129 = v128;
    }
    *v99 = v129;
    uint v132 = c131.m0;
    bool v133 = v132 == 0u;
    uint v134 = c131.m1;
    v135 = v134;
    uint v136 = v135;
    bool v138 = v136 > 10u;
    bool v139 = v133 && v138;
    if (v139) {
        device uint* constant* v142 = &v16->m0;
        device uint* v143 = *v142;
        device uint* v144 = &v143[2u];
        uint v145 = v135;
        *v144 = v145;
    }
    constant S22* v146 = &c36.at[2u];
    S22 v147 = *v146;
    uint v148 = v147.m0;
    bool v149 = v148 == 2u;
    if (v149) {
        v153 = v147.m2;
    } else {
        return;
    }
    device uint* constant* v154 = &v16->m0;
    device uint* v155 = *v154;
    device uint* v156 = &v155[3u];
    *v156 = v153;
    return;
}
// main.made
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S8;
struct S28;
struct S8 {
    device uint* m0;
    uint m1;
};
struct S28 {
    uint m0;
    uint m1;
    uint m2;
    uint m3;
    uint m4;
};
kernel void main0(
    constant S8& v13 [[buffer(0)]]
) {
    S28 v36;
    uint v69;
    uint v81;
    uint v83;
    constant S8* v16 = &v13;
    constant uint* v19 = &v16->m1;
    uint v20 = *v19;
    bool v23 = v20 > 100u;
    S28 v34;
    if (v23) {
        S28 v29 = S28{0u, uint(0), uint(0), uint(0), uint(0)};
        v34 = v29;
    } else {
        constant uint* v31 = &v16->m1;
        uint v32 = *v31;
        S28 v33 = S28{3u, uint(0), uint(0), uint(0), v32};
        v34 = v33;
    }
    v36 = v34;
    thread uint* v38 = &v36.m0;
    uint v39 = *v38;
    bool v40 = v39 == 3u;
    thread uint* v42 = &v36.m4;
    if (v40) {
        uint v45 = *v42;
        uint v46 = v45 + 1u;
        *v42 = v46;
    }
    device uint* constant* v48 = &v16->m0;
    device uint* v49 = *v48;
    device uint* v51 = &v49[0u];
    S28 v52 = v36;
    uint v53 = v52.m0;
    bool v54 = v53 == 0u;
    uint v102;
    if (v54) {
        v102 = 0u;
    } else {
        uint v59 = v52.m0;
        bool v60 = v59 == 1u;
        bool v61 = false || v60;
        uint v62 = v52.m0;
        bool v63 = v62 == 3u;
        bool v64 = v61 || v63;
        uint v101;
        if (v64) {
            uint v68 = v52.m4;
            v69 = v68;
            uint v70 = v52.m0;
            bool v71 = v70 == 1u;
            if (v71) {
                uint v74 = v52.m1;
                v69 = v74;
            }
            uint v75 = v69;
            uint v76 = v75 * 3u;
            v101 = v76;
        } else {
            uint v77 = v52.m0;
            bool v79 = v77 == 2u;
            uint v80 = v52.m2;
            v81 = v80;
            uint v82 = v52.m3;
            v83 = v82;
            bool v88;
            if (v79) {
                uint v86 = v81;
                bool v87 = v86 > 100u;
                v88 = v87;
            } else {
                v88 = false;
            }
            uint v100;
            if (v88) {
                uint v92 = v81;
                uint v93 = v83;
                uint v94 = v92 - v93;
                v100 = v94;
            } else {
                uint v95 = v52.m0;
                bool v96 = v95 == 2u;
                uint v97 = v52.m2;
                uint v98 = v52.m3;
                uint v99 = v97 * v98;
                v100 = v99;
            }
            v101 = v100;
        }
        v102 = v101;
    }
    *v51 = v102;
    return;
}
