// main.returns
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S8;
struct S78;
struct S8 {
    device uint* m0;
    uint m1;
};
struct S78 {
    uint m0;
    uint m1;
};
kernel void main0(
    constant S8& v13 [[buffer(0)]]
) {
    uint v29;
    bool v31;
    uint v50;
    bool v51;
    uint v71;
    bool v72;
    S78 v81;
    S78 v98;
    constant S8* v16 = &v13;
    constant uint* v19 = &v16->m1;
    uint v20 = *v19;
    bool v22 = v20 == 0u;
    if (v22) {
        return;
    }
    constant uint* v25 = &v16->m1;
    v31 = false;
    switch (0) { default: {
        uint v33 = *v25;
        bool v35 = v33 > 5u;
        if (v35) {
            uint v39 = *v25;
            uint v41 = v39 * 2u;
            v29 = v41;
            break;
        } else {
            uint v42 = *v25;
            uint v43 = v42 + 1u;
            v29 = v43;
            break;
        }
    } }
    uint v44 = v29;
    constant uint* v45 = &v16->m1;
    uint v46 = *v45;
    uint v47 = v46 + 5u;
    v51 = false;
    switch (0) { default: {
        bool v52 = v47 > 5u;
        if (v52) {
            uint v56 = v47 * 2u;
            v50 = v56;
            break;
        } else {
            uint v57 = v47 + 1u;
            v50 = v57;
            break;
        }
    } }
    uint v58 = v50;
    uint v59 = v44 + v58;
    device uint* constant* v61 = &v16->m0;
    device uint* v62 = *v61;
    device uint* v64 = &v62[1u];
    *v64 = v59;
    device uint* constant* v65 = &v16->m0;
    device uint* v66 = *v65;
    device uint* v67 = &v66[2u];
    constant uint* v68 = &v16->m1;
    v72 = false;
    switch (0) { default: {
        while (true) {
            S78 v79 = S78{0u, 8u};
            v81 = v79;
            while (true) {
                thread uint* v86 = &v81.m0;
                uint v87 = *v86;
                thread uint* v88 = &v81.m1;
                uint v89 = *v88;
                bool v90 = v87 < v89;
                if (!v90) {
                    break;
                }
                thread uint* v92 = &v81.m0;
                uint v93 = *v92;
                thread uint* v94 = &v81.m0;
                uint v95 = *v94;
                uint v96 = v95 + 1u;
                *v94 = v96;
                S78 v97 = S78{0u, 8u};
                v98 = v97;
                while (true) {
                    thread uint* v103 = &v98.m0;
                    uint v104 = *v103;
                    thread uint* v105 = &v98.m1;
                    uint v106 = *v105;
                    bool v107 = v104 < v106;
                    if (!v107) {
                        break;
                    }
                    thread uint* v109 = &v98.m0;
                    uint v110 = *v109;
                    thread uint* v111 = &v98.m0;
                    uint v112 = *v111;
                    uint v113 = v112 + 1u;
                    *v111 = v113;
                    uint v114 = v93 * v110;
                    uint v115 = *v68;
                    bool v116 = v114 == v115;
                    if (v116) {
                        uint v120 = v93 * 10u;
                        uint v121 = v120 + v110;
                        v71 = v121;
                        v72 = true;
                        break;
                    }
                }
                bool v123 = v72;
                if (v123) {
                    break;
                }
            }
            bool v126 = v72;
            if (v126) {
                break;
            }
            break;
        }
        bool v129 = v72;
        if (v129) {
            break;
        }
        v71 = 99u;
        break;
    } }
    uint v133 = v71;
    *v67 = v133;
    return;
}
// main.instances
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S8;
struct A27;
struct A55;
struct S8 {
    device uint* m0;
    uint m1;
};
struct A27 {
    uint at[2];
};
struct alignas(4) A55 {
    bool at[1];
};
kernel void main0(
    constant S8& v13 [[buffer(0)]]
) {
    A27 v30;
    uint v32;
    A27 v35;
    uint v36;
    A55 v58;
    uint v59;
    A55 v61;
    uint v62;
    constant S8* v16 = &v13;
    device uint* constant* v18 = &v16->m0;
    device uint* v19 = *v18;
    device uint* v21 = &v19[0u];
    constant uint* v24 = &v16->m1;
    uint v25 = *v24;
    A27 v28 = A27{{v25, 2u}};
    v30 = v28;
    v32 = 0u;
    A27 v33 = v30;
    v35 = v33;
    v36 = 0u;
    while (true) {
        uint v41 = v36;
        bool v42 = v41 < 2u;
        if (!v42) {
            break;
        }
        uint v44 = v36;
        thread uint* v45 = &v35.at[v44];
        uint v46 = *v45;
        uint v47 = v36;
        uint v48 = v47 + 1u;
        v36 = v48;
        uint v49 = v32;
        uint v50 = v49 + v46;
        v32 = v50;
    }
    uint v51 = v32;
    constant uint* v52 = &v16->m1;
    uint v53 = *v52;
    bool v54 = v53 > 1u;
    A55 v56 = A55{{v54}};
    v58 = v56;
    v59 = 0u;
    A55 v60 = v58;
    v61 = v60;
    v62 = 0u;
    while (true) {
        uint v67 = v62;
        bool v68 = v67 < 1u;
        if (!v68) {
            break;
        }
        uint v70 = v62;
        thread bool* v72 = &v61.at[v70];
        bool v73 = *v72;
        uint v74 = v62;
        uint v75 = v74 + 1u;
        v62 = v75;
        uint v79;
        if (v73) {
            v79 = 1u;
        } else {
            v79 = 0u;
        }
        uint v80 = v59;
        uint v81 = v80 + v79;
        v59 = v81;
    }
    uint v82 = v59;
    uint v83 = v51 + v82;
    *v21 = v83;
    return;
}
// main.defers
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S8;
struct S35;
struct S8 {
    device uint* m0;
    uint m1;
};
struct S35 {
    uint m0;
    uint m1;
};
kernel void main0(
    constant S8& v13 [[buffer(0)]]
) {
    uint v28;
    bool v31;
    uint v33;
    S35 v38;
    constant S8* v16 = &v13;
    device uint* constant* v18 = &v16->m0;
    device uint* v20 = *v18;
    device uint* v22 = &v20[1u];
    constant uint* v24 = &v16->m1;
    v31 = false;
    switch (0) { default: {
        v33 = 0u;
        S35 v36 = S35{0u, 10u};
        v38 = v36;
        while (true) {
            thread uint* v43 = &v38.m0;
            uint v44 = *v43;
            thread uint* v45 = &v38.m1;
            uint v46 = *v45;
            bool v47 = v44 < v46;
            if (!v47) {
                break;
            }
            thread uint* v49 = &v38.m0;
            uint v50 = *v49;
            thread uint* v51 = &v38.m0;
            uint v52 = *v51;
            uint v53 = v52 + 1u;
            *v51 = v53;
            bool v54 = v50 == 1u;
            if (v54) {
                device uint* constant* v57 = &v16->m0;
                device uint* v58 = *v57;
                device uint* v59 = &v58[0u];
                uint v60 = *v59;
                uint v61 = v60 + 1u;
                device uint* constant* v62 = &v16->m0;
                device uint* v63 = *v62;
                device uint* v64 = &v63[0u];
                *v64 = v61;
                continue;
            }
            uint v65 = *v24;
            bool v66 = v50 == v65;
            if (v66) {
                uint v69 = v33;
                v28 = v69;
                device uint* constant* v70 = &v16->m0;
                device uint* v71 = *v70;
                device uint* v72 = &v71[0u];
                uint v73 = *v72;
                uint v74 = v73 + 1u;
                device uint* constant* v75 = &v16->m0;
                device uint* v76 = *v75;
                device uint* v77 = &v76[0u];
                *v77 = v74;
                device uint* constant* v78 = &v16->m0;
                device uint* v79 = *v78;
                device uint* v80 = &v79[0u];
                uint v81 = *v80;
                uint v83 = v81 * 2u;
                device uint* constant* v84 = &v16->m0;
                device uint* v85 = *v84;
                device uint* v86 = &v85[0u];
                *v86 = v83;
                v31 = true;
                break;
            }
            uint v88 = v33;
            uint v89 = v88 + v50;
            v33 = v89;
            device uint* constant* v90 = &v16->m0;
            device uint* v91 = *v90;
            device uint* v92 = &v91[0u];
            uint v93 = *v92;
            uint v94 = v93 + 1u;
            device uint* constant* v95 = &v16->m0;
            device uint* v96 = *v95;
            device uint* v97 = &v96[0u];
            *v97 = v94;
        }
        bool v98 = v31;
        if (v98) {
            break;
        }
        uint v101 = v33;
        device uint* constant* v102 = &v16->m0;
        device uint* v103 = *v102;
        device uint* v104 = &v103[0u];
        uint v105 = *v104;
        uint v106 = v105 * 2u;
        device uint* constant* v107 = &v16->m0;
        device uint* v108 = *v107;
        device uint* v109 = &v108[0u];
        *v109 = v106;
        v28 = v101;
        break;
    } }
    uint v110 = v28;
    *v22 = v110;
    return;
}
// main.loops
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S8;
struct A62;
struct S8 {
    device uint* m0;
    uint m1;
};
struct A62 {
    uint at[3];
};
kernel void main0(
    constant S8& v13 [[buffer(0)]]
) {
    uint v22;
    uint v60;
    A62 v65;
    uint v66;
    constant S8* v16 = &v13;
    constant uint* v19 = &v16->m1;
    uint v20 = *v19;
    v22 = v20;
    while (true) {
        uint v27 = v22;
        bool v29 = v27 > 0u;
        bool v42;
        if (v29) {
            device uint* constant* v33 = &v16->m0;
            uint v34 = v22;
            device uint* v35 = *v33;
            device uint* v37 = &v35[v34];
            uint v38 = *v37;
            bool v40 = v38 != 7u;
            v42 = v40;
        } else {
            v42 = false;
        }
        if (!v42) {
            break;
        }
        uint v44 = v22;
        uint v45 = v44 - 1u;
        v22 = v45;
        uint v46 = v22;
        bool v48 = v46 == 3u;
        if (v48) {
            continue;
        }
        uint v51 = v22;
        bool v53 = v51 == 2u;
        if (v53) {
            break;
        }
        device uint* constant* v56 = &v16->m0;
        uint v57 = v22;
        device uint* v58 = *v56;
        device uint* v59 = &v58[v57];
        *v59 = 0u;
    }
    v60 = 0u;
    uint v61 = v22;
    A62 v63 = A62{{1u, 2u, v61}};
    v65 = v63;
    v66 = 0u;
    while (true) {
        uint v71 = v66;
        bool v72 = v71 < 3u;
        if (!v72) {
            break;
        }
        uint v74 = v66;
        thread uint* v75 = &v65.at[v74];
        uint v76 = *v75;
        uint v77 = v66;
        uint v78 = v77 + 1u;
        v66 = v78;
        uint v79 = v60;
        uint v80 = v79 + v76;
        v60 = v80;
    }
    device uint* constant* v81 = &v16->m0;
    device uint* v82 = *v81;
    device uint* v83 = &v82[0u];
    uint v84 = v60;
    bool v86 = v84 > 9u;
    uint v97;
    if (v86) {
        uint v90 = v60;
        v97 = v90;
    } else {
        uint v91 = v60;
        bool v92 = v91 > 3u;
        uint v96;
        if (v92) {
            v96 = 3u;
        } else {
            v96 = 0u;
        }
        v97 = v96;
    }
    *v83 = v97;
    return;
}
// main.guards
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S8;
struct S8 {
    device uint* m0;
    uint m1;
};
kernel void main0(
    constant S8& v13 [[buffer(0)]]
) {
    constant S8* v16 = &v13;
    constant uint* v19 = &v16->m1;
    uint v20 = *v19;
    bool v22 = v20 != 0u;
    bool v29;
    if (v22) {
        uint v26 = 100u / v20;
        bool v27 = v26 > 1u;
        v29 = v27;
    } else {
        v29 = false;
    }
    if (v29) {
        device uint* constant* v33 = &v16->m0;
        device uint* v34 = *v33;
        device uint* v36 = &v34[0u];
        *v36 = 1u;
    }
    bool v38 = v20 >= 32u;
    bool v45;
    if (v38) {
        v45 = true;
    } else {
        uint v41 = 1u << v20;
        bool v43 = v41 > 8u;
        v45 = v43;
    }
    if (v45) {
        device uint* constant* v48 = &v16->m0;
        device uint* v49 = *v48;
        device uint* v50 = &v49[1u];
        *v50 = 1u;
    }
    bool v51 = v20 != 0u;
    uint v53 = v20 / 2u;
    bool v54 = v53 > 1u;
    bool v55 = v51 && v54;
    if (v55) {
        device uint* constant* v58 = &v16->m0;
        device uint* v59 = *v58;
        device uint* v60 = &v59[2u];
        *v60 = 1u;
    }
    return;
}
