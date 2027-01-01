// main.rectangle
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct A14;
struct S23;
struct S24;
struct S31;
struct S32;
struct A54;
struct S58;
struct S73;
struct S74;
struct S113;
struct S115;
struct A14 {
    float at[4];
};
struct S23 {
    ulong m0;
};
struct S24 {
    S23 m0;
    uint m1;
};
struct S31 {
};
struct S32 {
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
struct S73 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S74 {
    S73 m0;
    S73 m1;
    float m2;
};
struct S113 {
    S73 m0;
    float m1;
};
struct S115 {
    S73 m0;
    S113 m1;
};
static_assert(sizeof(S74) == 36, "it lies as the program has it");
struct Out {
    float4 v12 [[position]];
    float4 v13 [[user(locn0)]];
    float v16 [[user(locn1)]];
};
[[mesh]] void main0(
    mesh<Out, void, 4, 2, topology::triangle> made,
    constant S24& v27 [[buffer(0)]],
    uint3 v35 [[thread_position_in_grid]],
    uint3 v40 [[threadgroup_position_in_grid]],
    uint3 v45 [[thread_position_in_threadgroup]],
    uint v51 [[thread_index_in_threadgroup]]
) {
    Out out;
    S58 v61;
    constant S24* v30 = &v27;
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
    made.set_primitive_count(2u);
    constant S23* v63 = &v30->m0;
    thread A54* v66 = &v61.m1;
    thread uint* v68 = &v66->at[0u];
    uint v69 = *v68;
    constant ulong* v71 = &v63->m0;
    ulong v72 = *v71;
    device S74* v78 = reinterpret_cast<device S74*>(v72);
    device S74* v80 = &v78[v69];
    S74 v83 = *v80;
    S74 v84 = v83;
    thread uint* v85 = &v61.m3;
    uint v86 = *v85;
    uint v87 = v86 & 1u;
    bool v89 = v87 == 0u;
    float v97;
    if (v89) {
        S73 v93 = v84.m0;
        float v94 = v93.m0;
        v97 = v94;
    } else {
        S73 v95 = v84.m0;
        float v96 = v95.m2;
        v97 = v96;
    }
    uint v98 = v86 & 2u;
    bool v99 = v98 == 0u;
    float v107;
    if (v99) {
        S73 v103 = v84.m0;
        float v104 = v103.m1;
        v107 = v104;
    } else {
        S73 v105 = v84.m0;
        float v106 = v105.m3;
        v107 = v106;
    }
    float v108 = v84.m2;
    S73 v110 = S73{v97, v107, v108, 1.0f};
    S73 v111 = v84.m1;
    S113 v114 = S113{v111, 0.5f};
    S115 v116 = S115{v110, v114};
    S73 v117 = v116.m0;
    float v118 = v117.m0;
    float v119 = v117.m1;
    float v120 = v117.m2;
    float v121 = v117.m3;
    S113 v122 = v116.m1;
    S73 v123 = v122.m0;
    float v124 = v123.m0;
    float v125 = v123.m1;
    float v126 = v123.m2;
    float v127 = v123.m3;
    float v128 = v122.m1;
    float4 v129 = float4(v118, v119, v120, v121);
    out.v12 = v129;
    float4 v132 = float4(v124, v125, v126, v127);
    out.v13 = v132;
    out.v16 = v128;
    made.set_vertex(v86, out);
    bool v136 = v86 < 2u;
    if (v136) {
        bool v139 = v86 == 0u;
        A54 v145;
        if (v139) {
            A54 v143 = A54{{0u, 1u, 2u}};
            v145 = v143;
        } else {
            A54 v144 = A54{{2u, 1u, 3u}};
            v145 = v144;
        }
        uint v146 = v145.at[0];
        uint v147 = v145.at[1];
        uint v148 = v145.at[2];
        uint3 v149 = uint3(v146, v147, v148);
        made.set_index(v86 * 3 + 0, v149[0]);
        made.set_index(v86 * 3 + 1, v149[1]);
        made.set_index(v86 * 3 + 2, v149[2]);
    }
    return;
}
// main.choose
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S9;
struct A17;
struct S20;
struct S21;
struct A45;
struct S49;
struct S75;
struct S100;
struct S101;
struct S7 {
    ulong m0;
};
struct S9 {
    S7 m0;
    uint m1;
};
struct A17 {
    uint at[4];
};
struct S20 {
    uint m0;
    ushort m1;
};
struct S21 {
    A17 m0;
    uint m1;
    bool m2;
    S20 m3;
};
struct A45 {
    uint at[3];
};
struct S49 {
    A45 m0;
    A45 m1;
    A45 m2;
    uint m3;
};
struct S75 {
    uint m0;
    uint m1;
};
struct S100 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S101 {
    S100 m0;
    S100 m1;
    float m2;
};
static_assert(sizeof(S101) == 36, "it lies as the program has it");
[[object, max_total_threadgroups_per_mesh_grid(1024)]] void main0(
    mesh_grid_properties grid,
    constant S9& v12 [[buffer(0)]],
    object_data S21& v23 [[payload]],
    uint3 v26 [[thread_position_in_grid]],
    uint3 v31 [[threadgroup_position_in_grid]],
    uint3 v36 [[thread_position_in_threadgroup]],
    uint v42 [[thread_index_in_threadgroup]]
) {
    S49 v52;
    A45 v56;
    bool v58;
    uint v61;
    S75 v78;
    constant S9* v15 = &v12;
    uint3 v27 = v26;
    uint v28 = v27[0];
    uint v29 = v27[1];
    uint v30 = v27[2];
    uint3 v32 = v31;
    uint v33 = v32[0];
    uint v34 = v32[1];
    uint v35 = v32[2];
    uint3 v37 = v36;
    uint v38 = v37[0];
    uint v39 = v37[1];
    uint v40 = v37[2];
    uint v43 = v42;
    A45 v46 = A45{{v28, v29, v30}};
    A45 v47 = A45{{v33, v34, v35}};
    A45 v48 = A45{{v38, v39, v40}};
    S49 v50 = S49{v46, v47, v48, v43};
    v52 = v50;
    v58 = false;
    switch (0) { default: {
        v61 = 0u;
        constant uint* v64 = &v15->m1;
        uint v65 = *v64;
        bool v66 = v65 == 0u;
        if (v66) {
            A45 v69 = A45{{0u, 0u, 0u}};
            v56 = v69;
            break;
        }
        thread A45* v70 = &v52.m1;
        thread uint* v71 = &v70->at[0u];
        uint v72 = *v71;
        uint v73 = v72 * 4u;
        uint v74 = v73 + 4u;
        S75 v76 = S75{v73, v74};
        v78 = v76;
        while (true) {
            thread uint* v83 = &v78.m0;
            uint v84 = *v83;
            thread uint* v85 = &v78.m1;
            uint v86 = *v85;
            bool v87 = v84 < v86;
            if (!v87) {
                break;
            }
            thread uint* v89 = &v78.m0;
            uint v90 = *v89;
            thread uint* v91 = &v78.m0;
            uint v92 = *v91;
            uint v93 = v92 + 1u;
            *v91 = v93;
            constant S7* v95 = &v15->m0;
            constant ulong* v97 = &v95->m0;
            ulong v98 = *v97;
            device S101* v105 = reinterpret_cast<device S101*>(v98);
            device S101* v107 = &v105[v90];
            device S100* v109 = &v107->m1;
            device float* v111 = &v109->m3;
            float v112 = *v111;
            bool v114 = v112 > 0.0f;
            if (v114) {
                object_data A17* v118 = &v23.m0;
                uint v119 = v61;
                object_data uint* v121 = &v118->at[v119];
                *v121 = v90;
                uint v122 = v61;
                uint v123 = v122 + 1u;
                v61 = v123;
            }
        }
        object_data uint* v124 = &v23.m1;
        uint v125 = v61;
        *v124 = v125;
        object_data bool* v128 = &v23.m2;
        uint v129 = v61;
        bool v130 = v129 != 0u;
        *v128 = v130;
        object_data S20* v132 = &v23.m3;
        uint v133 = v61;
        bool v134 = v133 < 3u;
        S20 v142;
        if (v134) {
            S20 v139 = S20{0u, ushort(0)};
            v142 = v139;
        } else {
            S20 v141 = S20{1u, ushort(4)};
            v142 = v141;
        }
        *v132 = v142;
        uint v143 = v61;
        A45 v144 = A45{{v143, 1u, 1u}};
        v56 = v144;
        break;
    } }
    A45 v145 = v56;
    uint v146 = v145.at[0];
    uint v147 = v145.at[1];
    uint v148 = v145.at[2];
    grid.set_threadgroups_per_grid(uint3(v146, v147, v148));
    return;
}
// main.chosen
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct A14;
struct S23;
struct S24;
struct A31;
struct S34;
struct S35;
struct S38;
struct S39;
struct A61;
struct S65;
struct S101;
struct S102;
struct S140;
struct S142;
struct A14 {
    float at[4];
};
struct S23 {
    ulong m0;
};
struct S24 {
    S23 m0;
    uint m1;
};
struct A31 {
    uint at[4];
};
struct S34 {
    uint m0;
    ushort m1;
};
struct S35 {
    A31 m0;
    uint m1;
    bool m2;
    S34 m3;
};
struct S38 {
};
struct S39 {
};
struct A61 {
    uint at[3];
};
struct S65 {
    A61 m0;
    A61 m1;
    A61 m2;
    uint m3;
};
struct S101 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S102 {
    S101 m0;
    S101 m1;
    float m2;
};
struct S140 {
    S101 m0;
    float m1;
};
struct S142 {
    S101 m0;
    S140 m1;
};
static_assert(sizeof(S102) == 36, "it lies as the program has it");
struct Out {
    float4 v12 [[position]];
    float4 v13 [[user(locn0)]];
    float v16 [[user(locn1)]];
};
[[mesh]] void main0(
    mesh<Out, void, 4, 2, topology::triangle> made,
    constant S24& v27 [[buffer(0)]],
    const object_data S35& v37 [[payload]],
    uint3 v42 [[thread_position_in_grid]],
    uint3 v47 [[threadgroup_position_in_grid]],
    uint3 v52 [[thread_position_in_threadgroup]],
    uint v58 [[thread_index_in_threadgroup]]
) {
    Out out;
    S65 v68;
    constant S24* v30 = &v27;
    uint3 v43 = v42;
    uint v44 = v43[0];
    uint v45 = v43[1];
    uint v46 = v43[2];
    uint3 v48 = v47;
    uint v49 = v48[0];
    uint v50 = v48[1];
    uint v51 = v48[2];
    uint3 v53 = v52;
    uint v54 = v53[0];
    uint v55 = v53[1];
    uint v56 = v53[2];
    uint v59 = v58;
    A61 v62 = A61{{v44, v45, v46}};
    A61 v63 = A61{{v49, v50, v51}};
    A61 v64 = A61{{v54, v55, v56}};
    S65 v66 = S65{v62, v63, v64, v59};
    v68 = v66;
    const object_data bool* v70 = &v37.m2;
    bool v71 = *v70;
    bool v80;
    if (v71) {
        const object_data S34* v75 = &v37.m3;
        S34 v76 = *v75;
        uint v77 = v76.m0;
        bool v78 = v77 == 0u;
        v80 = v78;
    } else {
        v80 = false;
    }
    uint v84;
    if (v80) {
        v84 = 4u;
    } else {
        v84 = 3u;
    }
    made.set_primitive_count(2u);
    constant S23* v86 = &v30->m0;
    const object_data A31* v88 = &v37.m0;
    thread A61* v91 = &v68.m1;
    thread uint* v93 = &v91->at[0u];
    uint v94 = *v93;
    const object_data uint* v96 = &v88->at[v94];
    uint v97 = *v96;
    constant ulong* v99 = &v86->m0;
    ulong v100 = *v99;
    device S102* v106 = reinterpret_cast<device S102*>(v100);
    device S102* v108 = &v106[v97];
    S102 v111 = *v108;
    S102 v112 = v111;
    thread uint* v113 = &v68.m3;
    uint v114 = *v113;
    uint v115 = v114 & 1u;
    bool v116 = v115 == 0u;
    float v124;
    if (v116) {
        S101 v120 = v112.m0;
        float v121 = v120.m0;
        v124 = v121;
    } else {
        S101 v122 = v112.m0;
        float v123 = v122.m2;
        v124 = v123;
    }
    uint v125 = v114 & 2u;
    bool v126 = v125 == 0u;
    float v134;
    if (v126) {
        S101 v130 = v112.m0;
        float v131 = v130.m1;
        v134 = v131;
    } else {
        S101 v132 = v112.m0;
        float v133 = v132.m3;
        v134 = v133;
    }
    float v135 = v112.m2;
    S101 v137 = S101{v124, v134, v135, 1.0f};
    S101 v138 = v112.m1;
    S140 v141 = S140{v138, 0.5f};
    S142 v143 = S142{v137, v141};
    S101 v144 = v143.m0;
    float v145 = v144.m0;
    float v146 = v144.m1;
    float v147 = v144.m2;
    float v148 = v144.m3;
    S140 v149 = v143.m1;
    S101 v150 = v149.m0;
    float v151 = v150.m0;
    float v152 = v150.m1;
    float v153 = v150.m2;
    float v154 = v150.m3;
    float v155 = v149.m1;
    float4 v156 = float4(v145, v146, v147, v148);
    out.v12 = v156;
    float4 v159 = float4(v151, v152, v153, v154);
    out.v13 = v159;
    out.v16 = v155;
    made.set_vertex(v114, out);
    bool v163 = v114 < 2u;
    if (v163) {
        bool v166 = v114 == 0u;
        A61 v172;
        if (v166) {
            A61 v170 = A61{{0u, 1u, 2u}};
            v172 = v170;
        } else {
            A61 v171 = A61{{2u, 1u, 3u}};
            v172 = v171;
        }
        uint v173 = v172.at[0];
        uint v174 = v172.at[1];
        uint v175 = v172.at[2];
        uint3 v176 = uint3(v173, v174, v175);
        made.set_index(v114 * 3 + 0, v176[0]);
        made.set_index(v114 * 3 + 1, v176[1]);
        made.set_index(v114 * 3 + 2, v176[2]);
    }
    return;
}
// main.alike
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S9;
struct A37;
struct S41;
struct A46;
struct S52;
struct S54;
struct S7 {
    ulong m0;
};
struct S9 {
    S7 m0;
    uint m1;
};
struct A37 {
    uint at[3];
};
struct S41 {
    A37 m0;
    A37 m1;
    A37 m2;
    uint m3;
};
struct A46 {
    uint at[4];
};
struct S52 {
    uint m0;
    bool m1;
};
struct S54 {
    S52 m0;
};
constant uint f0 [[function_constant(0)]];
constant uint f1 [[function_constant(1)]];
[[object, max_total_threadgroups_per_mesh_grid(1024)]] void main0(
    mesh_grid_properties grid,
    constant S9& v12 [[buffer(0)]],
    uint3 v18 [[thread_position_in_grid]],
    uint3 v23 [[threadgroup_position_in_grid]],
    uint3 v28 [[thread_position_in_threadgroup]],
    uint v34 [[thread_index_in_threadgroup]]
) {
    threadgroup A46 v48;
    S41 v44;
    constant S9* v15 = &v12;
    uint3 v19 = v18;
    uint v20 = v19[0];
    uint v21 = v19[1];
    uint v22 = v19[2];
    uint3 v24 = v23;
    uint v25 = v24[0];
    uint v26 = v24[1];
    uint v27 = v24[2];
    uint3 v29 = v28;
    uint v30 = v29[0];
    uint v31 = v29[1];
    uint v32 = v29[2];
    uint v35 = v34;
    A37 v38 = A37{{v20, v21, v22}};
    A37 v39 = A37{{v25, v26, v27}};
    A37 v40 = A37{{v30, v31, v32}};
    S41 v42 = S41{v38, v39, v40, v35};
    v44 = v42;
    S52 v53 = S52{uint(f0), (f1 != 0u)};
    S54 v55 = S54{v53};
    thread uint* v57 = &v44.m3;
    uint v58 = *v57;
    threadgroup uint* v60 = &v48.at[v58];
    thread A37* v62 = &v44.m0;
    thread uint* v64 = &v62->at[1u];
    uint v65 = *v64;
    *v60 = v65;
    S41 v66 = v44;
    threadgroup_barrier(mem_flags::mem_threadgroup);
    S52 v69 = v55.m0;
    uint v70 = v69.m0;
    A37 v71 = A37{{v70, 2u, 1u}};
    uint v72 = v71.at[0];
    uint v73 = v71.at[1];
    uint v74 = v71.at[2];
    grid.set_threadgroups_per_grid(uint3(v72, v73, v74));
    return;
}
// main.bare
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S19;
struct S20;
struct S33;
struct S34;
struct S39;
struct S41;
struct A44;
struct A67;
struct S71;
struct S124;
struct S125;
struct S138;
struct S19 {
    ulong m0;
};
struct S20 {
    S19 m0;
    uint m1;
};
struct S33 {
};
struct S34 {
};
struct S39 {
    uint m0;
    bool m1;
};
struct S41 {
    S39 m0;
};
struct A44 {
    uint at[8];
};
struct A67 {
    uint at[3];
};
struct S71 {
    A67 m0;
    A67 m1;
    A67 m2;
    uint m3;
};
struct S124 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S125 {
    S124 m0;
    S124 m1;
    float m2;
};
struct S138 {
    S124 m0;
};
static_assert(sizeof(S125) == 36, "it lies as the program has it");
constant uint f0 [[function_constant(0)]];
constant uint f1 [[function_constant(1)]];
struct Out {
    float4 v12 [[position]];
};
[[mesh]] void main0(
    mesh<Out, void, 64, 32, topology::triangle> made,
    constant S20& v23 [[buffer(0)]],
    uint3 v48 [[thread_position_in_grid]],
    uint3 v53 [[threadgroup_position_in_grid]],
    uint3 v58 [[thread_position_in_threadgroup]],
    uint v64 [[thread_index_in_threadgroup]]
) {
    threadgroup A44 v46;
    Out out;
    S20 v32;
    S71 v74;
    uint v107;
    constant S20* v26 = &v23;
    S20 v29 = *v26;
    S20 v30 = v29;
    v32 = v30;
    S39 v40 = S39{uint(f0), (f1 != 0u)};
    S41 v42 = S41{v40};
    uint3 v49 = v48;
    uint v50 = v49[0];
    uint v51 = v49[1];
    uint v52 = v49[2];
    uint3 v54 = v53;
    uint v55 = v54[0];
    uint v56 = v54[1];
    uint v57 = v54[2];
    uint3 v59 = v58;
    uint v60 = v59[0];
    uint v61 = v59[1];
    uint v62 = v59[2];
    uint v65 = v64;
    A67 v68 = A67{{v50, v51, v52}};
    A67 v69 = A67{{v55, v56, v57}};
    A67 v70 = A67{{v60, v61, v62}};
    S71 v72 = S71{v68, v69, v70, v65};
    v74 = v72;
    thread uint* v77 = &v32.m1;
    S39 v78 = v42.m0;
    uint v79 = v78.m0;
    uint v80 = *v77;
    uint v81 = v80 + v79;
    *v77 = v81;
    thread uint* v82 = &v74.m3;
    uint v83 = *v82;
    threadgroup uint* v85 = &v46.at[v83];
    thread uint* v86 = &v74.m3;
    uint v87 = *v86;
    uint v89 = v87 * 2u;
    *v85 = v89;
    S71 v90 = v74;
    threadgroup_barrier(mem_flags::mem_threadgroup);
    thread uint* v92 = &v32.m1;
    uint v93 = *v92;
    bool v94 = v93 > 32u;
    uint v100;
    if (v94) {
        v100 = 0u;
    } else {
        thread uint* v98 = &v32.m1;
        uint v99 = *v98;
        v100 = v99;
    }
    uint v101 = v100 * 2u;
    made.set_primitive_count(v100);
    bool v102 = v100 == 0u;
    if (v102) {
        return;
    }
    thread uint* v105 = &v74.m3;
    uint v106 = *v105;
    v107 = v106;
    while (true) {
        uint v112 = v107;
        thread uint* v113 = &v32.m1;
        uint v114 = *v113;
        bool v115 = v112 < v114;
        if (!v115) {
            break;
        }
        uint v117 = v107;
        uint v118 = v117 * 2u;
        thread S19* v120 = &v32.m0;
        S19 v121 = *v120;
        uint v122 = v107;
        ulong v123 = v121.m0;
        device S125* v129 = reinterpret_cast<device S125*>(v123);
        device S125* v131 = &v129[v122];
        device S124* v133 = &v131->m0;
        S124 v135 = *v133;
        S124 v136 = v135;
        S138 v139 = S138{v136};
        S124 v140 = v139.m0;
        float v141 = v140.m0;
        float v142 = v140.m1;
        float v143 = v140.m2;
        float v144 = v140.m3;
        float4 v146 = float4(v141, v142, v143, v144);
        out.v12 = v146;
        made.set_vertex(v118, out);
        uint v149 = v107;
        uint v150 = v149 * 2u;
        uint v151 = v150 + 1u;
        thread S19* v152 = &v32.m0;
        S19 v153 = *v152;
        uint v154 = v107;
        ulong v155 = v153.m0;
        device S125* v156 = reinterpret_cast<device S125*>(v155);
        device S125* v157 = &v156[v154];
        device S124* v158 = &v157->m1;
        S124 v159 = *v158;
        S124 v160 = v159;
        S138 v161 = S138{v160};
        S124 v162 = v161.m0;
        float v163 = v162.m0;
        float v164 = v162.m1;
        float v165 = v162.m2;
        float v166 = v162.m3;
        float4 v168 = float4(v163, v164, v165, v166);
        out.v12 = v168;
        made.set_vertex(v151, out);
        uint v170 = v107;
        uint v171 = v170 + 8u;
        v107 = v171;
        uint v172 = v107;
        uint v173 = v107;
        uint v174 = v107;
        uint v175 = v174 + 1u;
        uint v176 = v107;
        uint v177 = v176 % 8u;
        threadgroup uint* v178 = &v46.at[v177];
        uint v179 = *v178;
        A67 v180 = A67{{v173, v175, v179}};
        uint v181 = v180.at[0];
        uint v182 = v180.at[1];
        uint v183 = v180.at[2];
        uint3 v184 = uint3(v181, v182, v183);
        made.set_index(v172 * 3 + 0, v184[0]);
        made.set_index(v172 * 3 + 1, v184[1]);
        made.set_index(v172 * 3 + 2, v184[2]);
    }
    return;
}
