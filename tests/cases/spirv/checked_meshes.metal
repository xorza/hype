// main.counted
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S16;
struct S17;
struct S39;
struct S40;
struct S46;
struct S84;
struct A113;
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
struct S84 {
    S39 m0;
};
struct A113 {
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
    constant uint* v49 = &v45->m0;
    uint v50 = *v49;
    constant uint* v51 = &v45->m0;
    uint v52 = *v51;
    uint v55 = v52 + 1u;
    bool v56 = v50 <= 8u;
    bool v57 = !(v56);
    if (v57) {
        device uint* v61 = &v24->m0;
        *v61 = uint(f18);
        device uint* v62 = &v24->m1;
        uint v63 = v50 / 8u;
        uint v64 = 0u + v63;
        *v62 = v64;
    }
    uint v65 = v56 ? v50 : 0u;
    bool v66 = v55 <= 2u;
    bool v67 = !(v66);
    if (v67) {
        device uint* v70 = &v24->m0;
        *v70 = uint(f18);
        device uint* v71 = &v24->m1;
        uint v72 = v55 / 2u;
        uint v73 = 1u + v72;
        *v71 = v73;
    }
    uint v74 = v66 ? v55 : 0u;
    v37 = v65;
    v38 = v74;
    bool v75 = v65 != 0u;
    uint v76 = v75 ? v74 : 0u;
    made.set_primitive_count(v76);
    constant uint* v77 = &v45->m0;
    uint v78 = *v77;
    constant S39* v80 = &v45->m1;
    S39 v82 = *v80;
    S39 v83 = v82;
    S84 v85 = S84{v83};
    uint v86 = v37;
    bool v87 = v78 < v86;
    bool v88 = !(v87);
    if (v88) {
        device uint* v91 = &v24->m0;
        *v91 = uint(f18);
        device uint* v92 = &v24->m1;
        uint v93 = v78 / v86;
        uint v94 = 2u + v93;
        *v92 = v94;
    }
    uint v95 = v87 ? v78 : 0u;
    bool v96 = v78 < v86;
    if (v96) {
        S39 v99 = v85.m0;
        float v100 = v99.m0;
        float v101 = v99.m1;
        float v102 = v99.m2;
        float v103 = v99.m3;
        float4 v105 = float4(v100, v101, v102, v103);
        out.v30 = v105;
        made.set_vertex(v78, out);
    }
    constant uint* v108 = &v45->m0;
    uint v109 = *v108;
    constant uint* v110 = &v45->m0;
    uint v111 = *v110;
    A113 v114 = A113{{0u, 1u, v111}};
    uint v115 = v114.at[0];
    uint v116 = v114.at[1];
    uint v117 = v114.at[2];
    uint v118 = v38;
    bool v119 = v109 < v118;
    bool v120 = !(v119);
    if (v120) {
        device uint* v123 = &v24->m0;
        *v123 = uint(f18);
        device uint* v124 = &v24->m1;
        uint v125 = v109 / v118;
        uint v126 = 3u + v125;
        *v124 = v126;
    }
    uint v127 = v119 ? v109 : 0u;
    uint v128 = v37;
    bool v129 = v115 < v128;
    bool v131 = !(v129);
    if (v131) {
        device uint* v134 = &v24->m0;
        *v134 = uint(f18);
        device uint* v135 = &v24->m1;
        uint v136 = v115 / v128;
        uint v137 = 4u + v136;
        *v135 = v137;
    }
    uint v138 = v129 ? v115 : 0u;
    bool v139 = v116 < v128;
    bool v140 = !(v139);
    if (v140) {
        device uint* v143 = &v24->m0;
        *v143 = uint(f18);
        device uint* v144 = &v24->m1;
        uint v145 = v116 / v128;
        uint v146 = 4u + v145;
        *v144 = v146;
    }
    uint v147 = v139 ? v116 : 0u;
    bool v148 = v117 < v128;
    bool v149 = !(v148);
    if (v149) {
        device uint* v152 = &v24->m0;
        *v152 = uint(f18);
        device uint* v153 = &v24->m1;
        uint v154 = v117 / v128;
        uint v155 = 4u + v154;
        *v153 = v155;
    }
    uint v156 = v148 ? v117 : 0u;
    bool v157 = v109 < v118;
    bool v158 = v128 != 0u;
    bool v159 = v157 && v158;
    if (v159) {
        uint3 v162 = uint3(v138, v147, v156);
        made.set_index(v109 * 3 + 0, v162[0]);
        made.set_index(v109 * 3 + 1, v162[1]);
        made.set_index(v109 * 3 + 2, v162[2]);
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
struct S58;
struct A83;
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
struct S58 {
    S39 m0;
};
struct A83 {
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
    bool v50 = 3u != 0u;
    uint v51 = v50 ? 2u : 0u;
    made.set_primitive_count(v51);
    constant S39* v54 = &v45->m1;
    S39 v56 = *v54;
    S39 v57 = v56;
    S58 v59 = S58{v57};
    uint v60 = v37;
    bool v61 = 2u < v60;
    bool v62 = !(v61);
    if (v62) {
        device uint* v66 = &v24->m0;
        *v66 = uint(f18);
        device uint* v67 = &v24->m1;
        uint v68 = 2u / v60;
        uint v69 = 0u + v68;
        *v67 = v69;
    }
    uint v70 = v61 ? 2u : 0u;
    bool v71 = 2u < v60;
    if (v71) {
        S39 v74 = v59.m0;
        float v75 = v74.m0;
        float v76 = v74.m1;
        float v77 = v74.m2;
        float v78 = v74.m3;
        float4 v80 = float4(v75, v76, v77, v78);
        out.v30 = v80;
        made.set_vertex(2u, out);
    }
    A83 v84 = A83{{0u, 1u, 2u}};
    uint v85 = v84.at[0];
    uint v86 = v84.at[1];
    uint v87 = v84.at[2];
    uint v88 = v38;
    bool v89 = 1u < v88;
    bool v90 = !(v89);
    if (v90) {
        device uint* v93 = &v24->m0;
        *v93 = uint(f18);
        device uint* v94 = &v24->m1;
        uint v95 = 1u / v88;
        uint v96 = 1u + v95;
        *v94 = v96;
    }
    uint v97 = v89 ? 1u : 0u;
    uint v98 = v37;
    bool v99 = v85 < v98;
    bool v100 = !(v99);
    if (v100) {
        device uint* v103 = &v24->m0;
        *v103 = uint(f18);
        device uint* v104 = &v24->m1;
        uint v105 = v85 / v98;
        uint v106 = 2u + v105;
        *v104 = v106;
    }
    uint v107 = v99 ? v85 : 0u;
    bool v108 = v86 < v98;
    bool v109 = !(v108);
    if (v109) {
        device uint* v112 = &v24->m0;
        *v112 = uint(f18);
        device uint* v113 = &v24->m1;
        uint v114 = v86 / v98;
        uint v115 = 2u + v114;
        *v113 = v115;
    }
    uint v116 = v108 ? v86 : 0u;
    bool v117 = v87 < v98;
    bool v118 = !(v117);
    if (v118) {
        device uint* v121 = &v24->m0;
        *v121 = uint(f18);
        device uint* v122 = &v24->m1;
        uint v123 = v87 / v98;
        uint v124 = 2u + v123;
        *v122 = v124;
    }
    uint v125 = v117 ? v87 : 0u;
    bool v126 = 1u < v88;
    bool v127 = v98 != 0u;
    bool v128 = v126 && v127;
    if (v128) {
        uint3 v131 = uint3(v107, v116, v125);
        made.set_index(1u * 3 + 0, v131[0]);
        made.set_index(1u * 3 + 1, v131[1]);
        made.set_index(1u * 3 + 2, v131[2]);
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
