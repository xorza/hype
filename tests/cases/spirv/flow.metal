// main.returns
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S9;
struct S85;
struct S7 {
    ulong m0;
};
struct S9 {
    S7 m0;
    uint m1;
};
struct S85 {
    uint m0;
    uint m1;
};
kernel void main0(
    constant S9& v12 [[buffer(0)]]
) {
    uint v28;
    bool v30;
    uint v49;
    bool v50;
    uint v78;
    bool v79;
    S85 v88;
    S85 v105;
    constant S9* v15 = &v12;
    constant uint* v18 = &v15->m1;
    uint v19 = *v18;
    bool v21 = v19 == 0u;
    if (v21) {
        return;
    }
    constant uint* v24 = &v15->m1;
    v30 = false;
    switch (0) { default: {
        uint v32 = *v24;
        bool v34 = v32 > 5u;
        if (v34) {
            uint v38 = *v24;
            uint v40 = v38 * 2u;
            v28 = v40;
            break;
        } else {
            uint v41 = *v24;
            uint v42 = v41 + 1u;
            v28 = v42;
            break;
        }
    } }
    uint v43 = v28;
    constant uint* v44 = &v15->m1;
    uint v45 = *v44;
    uint v46 = v45 + 5u;
    v50 = false;
    switch (0) { default: {
        bool v51 = v46 > 5u;
        if (v51) {
            uint v55 = v46 * 2u;
            v49 = v55;
            break;
        } else {
            uint v56 = v46 + 1u;
            v49 = v56;
            break;
        }
    } }
    uint v57 = v49;
    uint v58 = v43 + v57;
    constant S7* v60 = &v15->m0;
    constant ulong* v62 = &v60->m0;
    ulong v63 = *v62;
    device uint* v67 = reinterpret_cast<device uint*>(v63);
    device uint* v69 = &v67[1u];
    *v69 = v58;
    constant S7* v70 = &v15->m0;
    constant ulong* v71 = &v70->m0;
    ulong v72 = *v71;
    device uint* v73 = reinterpret_cast<device uint*>(v72);
    device uint* v74 = &v73[2u];
    constant uint* v75 = &v15->m1;
    v79 = false;
    switch (0) { default: {
        while (true) {
            S85 v86 = S85{0u, 8u};
            v88 = v86;
            while (true) {
                thread uint* v93 = &v88.m0;
                uint v94 = *v93;
                thread uint* v95 = &v88.m1;
                uint v96 = *v95;
                bool v97 = v94 < v96;
                if (!v97) {
                    break;
                }
                thread uint* v99 = &v88.m0;
                uint v100 = *v99;
                thread uint* v101 = &v88.m0;
                uint v102 = *v101;
                uint v103 = v102 + 1u;
                *v101 = v103;
                S85 v104 = S85{0u, 8u};
                v105 = v104;
                while (true) {
                    thread uint* v110 = &v105.m0;
                    uint v111 = *v110;
                    thread uint* v112 = &v105.m1;
                    uint v113 = *v112;
                    bool v114 = v111 < v113;
                    if (!v114) {
                        break;
                    }
                    thread uint* v116 = &v105.m0;
                    uint v117 = *v116;
                    thread uint* v118 = &v105.m0;
                    uint v119 = *v118;
                    uint v120 = v119 + 1u;
                    *v118 = v120;
                    uint v121 = v100 * v117;
                    uint v122 = *v75;
                    bool v123 = v121 == v122;
                    if (v123) {
                        uint v127 = v100 * 10u;
                        uint v128 = v127 + v117;
                        v78 = v128;
                        v79 = true;
                        break;
                    }
                }
                bool v130 = v79;
                if (v130) {
                    break;
                }
            }
            bool v133 = v79;
            if (v133) {
                break;
            }
            break;
        }
        bool v136 = v79;
        if (v136) {
            break;
        }
        v78 = 99u;
        break;
    } }
    uint v140 = v78;
    *v74 = v140;
    return;
}
// main.instances
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S9;
struct A32;
struct A60;
struct S7 {
    ulong m0;
};
struct S9 {
    S7 m0;
    uint m1;
};
struct A32 {
    uint at[2];
};
struct alignas(4) A60 {
    bool at[1];
};
kernel void main0(
    constant S9& v12 [[buffer(0)]]
) {
    A32 v35;
    uint v37;
    A32 v40;
    uint v41;
    A60 v63;
    uint v64;
    A60 v66;
    uint v67;
    constant S9* v15 = &v12;
    constant S7* v17 = &v15->m0;
    constant ulong* v19 = &v17->m0;
    ulong v20 = *v19;
    device uint* v24 = reinterpret_cast<device uint*>(v20);
    device uint* v26 = &v24[0u];
    constant uint* v29 = &v15->m1;
    uint v30 = *v29;
    A32 v33 = A32{{v30, 2u}};
    v35 = v33;
    v37 = 0u;
    A32 v38 = v35;
    v40 = v38;
    v41 = 0u;
    while (true) {
        uint v46 = v41;
        bool v47 = v46 < 2u;
        if (!v47) {
            break;
        }
        uint v49 = v41;
        thread uint* v50 = &v40.at[v49];
        uint v51 = *v50;
        uint v52 = v41;
        uint v53 = v52 + 1u;
        v41 = v53;
        uint v54 = v37;
        uint v55 = v54 + v51;
        v37 = v55;
    }
    uint v56 = v37;
    constant uint* v57 = &v15->m1;
    uint v58 = *v57;
    bool v59 = v58 > 1u;
    A60 v61 = A60{{v59}};
    v63 = v61;
    v64 = 0u;
    A60 v65 = v63;
    v66 = v65;
    v67 = 0u;
    while (true) {
        uint v72 = v67;
        bool v73 = v72 < 1u;
        if (!v73) {
            break;
        }
        uint v75 = v67;
        thread bool* v77 = &v66.at[v75];
        bool v78 = *v77;
        uint v79 = v67;
        uint v80 = v79 + 1u;
        v67 = v80;
        uint v84;
        if (v78) {
            v84 = 1u;
        } else {
            v84 = 0u;
        }
        uint v85 = v64;
        uint v86 = v85 + v84;
        v64 = v86;
    }
    uint v87 = v64;
    uint v88 = v56 + v87;
    *v26 = v88;
    return;
}
// main.defers
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S9;
struct S40;
struct S7 {
    ulong m0;
};
struct S9 {
    S7 m0;
    uint m1;
};
struct S40 {
    uint m0;
    uint m1;
};
kernel void main0(
    constant S9& v12 [[buffer(0)]]
) {
    uint v33;
    bool v36;
    uint v38;
    S40 v43;
    constant S9* v15 = &v12;
    constant S7* v17 = &v15->m0;
    constant ulong* v20 = &v17->m0;
    ulong v21 = *v20;
    device uint* v25 = reinterpret_cast<device uint*>(v21);
    device uint* v27 = &v25[1u];
    constant uint* v29 = &v15->m1;
    v36 = false;
    switch (0) { default: {
        v38 = 0u;
        S40 v41 = S40{0u, 10u};
        v43 = v41;
        while (true) {
            thread uint* v48 = &v43.m0;
            uint v49 = *v48;
            thread uint* v50 = &v43.m1;
            uint v51 = *v50;
            bool v52 = v49 < v51;
            if (!v52) {
                break;
            }
            thread uint* v54 = &v43.m0;
            uint v55 = *v54;
            thread uint* v56 = &v43.m0;
            uint v57 = *v56;
            uint v58 = v57 + 1u;
            *v56 = v58;
            bool v59 = v55 == 1u;
            if (v59) {
                constant S7* v62 = &v15->m0;
                constant ulong* v63 = &v62->m0;
                ulong v64 = *v63;
                device uint* v65 = reinterpret_cast<device uint*>(v64);
                device uint* v66 = &v65[0u];
                uint v67 = *v66;
                uint v68 = v67 + 1u;
                constant S7* v69 = &v15->m0;
                constant ulong* v70 = &v69->m0;
                ulong v71 = *v70;
                device uint* v72 = reinterpret_cast<device uint*>(v71);
                device uint* v73 = &v72[0u];
                *v73 = v68;
                continue;
            }
            uint v74 = *v29;
            bool v75 = v55 == v74;
            if (v75) {
                uint v78 = v38;
                v33 = v78;
                constant S7* v79 = &v15->m0;
                constant ulong* v80 = &v79->m0;
                ulong v81 = *v80;
                device uint* v82 = reinterpret_cast<device uint*>(v81);
                device uint* v83 = &v82[0u];
                uint v84 = *v83;
                uint v85 = v84 + 1u;
                constant S7* v86 = &v15->m0;
                constant ulong* v87 = &v86->m0;
                ulong v88 = *v87;
                device uint* v89 = reinterpret_cast<device uint*>(v88);
                device uint* v90 = &v89[0u];
                *v90 = v85;
                constant S7* v91 = &v15->m0;
                constant ulong* v92 = &v91->m0;
                ulong v93 = *v92;
                device uint* v94 = reinterpret_cast<device uint*>(v93);
                device uint* v95 = &v94[0u];
                uint v96 = *v95;
                uint v98 = v96 * 2u;
                constant S7* v99 = &v15->m0;
                constant ulong* v100 = &v99->m0;
                ulong v101 = *v100;
                device uint* v102 = reinterpret_cast<device uint*>(v101);
                device uint* v103 = &v102[0u];
                *v103 = v98;
                v36 = true;
                break;
            }
            uint v105 = v38;
            uint v106 = v105 + v55;
            v38 = v106;
            constant S7* v107 = &v15->m0;
            constant ulong* v108 = &v107->m0;
            ulong v109 = *v108;
            device uint* v110 = reinterpret_cast<device uint*>(v109);
            device uint* v111 = &v110[0u];
            uint v112 = *v111;
            uint v113 = v112 + 1u;
            constant S7* v114 = &v15->m0;
            constant ulong* v115 = &v114->m0;
            ulong v116 = *v115;
            device uint* v117 = reinterpret_cast<device uint*>(v116);
            device uint* v118 = &v117[0u];
            *v118 = v113;
        }
        bool v119 = v36;
        if (v119) {
            break;
        }
        uint v122 = v38;
        constant S7* v123 = &v15->m0;
        constant ulong* v124 = &v123->m0;
        ulong v125 = *v124;
        device uint* v126 = reinterpret_cast<device uint*>(v125);
        device uint* v127 = &v126[0u];
        uint v128 = *v127;
        uint v129 = v128 * 2u;
        constant S7* v130 = &v15->m0;
        constant ulong* v131 = &v130->m0;
        ulong v132 = *v131;
        device uint* v133 = reinterpret_cast<device uint*>(v132);
        device uint* v134 = &v133[0u];
        *v134 = v129;
        v33 = v122;
        break;
    } }
    uint v135 = v33;
    *v27 = v135;
    return;
}
// main.loops
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S9;
struct A69;
struct S7 {
    ulong m0;
};
struct S9 {
    S7 m0;
    uint m1;
};
struct A69 {
    uint at[3];
};
kernel void main0(
    constant S9& v12 [[buffer(0)]]
) {
    uint v21;
    uint v67;
    A69 v72;
    uint v73;
    constant S9* v15 = &v12;
    constant uint* v18 = &v15->m1;
    uint v19 = *v18;
    v21 = v19;
    while (true) {
        uint v26 = v21;
        bool v28 = v26 > 0u;
        bool v47;
        if (v28) {
            constant S7* v32 = &v15->m0;
            uint v33 = v21;
            constant ulong* v35 = &v32->m0;
            ulong v36 = *v35;
            device uint* v40 = reinterpret_cast<device uint*>(v36);
            device uint* v42 = &v40[v33];
            uint v43 = *v42;
            bool v45 = v43 != 7u;
            v47 = v45;
        } else {
            v47 = false;
        }
        if (!v47) {
            break;
        }
        uint v49 = v21;
        uint v50 = v49 - 1u;
        v21 = v50;
        uint v51 = v21;
        bool v53 = v51 == 3u;
        if (v53) {
            continue;
        }
        uint v56 = v21;
        bool v58 = v56 == 2u;
        if (v58) {
            break;
        }
        constant S7* v61 = &v15->m0;
        uint v62 = v21;
        constant ulong* v63 = &v61->m0;
        ulong v64 = *v63;
        device uint* v65 = reinterpret_cast<device uint*>(v64);
        device uint* v66 = &v65[v62];
        *v66 = 0u;
    }
    v67 = 0u;
    uint v68 = v21;
    A69 v70 = A69{{1u, 2u, v68}};
    v72 = v70;
    v73 = 0u;
    while (true) {
        uint v78 = v73;
        bool v79 = v78 < 3u;
        if (!v79) {
            break;
        }
        uint v81 = v73;
        thread uint* v82 = &v72.at[v81];
        uint v83 = *v82;
        uint v84 = v73;
        uint v85 = v84 + 1u;
        v73 = v85;
        uint v86 = v67;
        uint v87 = v86 + v83;
        v67 = v87;
    }
    constant S7* v88 = &v15->m0;
    constant ulong* v89 = &v88->m0;
    ulong v90 = *v89;
    device uint* v91 = reinterpret_cast<device uint*>(v90);
    device uint* v92 = &v91[0u];
    uint v93 = v67;
    bool v95 = v93 > 9u;
    uint v106;
    if (v95) {
        uint v99 = v67;
        v106 = v99;
    } else {
        uint v100 = v67;
        bool v101 = v100 > 3u;
        uint v105;
        if (v101) {
            v105 = 3u;
        } else {
            v105 = 0u;
        }
        v106 = v105;
    }
    *v92 = v106;
    return;
}
// main.guards
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S9;
struct S7 {
    ulong m0;
};
struct S9 {
    S7 m0;
    uint m1;
};
kernel void main0(
    constant S9& v12 [[buffer(0)]]
) {
    constant S9* v15 = &v12;
    constant uint* v18 = &v15->m1;
    uint v19 = *v18;
    bool v21 = v19 != 0u;
    bool v28;
    if (v21) {
        uint v25 = 100u / v19;
        bool v26 = v25 > 1u;
        v28 = v26;
    } else {
        v28 = false;
    }
    if (v28) {
        constant S7* v32 = &v15->m0;
        constant ulong* v34 = &v32->m0;
        ulong v35 = *v34;
        device uint* v39 = reinterpret_cast<device uint*>(v35);
        device uint* v41 = &v39[0u];
        *v41 = 1u;
    }
    bool v43 = v19 >= 32u;
    bool v50;
    if (v43) {
        v50 = true;
    } else {
        uint v46 = 1u << v19;
        bool v48 = v46 > 8u;
        v50 = v48;
    }
    if (v50) {
        constant S7* v53 = &v15->m0;
        constant ulong* v54 = &v53->m0;
        ulong v55 = *v54;
        device uint* v56 = reinterpret_cast<device uint*>(v55);
        device uint* v57 = &v56[1u];
        *v57 = 1u;
    }
    bool v58 = v19 != 0u;
    uint v60 = v19 / 2u;
    bool v61 = v60 > 1u;
    bool v62 = v58 && v61;
    if (v62) {
        constant S7* v65 = &v15->m0;
        constant ulong* v66 = &v65->m0;
        ulong v67 = *v66;
        device uint* v68 = reinterpret_cast<device uint*>(v67);
        device uint* v69 = &v68[2u];
        *v69 = 1u;
    }
    return;
}
