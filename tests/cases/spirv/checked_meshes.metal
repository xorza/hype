// main.counted
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S16;
struct S17;
struct S39;
struct S40;
struct S46;
struct S47;
struct S86;
struct A115;
struct S16 {
    ulong m0;
};
struct S17 {
    uint m0;
    uint m1;
    S16 m2;
};
struct S39 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S40 {
    uint m0;
    S39 m1;
};
struct S46 {
};
struct S47 {
};
struct S86 {
    S39 m0;
};
struct A115 {
    uint at[3];
};
static_assert(sizeof(S17) == 16, "it lies as the program has it");
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
struct Out {
    float4 v30 [[position]];
};
[[mesh]] void main0(
    mesh<Out, void, 8, 2, topology::triangle> made,
    constant S40& v43 [[buffer(0)]]
) {
    Out out;
    uint v37;
    uint v38;
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S17* v21 = reinterpret_cast<device S17*>(v15);
    device S17* v24 = &v21[0u];
    constant S40* v45 = &v43;
    constant uint* v50 = &v45->m0;
    uint v51 = *v50;
    constant uint* v52 = &v45->m0;
    uint v53 = *v52;
    uint v56 = v53 + 1u;
    bool v57 = v51 <= 8u;
    bool v58 = !(v57);
    if (v58) {
        device uint* v62 = &v24->m0;
        *v62 = uint(f18);
        device uint* v63 = &v24->m1;
        uint v64 = v51 / 8u;
        uint v65 = 0u + v64;
        *v63 = v65;
    }
    uint v66 = v57 ? v51 : 0u;
    bool v67 = v56 <= 2u;
    bool v68 = !(v67);
    if (v68) {
        device uint* v71 = &v24->m0;
        *v71 = uint(f18);
        device uint* v72 = &v24->m1;
        uint v73 = v56 / 2u;
        uint v74 = 1u + v73;
        *v72 = v74;
    }
    uint v75 = v67 ? v56 : 0u;
    v37 = v66;
    v38 = v75;
    bool v76 = v66 != 0u;
    uint v77 = v76 ? v75 : 0u;
    made.set_primitive_count(v77);
    constant uint* v78 = &v45->m0;
    uint v79 = *v78;
    constant S39* v81 = &v45->m1;
    S39 v83 = *v81;
    S39 v84 = v83;
    S86 v87 = S86{v84};
    uint v88 = v37;
    bool v89 = v79 < v88;
    bool v90 = !(v89);
    if (v90) {
        device uint* v93 = &v24->m0;
        *v93 = uint(f18);
        device uint* v94 = &v24->m1;
        uint v95 = v79 / v88;
        uint v96 = 2u + v95;
        *v94 = v96;
    }
    uint v97 = v89 ? v79 : 0u;
    bool v98 = v79 < v88;
    if (v98) {
        S39 v101 = v87.m0;
        float v102 = v101.m0;
        float v103 = v101.m1;
        float v104 = v101.m2;
        float v105 = v101.m3;
        float4 v107 = float4(v102, v103, v104, v105);
        out.v30 = v107;
        made.set_vertex(v79, out);
    }
    constant uint* v110 = &v45->m0;
    uint v111 = *v110;
    constant uint* v112 = &v45->m0;
    uint v113 = *v112;
    A115 v116 = A115{{0u, 1u, v113}};
    uint v117 = v116.at[0];
    uint v118 = v116.at[1];
    uint v119 = v116.at[2];
    uint v120 = v38;
    bool v121 = v111 < v120;
    bool v122 = !(v121);
    if (v122) {
        device uint* v125 = &v24->m0;
        *v125 = uint(f18);
        device uint* v126 = &v24->m1;
        uint v127 = v111 / v120;
        uint v128 = 3u + v127;
        *v126 = v128;
    }
    uint v129 = v121 ? v111 : 0u;
    uint v130 = v37;
    bool v131 = v117 < v130;
    bool v133 = !(v131);
    if (v133) {
        device uint* v136 = &v24->m0;
        *v136 = uint(f18);
        device uint* v137 = &v24->m1;
        uint v138 = v117 / v130;
        uint v139 = 4u + v138;
        *v137 = v139;
    }
    uint v140 = v131 ? v117 : 0u;
    bool v141 = v118 < v130;
    bool v142 = !(v141);
    if (v142) {
        device uint* v145 = &v24->m0;
        *v145 = uint(f18);
        device uint* v146 = &v24->m1;
        uint v147 = v118 / v130;
        uint v148 = 4u + v147;
        *v146 = v148;
    }
    uint v149 = v141 ? v118 : 0u;
    bool v150 = v119 < v130;
    bool v151 = !(v150);
    if (v151) {
        device uint* v154 = &v24->m0;
        *v154 = uint(f18);
        device uint* v155 = &v24->m1;
        uint v156 = v119 / v130;
        uint v157 = 4u + v156;
        *v155 = v157;
    }
    uint v158 = v150 ? v119 : 0u;
    bool v159 = v111 < v120;
    bool v160 = v130 != 0u;
    bool v161 = v159 && v160;
    if (v161) {
        uint3 v164 = uint3(v140, v149, v158);
        made.set_index(v111 * 3 + 0, v164[0]);
        made.set_index(v111 * 3 + 1, v164[1]);
        made.set_index(v111 * 3 + 2, v164[2]);
    }
    return;
}
// check 0: src/main.hype:121:34: the mesh has {0} corners and its marker says {1}
// check 1: src/main.hype:121:46: the mesh has {0} triangles and its marker says {1}
// check 2: src/main.hype:122:21: index out of bounds: {0} of {1}
// check 3: src/main.hype:123:23: index out of bounds: {0} of {1}
// check 4: src/main.hype:123:35: index out of bounds: {0} of {1}
// main.fixed
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S16;
struct S17;
struct S39;
struct S40;
struct S46;
struct S47;
struct S60;
struct A85;
struct S16 {
    ulong m0;
};
struct S17 {
    uint m0;
    uint m1;
    S16 m2;
};
struct S39 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S40 {
    uint m0;
    S39 m1;
};
struct S46 {
};
struct S47 {
};
struct S60 {
    S39 m0;
};
struct A85 {
    uint at[3];
};
static_assert(sizeof(S17) == 16, "it lies as the program has it");
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
struct Out {
    float4 v30 [[position]];
};
[[mesh]] void main0(
    mesh<Out, void, 8, 2, topology::triangle> made,
    constant S40& v43 [[buffer(0)]]
) {
    Out out;
    uint v37;
    uint v38;
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S17* v21 = reinterpret_cast<device S17*>(v15);
    device S17* v24 = &v21[0u];
    constant S40* v45 = &v43;
    v37 = 3u;
    v38 = 2u;
    bool v51 = 3u != 0u;
    uint v52 = v51 ? 2u : 0u;
    made.set_primitive_count(v52);
    constant S39* v55 = &v45->m1;
    S39 v57 = *v55;
    S39 v58 = v57;
    S60 v61 = S60{v58};
    uint v62 = v37;
    bool v63 = 2u < v62;
    bool v64 = !(v63);
    if (v64) {
        device uint* v68 = &v24->m0;
        *v68 = uint(f18);
        device uint* v69 = &v24->m1;
        uint v70 = 2u / v62;
        uint v71 = 0u + v70;
        *v69 = v71;
    }
    uint v72 = v63 ? 2u : 0u;
    bool v73 = 2u < v62;
    if (v73) {
        S39 v76 = v61.m0;
        float v77 = v76.m0;
        float v78 = v76.m1;
        float v79 = v76.m2;
        float v80 = v76.m3;
        float4 v82 = float4(v77, v78, v79, v80);
        out.v30 = v82;
        made.set_vertex(2u, out);
    }
    A85 v86 = A85{{0u, 1u, 2u}};
    uint v87 = v86.at[0];
    uint v88 = v86.at[1];
    uint v89 = v86.at[2];
    uint v90 = v38;
    bool v91 = 1u < v90;
    bool v92 = !(v91);
    if (v92) {
        device uint* v95 = &v24->m0;
        *v95 = uint(f18);
        device uint* v96 = &v24->m1;
        uint v97 = 1u / v90;
        uint v98 = 1u + v97;
        *v96 = v98;
    }
    uint v99 = v91 ? 1u : 0u;
    uint v100 = v37;
    bool v101 = v87 < v100;
    bool v102 = !(v101);
    if (v102) {
        device uint* v105 = &v24->m0;
        *v105 = uint(f18);
        device uint* v106 = &v24->m1;
        uint v107 = v87 / v100;
        uint v108 = 2u + v107;
        *v106 = v108;
    }
    uint v109 = v101 ? v87 : 0u;
    bool v110 = v88 < v100;
    bool v111 = !(v110);
    if (v111) {
        device uint* v114 = &v24->m0;
        *v114 = uint(f18);
        device uint* v115 = &v24->m1;
        uint v116 = v88 / v100;
        uint v117 = 2u + v116;
        *v115 = v117;
    }
    uint v118 = v110 ? v88 : 0u;
    bool v119 = v89 < v100;
    bool v120 = !(v119);
    if (v120) {
        device uint* v123 = &v24->m0;
        *v123 = uint(f18);
        device uint* v124 = &v24->m1;
        uint v125 = v89 / v100;
        uint v126 = 2u + v125;
        *v124 = v126;
    }
    uint v127 = v119 ? v89 : 0u;
    bool v128 = 1u < v90;
    bool v129 = v100 != 0u;
    bool v130 = v128 && v129;
    if (v130) {
        uint3 v133 = uint3(v109, v118, v127);
        made.set_index(1u * 3 + 0, v133[0]);
        made.set_index(1u * 3 + 1, v133[1]);
        made.set_index(1u * 3 + 2, v133[2]);
    }
    return;
}
// check 0: src/main.hype:129:21: index out of bounds: {0} of {1}
// check 1: src/main.hype:130:23: index out of bounds: {0} of {1}
// check 2: src/main.hype:130:26: index out of bounds: {0} of {1}
// main.starts
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S16;
struct S17;
struct S26;
struct S27;
struct A36;
struct S16 {
    ulong m0;
};
struct S17 {
    uint m0;
    uint m1;
    S16 m2;
};
struct S26 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S27 {
    uint m0;
    S26 m1;
};
struct A36 {
    uint at[3];
};
static_assert(sizeof(S17) == 16, "it lies as the program has it");
constant uint f16 [[function_constant(16)]];
constant uint f17 [[function_constant(17)]];
constant uint f18 [[function_constant(18)]];
[[object, max_total_threadgroups_per_mesh_grid(1024)]] void main0(
    mesh_grid_properties grid,
    constant S27& v30 [[buffer(0)]]
) {
    A36 v38;
    bool v41;
    ulong v11 = ulong(uint(f16));
    ulong v12 = ulong(uint(f17));
    ulong v14 = v12 << ulong(32ul);
    ulong v15 = v11 | v14;
    device S17* v21 = reinterpret_cast<device S17*>(v15);
    device S17* v24 = &v21[0u];
    constant S27* v32 = &v30;
    v41 = false;
    switch (0) { default: {
        constant uint* v44 = &v32->m0;
        uint v45 = *v44;
        bool v47 = v45 == 7u;
        if (v47) {
            A36 v52 = A36{{1u, 2u, 3u}};
            uint v53 = v52.at[0];
            uint v54 = v52.at[1];
            uint v55 = v52.at[2];
            bool v58 = v53 <= 1024u;
            bool v59 = true && v58;
            uint v60 = v58 ? 1u : v53;
            uint v61 = 1u * v53;
            bool v62 = v54 <= 1024u;
            bool v63 = v59 && v62;
            uint v64 = v62 ? v60 : v54;
            uint v65 = v61 * v54;
            bool v66 = v55 <= 1024u;
            bool v67 = v63 && v66;
            uint v68 = v66 ? v64 : v55;
            uint v69 = v65 * v55;
            uint v70 = v67 ? v69 : v68;
            bool v71 = v69 <= 1024u;
            bool v72 = v67 && v71;
            bool v73 = !(v72);
            if (v73) {
                device uint* v77 = &v24->m0;
                *v77 = uint(f18);
                device uint* v78 = &v24->m1;
                uint v79 = v70 / 1024u;
                uint v80 = 0u + v79;
                *v78 = v80;
            }
            uint v81 = v72 ? v53 : 0u;
            uint v82 = v72 ? v54 : 0u;
            uint v83 = v72 ? v55 : 0u;
            A36 v84 = A36{{v81, v82, v83}};
            v38 = v84;
            break;
        }
        constant uint* v85 = &v32->m0;
        uint v86 = *v85;
        constant uint* v87 = &v32->m0;
        uint v88 = *v87;
        A36 v89 = A36{{v86, v88, 1u}};
        uint v90 = v89.at[0];
        uint v91 = v89.at[1];
        uint v92 = v89.at[2];
        bool v93 = v90 <= 1024u;
        bool v94 = true && v93;
        uint v95 = v93 ? 1u : v90;
        uint v96 = 1u * v90;
        bool v97 = v91 <= 1024u;
        bool v98 = v94 && v97;
        uint v99 = v97 ? v95 : v91;
        uint v100 = v96 * v91;
        bool v101 = v92 <= 1024u;
        bool v102 = v98 && v101;
        uint v103 = v101 ? v99 : v92;
        uint v104 = v100 * v92;
        uint v105 = v102 ? v104 : v103;
        bool v106 = v104 <= 1024u;
        bool v107 = v102 && v106;
        bool v108 = !(v107);
        if (v108) {
            device uint* v111 = &v24->m0;
            *v111 = uint(f18);
            device uint* v112 = &v24->m1;
            uint v113 = v105 / 1024u;
            uint v114 = 1u + v113;
            *v112 = v114;
        }
        uint v115 = v107 ? v90 : 0u;
        uint v116 = v107 ? v91 : 0u;
        uint v117 = v107 ? v92 : 0u;
        A36 v118 = A36{{v115, v116, v117}};
        v38 = v118;
        break;
    } }
    A36 v119 = v38;
    uint v120 = v119.at[0];
    uint v121 = v119.at[1];
    uint v122 = v119.at[2];
    grid.set_threadgroups_per_grid(uint3(v120, v121, v122));
    return;
}
// check 0: src/main.hype:135:16: the task starts {0} groups of meshes, along one side or in all, and {1} is the most
// check 1: src/main.hype:137:5: the task starts {0} groups of meshes, along one side or in all, and {1} is the most
