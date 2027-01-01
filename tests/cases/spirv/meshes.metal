// main.rectangle
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct A14;
struct S23;
struct S24;
struct S31;
struct A53;
struct S57;
struct S72;
struct S73;
struct S112;
struct S114;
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
struct A53 {
    uint at[3];
};
struct S57 {
    A53 m0;
    A53 m1;
    A53 m2;
    uint m3;
};
struct S72 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S73 {
    S72 m0;
    S72 m1;
    float m2;
};
struct S112 {
    S72 m0;
    float m1;
};
struct S114 {
    S72 m0;
    S112 m1;
};
static_assert(sizeof(S73) == 36, "it lies as the program has it");
struct Out {
    float4 v12 [[position]];
    float4 v13 [[user(locn0)]];
    float v16 [[user(locn1)]];
};
[[mesh]] void main0(
    mesh<Out, void, 4, 2, topology::triangle> made,
    constant S24& v27 [[buffer(0)]],
    uint3 v34 [[thread_position_in_grid]],
    uint3 v39 [[threadgroup_position_in_grid]],
    uint3 v44 [[thread_position_in_threadgroup]],
    uint v50 [[thread_index_in_threadgroup]]
) {
    Out out;
    S57 v60;
    constant S24* v30 = &v27;
    uint3 v35 = v34;
    uint v36 = v35[0];
    uint v37 = v35[1];
    uint v38 = v35[2];
    uint3 v40 = v39;
    uint v41 = v40[0];
    uint v42 = v40[1];
    uint v43 = v40[2];
    uint3 v45 = v44;
    uint v46 = v45[0];
    uint v47 = v45[1];
    uint v48 = v45[2];
    uint v51 = v50;
    A53 v54 = A53{{v36, v37, v38}};
    A53 v55 = A53{{v41, v42, v43}};
    A53 v56 = A53{{v46, v47, v48}};
    S57 v58 = S57{v54, v55, v56, v51};
    v60 = v58;
    made.set_primitive_count(2u);
    constant S23* v62 = &v30->m0;
    thread A53* v65 = &v60.m1;
    thread uint* v67 = &v65->at[0u];
    uint v68 = *v67;
    constant ulong* v70 = &v62->m0;
    ulong v71 = *v70;
    device S73* v77 = reinterpret_cast<device S73*>(v71);
    device S73* v79 = &v77[v68];
    S73 v82 = *v79;
    S73 v83 = v82;
    thread uint* v84 = &v60.m3;
    uint v85 = *v84;
    uint v86 = v85 & 1u;
    bool v88 = v86 == 0u;
    float v96;
    if (v88) {
        S72 v92 = v83.m0;
        float v93 = v92.m0;
        v96 = v93;
    } else {
        S72 v94 = v83.m0;
        float v95 = v94.m2;
        v96 = v95;
    }
    uint v97 = v85 & 2u;
    bool v98 = v97 == 0u;
    float v106;
    if (v98) {
        S72 v102 = v83.m0;
        float v103 = v102.m1;
        v106 = v103;
    } else {
        S72 v104 = v83.m0;
        float v105 = v104.m3;
        v106 = v105;
    }
    float v107 = v83.m2;
    S72 v109 = S72{v96, v106, v107, 1.0f};
    S72 v110 = v83.m1;
    S112 v113 = S112{v110, 0.5f};
    S114 v115 = S114{v109, v113};
    S72 v116 = v115.m0;
    float v117 = v116.m0;
    float v118 = v116.m1;
    float v119 = v116.m2;
    float v120 = v116.m3;
    S112 v121 = v115.m1;
    S72 v122 = v121.m0;
    float v123 = v122.m0;
    float v124 = v122.m1;
    float v125 = v122.m2;
    float v126 = v122.m3;
    float v127 = v121.m1;
    float4 v128 = float4(v117, v118, v119, v120);
    out.v12 = v128;
    float4 v131 = float4(v123, v124, v125, v126);
    out.v13 = v131;
    out.v16 = v127;
    made.set_vertex(v85, out);
    bool v135 = v85 < 2u;
    if (v135) {
        bool v138 = v85 == 0u;
        A53 v144;
        if (v138) {
            A53 v142 = A53{{0u, 1u, 2u}};
            v144 = v142;
        } else {
            A53 v143 = A53{{2u, 1u, 3u}};
            v144 = v143;
        }
        uint v145 = v144.at[0];
        uint v146 = v144.at[1];
        uint v147 = v144.at[2];
        uint3 v148 = uint3(v145, v146, v147);
        made.set_index(v85 * 3 + 0, v148[0]);
        made.set_index(v85 * 3 + 1, v148[1]);
        made.set_index(v85 * 3 + 2, v148[2]);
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
struct A60;
struct S64;
struct S100;
struct S101;
struct S139;
struct S141;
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
struct A60 {
    uint at[3];
};
struct S64 {
    A60 m0;
    A60 m1;
    A60 m2;
    uint m3;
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
struct S139 {
    S100 m0;
    float m1;
};
struct S141 {
    S100 m0;
    S139 m1;
};
static_assert(sizeof(S101) == 36, "it lies as the program has it");
struct Out {
    float4 v12 [[position]];
    float4 v13 [[user(locn0)]];
    float v16 [[user(locn1)]];
};
[[mesh]] void main0(
    mesh<Out, void, 4, 2, topology::triangle> made,
    constant S24& v27 [[buffer(0)]],
    const object_data S35& v37 [[payload]],
    uint3 v41 [[thread_position_in_grid]],
    uint3 v46 [[threadgroup_position_in_grid]],
    uint3 v51 [[thread_position_in_threadgroup]],
    uint v57 [[thread_index_in_threadgroup]]
) {
    Out out;
    S64 v67;
    constant S24* v30 = &v27;
    uint3 v42 = v41;
    uint v43 = v42[0];
    uint v44 = v42[1];
    uint v45 = v42[2];
    uint3 v47 = v46;
    uint v48 = v47[0];
    uint v49 = v47[1];
    uint v50 = v47[2];
    uint3 v52 = v51;
    uint v53 = v52[0];
    uint v54 = v52[1];
    uint v55 = v52[2];
    uint v58 = v57;
    A60 v61 = A60{{v43, v44, v45}};
    A60 v62 = A60{{v48, v49, v50}};
    A60 v63 = A60{{v53, v54, v55}};
    S64 v65 = S64{v61, v62, v63, v58};
    v67 = v65;
    const object_data bool* v69 = &v37.m2;
    bool v70 = *v69;
    bool v79;
    if (v70) {
        const object_data S34* v74 = &v37.m3;
        S34 v75 = *v74;
        uint v76 = v75.m0;
        bool v77 = v76 == 0u;
        v79 = v77;
    } else {
        v79 = false;
    }
    uint v83;
    if (v79) {
        v83 = 4u;
    } else {
        v83 = 3u;
    }
    made.set_primitive_count(2u);
    constant S23* v85 = &v30->m0;
    const object_data A31* v87 = &v37.m0;
    thread A60* v90 = &v67.m1;
    thread uint* v92 = &v90->at[0u];
    uint v93 = *v92;
    const object_data uint* v95 = &v87->at[v93];
    uint v96 = *v95;
    constant ulong* v98 = &v85->m0;
    ulong v99 = *v98;
    device S101* v105 = reinterpret_cast<device S101*>(v99);
    device S101* v107 = &v105[v96];
    S101 v110 = *v107;
    S101 v111 = v110;
    thread uint* v112 = &v67.m3;
    uint v113 = *v112;
    uint v114 = v113 & 1u;
    bool v115 = v114 == 0u;
    float v123;
    if (v115) {
        S100 v119 = v111.m0;
        float v120 = v119.m0;
        v123 = v120;
    } else {
        S100 v121 = v111.m0;
        float v122 = v121.m2;
        v123 = v122;
    }
    uint v124 = v113 & 2u;
    bool v125 = v124 == 0u;
    float v133;
    if (v125) {
        S100 v129 = v111.m0;
        float v130 = v129.m1;
        v133 = v130;
    } else {
        S100 v131 = v111.m0;
        float v132 = v131.m3;
        v133 = v132;
    }
    float v134 = v111.m2;
    S100 v136 = S100{v123, v133, v134, 1.0f};
    S100 v137 = v111.m1;
    S139 v140 = S139{v137, 0.5f};
    S141 v142 = S141{v136, v140};
    S100 v143 = v142.m0;
    float v144 = v143.m0;
    float v145 = v143.m1;
    float v146 = v143.m2;
    float v147 = v143.m3;
    S139 v148 = v142.m1;
    S100 v149 = v148.m0;
    float v150 = v149.m0;
    float v151 = v149.m1;
    float v152 = v149.m2;
    float v153 = v149.m3;
    float v154 = v148.m1;
    float4 v155 = float4(v144, v145, v146, v147);
    out.v12 = v155;
    float4 v158 = float4(v150, v151, v152, v153);
    out.v13 = v158;
    out.v16 = v154;
    made.set_vertex(v113, out);
    bool v162 = v113 < 2u;
    if (v162) {
        bool v165 = v113 == 0u;
        A60 v171;
        if (v165) {
            A60 v169 = A60{{0u, 1u, 2u}};
            v171 = v169;
        } else {
            A60 v170 = A60{{2u, 1u, 3u}};
            v171 = v170;
        }
        uint v172 = v171.at[0];
        uint v173 = v171.at[1];
        uint v174 = v171.at[2];
        uint3 v175 = uint3(v172, v173, v174);
        made.set_index(v113 * 3 + 0, v175[0]);
        made.set_index(v113 * 3 + 1, v175[1]);
        made.set_index(v113 * 3 + 2, v175[2]);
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
struct S38;
struct S40;
struct A43;
struct A66;
struct S70;
struct S123;
struct S124;
struct S136;
struct S19 {
    ulong m0;
};
struct S20 {
    S19 m0;
    uint m1;
};
struct S33 {
};
struct S38 {
    uint m0;
    bool m1;
};
struct S40 {
    S38 m0;
};
struct A43 {
    uint at[8];
};
struct A66 {
    uint at[3];
};
struct S70 {
    A66 m0;
    A66 m1;
    A66 m2;
    uint m3;
};
struct S123 {
    float m0;
    float m1;
    float m2;
    float m3;
};
struct S124 {
    S123 m0;
    S123 m1;
    float m2;
};
struct S136 {
    S123 m0;
};
static_assert(sizeof(S124) == 36, "it lies as the program has it");
constant uint f0 [[function_constant(0)]];
constant uint f1 [[function_constant(1)]];
struct Out {
    float4 v12 [[position]];
};
[[mesh]] void main0(
    mesh<Out, void, 64, 32, topology::triangle> made,
    constant S20& v23 [[buffer(0)]],
    uint3 v47 [[thread_position_in_grid]],
    uint3 v52 [[threadgroup_position_in_grid]],
    uint3 v57 [[thread_position_in_threadgroup]],
    uint v63 [[thread_index_in_threadgroup]]
) {
    threadgroup A43 v45;
    Out out;
    S20 v32;
    S70 v73;
    uint v106;
    constant S20* v26 = &v23;
    S20 v29 = *v26;
    S20 v30 = v29;
    v32 = v30;
    S38 v39 = S38{uint(f0), (f1 != 0u)};
    S40 v41 = S40{v39};
    uint3 v48 = v47;
    uint v49 = v48[0];
    uint v50 = v48[1];
    uint v51 = v48[2];
    uint3 v53 = v52;
    uint v54 = v53[0];
    uint v55 = v53[1];
    uint v56 = v53[2];
    uint3 v58 = v57;
    uint v59 = v58[0];
    uint v60 = v58[1];
    uint v61 = v58[2];
    uint v64 = v63;
    A66 v67 = A66{{v49, v50, v51}};
    A66 v68 = A66{{v54, v55, v56}};
    A66 v69 = A66{{v59, v60, v61}};
    S70 v71 = S70{v67, v68, v69, v64};
    v73 = v71;
    thread uint* v76 = &v32.m1;
    S38 v77 = v41.m0;
    uint v78 = v77.m0;
    uint v79 = *v76;
    uint v80 = v79 + v78;
    *v76 = v80;
    thread uint* v81 = &v73.m3;
    uint v82 = *v81;
    threadgroup uint* v84 = &v45.at[v82];
    thread uint* v85 = &v73.m3;
    uint v86 = *v85;
    uint v88 = v86 * 2u;
    *v84 = v88;
    S70 v89 = v73;
    threadgroup_barrier(mem_flags::mem_threadgroup);
    thread uint* v91 = &v32.m1;
    uint v92 = *v91;
    bool v93 = v92 > 32u;
    uint v99;
    if (v93) {
        v99 = 0u;
    } else {
        thread uint* v97 = &v32.m1;
        uint v98 = *v97;
        v99 = v98;
    }
    uint v100 = v99 * 2u;
    made.set_primitive_count(v99);
    bool v101 = v99 == 0u;
    if (v101) {
        return;
    }
    thread uint* v104 = &v73.m3;
    uint v105 = *v104;
    v106 = v105;
    while (true) {
        uint v111 = v106;
        thread uint* v112 = &v32.m1;
        uint v113 = *v112;
        bool v114 = v111 < v113;
        if (!v114) {
            break;
        }
        uint v116 = v106;
        uint v117 = v116 * 2u;
        thread S19* v119 = &v32.m0;
        S19 v120 = *v119;
        uint v121 = v106;
        ulong v122 = v120.m0;
        device S124* v128 = reinterpret_cast<device S124*>(v122);
        device S124* v130 = &v128[v121];
        device S123* v132 = &v130->m0;
        S123 v134 = *v132;
        S123 v135 = v134;
        S136 v137 = S136{v135};
        S123 v138 = v137.m0;
        float v139 = v138.m0;
        float v140 = v138.m1;
        float v141 = v138.m2;
        float v142 = v138.m3;
        float4 v144 = float4(v139, v140, v141, v142);
        out.v12 = v144;
        made.set_vertex(v117, out);
        uint v147 = v106;
        uint v148 = v147 * 2u;
        uint v149 = v148 + 1u;
        thread S19* v150 = &v32.m0;
        S19 v151 = *v150;
        uint v152 = v106;
        ulong v153 = v151.m0;
        device S124* v154 = reinterpret_cast<device S124*>(v153);
        device S124* v155 = &v154[v152];
        device S123* v156 = &v155->m1;
        S123 v157 = *v156;
        S123 v158 = v157;
        S136 v159 = S136{v158};
        S123 v160 = v159.m0;
        float v161 = v160.m0;
        float v162 = v160.m1;
        float v163 = v160.m2;
        float v164 = v160.m3;
        float4 v166 = float4(v161, v162, v163, v164);
        out.v12 = v166;
        made.set_vertex(v149, out);
        uint v168 = v106;
        uint v169 = v168 + 8u;
        v106 = v169;
        uint v170 = v106;
        uint v171 = v106;
        uint v172 = v106;
        uint v173 = v172 + 1u;
        uint v174 = v106;
        uint v175 = v174 % 8u;
        threadgroup uint* v176 = &v45.at[v175];
        uint v177 = *v176;
        A66 v178 = A66{{v171, v173, v177}};
        uint v179 = v178.at[0];
        uint v180 = v178.at[1];
        uint v181 = v178.at[2];
        uint3 v182 = uint3(v179, v180, v181);
        made.set_index(v170 * 3 + 0, v182[0]);
        made.set_index(v170 * 3 + 1, v182[1]);
        made.set_index(v170 * 3 + 2, v182[2]);
    }
    return;
}
