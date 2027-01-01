// main.many
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S10;
struct S21;
struct S49;
struct S105;
struct S7 {
    ulong m0;
};
struct S10 {
    S7 m0;
    S7 m1;
    uint m2;
};
struct S21 {
    uint m0;
    uint m1;
};
struct S49 {
    float m0;
    float m1;
    float m2;
};
struct S105 {
    float m0;
    float m1;
};
struct T62 { raytracing::instance_acceleration_structure it; };
kernel void main0(
    constant S10& v13 [[buffer(0)]]
) {
    S21 v25;
    raytracing::intersection_query<raytracing::triangle_data, raytracing::instancing> v60;
    uint v75;
    constant S10* v16 = &v13;
    constant uint* v19 = &v16->m2;
    uint v20 = *v19;
    S21 v22 = S21{0u, v20};
    v25 = v22;
    while (true) {
        thread uint* v31 = &v25.m0;
        uint v32 = *v31;
        thread uint* v34 = &v25.m1;
        uint v35 = *v34;
        bool v36 = v32 < v35;
        if (!v36) {
            break;
        }
        thread uint* v38 = &v25.m0;
        uint v39 = *v38;
        thread uint* v40 = &v25.m0;
        uint v41 = *v40;
        uint v42 = v41 + 1u;
        *v40 = v42;
        constant S7* v44 = &v16->m0;
        float v46 = float(v39);
        S49 v50 = S49{v46, 0.5f, 2.0f};
        S7 v52 = *v44;
        S7 v53 = v52;
        S49 v56 = S49{0.0f, 0.0f, -1.0f};
        ulong v61 = v53.m0;
        float v65 = v50.m0;
        float v66 = v50.m1;
        float v67 = v50.m2;
        float3 v68 = float3(v65, v66, v67);
        float v69 = v56.m0;
        float v70 = v56.m1;
        float v71 = v56.m2;
        float3 v72 = float3(v69, v70, v71);
        (&v60)->reset(raytracing::ray(v68, v72, 0.0f, 9.0f), reinterpret_cast<const device T62*>(v61)->it, 255u, [&]() { raytracing::intersection_params asked; asked.accept_any_intersection((0u & 4u) != 0u); return asked; }());
        v75 = 8u;
        while (true) {
            bool v80 = (&v60)->next();
            if (!v80) {
                break;
            }
            uint v82 = v75;
            uint v83 = v82 - 1u;
            v75 = v83;
            uint v84 = v75;
            bool v85 = v84 == 0u;
            if (v85) {
                (&v60)->abort();
            } else {
                (&v60)->commit_triangle_intersection();
            }
        }
        constant S7* v90 = &v16->m1;
        constant ulong* v92 = &v90->m0;
        ulong v93 = *v92;
        device float* v97 = reinterpret_cast<device float*>(v93);
        device float* v99 = &v97[v39];
        float v100 = (&v60)->get_committed_distance();
        float2 v102 = (&v60)->get_committed_triangle_barycentric_coord();
        float v103 = v102[0];
        float v104 = v102[1];
        S105 v106 = S105{v103, v104};
        float v107 = v106.m1;
        float v108 = v100 + v107;
        *v99 = v108;
    }
    return;
}
// main.two
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S10;
struct S23;
struct S7 {
    ulong m0;
};
struct S10 {
    S7 m0;
    S7 m1;
    uint m2;
};
struct S23 {
    float m0;
    float m1;
    float m2;
};
struct T35 { raytracing::instance_acceleration_structure it; };
kernel void main0(
    constant S10& v13 [[buffer(0)]]
) {
    raytracing::intersection_query<raytracing::triangle_data, raytracing::instancing> v33;
    raytracing::intersection_query<raytracing::triangle_data, raytracing::instancing> v53;
    raytracing::intersection_query<raytracing::triangle_data, raytracing::instancing> v92;
    raytracing::intersection_query<raytracing::triangle_data, raytracing::instancing> v122;
    constant S10* v16 = &v13;
    constant S7* v18 = &v16->m0;
    S23 v24 = S23{0.0f, 0.5f, 2.0f};
    S7 v26 = *v18;
    S7 v27 = v26;
    S23 v29 = S23{0.0f, 0.0f, -1.0f};
    ulong v34 = v27.m0;
    float v38 = v24.m0;
    float v39 = v24.m1;
    float v40 = v24.m2;
    float3 v41 = float3(v38, v39, v40);
    float v42 = v29.m0;
    float v43 = v29.m1;
    float v44 = v29.m2;
    float3 v45 = float3(v42, v43, v44);
    (&v33)->reset(raytracing::ray(v41, v45, 0.0f, 9.0f), reinterpret_cast<const device T35*>(v34)->it, 255u, [&]() { raytracing::intersection_params asked; asked.accept_any_intersection((0u & 4u) != 0u); return asked; }());
    constant S7* v47 = &v16->m0;
    S23 v49 = S23{1.0f, 0.5f, 2.0f};
    S7 v50 = *v47;
    S7 v51 = v50;
    S23 v52 = S23{0.0f, 0.0f, -1.0f};
    ulong v54 = v51.m0;
    float v56 = v49.m0;
    float v57 = v49.m1;
    float v58 = v49.m2;
    float3 v59 = float3(v56, v57, v58);
    float v60 = v52.m0;
    float v61 = v52.m1;
    float v62 = v52.m2;
    float3 v63 = float3(v60, v61, v62);
    (&v53)->reset(raytracing::ray(v59, v63, 0.0f, 9.0f), reinterpret_cast<const device T35*>(v54)->it, 255u, [&]() { raytracing::intersection_params asked; asked.accept_any_intersection((0u & 4u) != 0u); return asked; }());
    bool v65 = (&v53)->next();
    bool v66 = (&v33)->next();
    constant S7* v69 = &v16->m1;
    constant ulong* v71 = &v69->m0;
    ulong v72 = *v71;
    device float* v76 = reinterpret_cast<device float*>(v72);
    device float* v78 = &v76[0u];
    float v79 = (&v33)->get_committed_distance();
    float v80 = (&v53)->get_committed_distance();
    float v81 = v79 - v80;
    *v78 = v81;
    constant S7* v82 = &v16->m1;
    constant ulong* v83 = &v82->m0;
    ulong v84 = *v83;
    device float* v85 = reinterpret_cast<device float*>(v84);
    device float* v86 = &v85[1u];
    constant S7* v87 = &v16->m0;
    S23 v88 = S23{2.0f, 0.5f, 2.0f};
    S7 v89 = *v87;
    S7 v90 = v89;
    S23 v91 = S23{0.0f, 0.0f, -1.0f};
    ulong v93 = v90.m0;
    float v95 = v88.m0;
    float v96 = v88.m1;
    float v97 = v88.m2;
    float3 v98 = float3(v95, v96, v97);
    float v99 = v91.m0;
    float v100 = v91.m1;
    float v101 = v91.m2;
    float3 v102 = float3(v99, v100, v101);
    (&v92)->reset(raytracing::ray(v98, v102, 0.0f, 9.0f), reinterpret_cast<const device T35*>(v93)->it, 255u, [&]() { raytracing::intersection_params asked; asked.accept_any_intersection((0u & 4u) != 0u); return asked; }());
    bool v103 = (&v92)->next();
    float v107;
    if (v103) {
        v107 = 1.0f;
    } else {
        v107 = 0.0f;
    }
    *v86 = v107;
    constant S7* v108 = &v16->m1;
    constant ulong* v110 = &v108->m0;
    ulong v111 = *v110;
    device float* v112 = reinterpret_cast<device float*>(v111);
    device float* v113 = &v112[2u];
    uint v114 = (&v33)->get_candidate_primitive_id();
    float v115 = float(v114);
    *v113 = v115;
    constant S7* v116 = &v16->m0;
    S23 v118 = S23{3.0f, 0.5f, 2.0f};
    S7 v119 = *v116;
    S7 v120 = v119;
    S23 v121 = S23{0.0f, 0.0f, -1.0f};
    ulong v123 = v120.m0;
    float v125 = v118.m0;
    float v126 = v118.m1;
    float v127 = v118.m2;
    float3 v128 = float3(v125, v126, v127);
    float v129 = v121.m0;
    float v130 = v121.m1;
    float v131 = v121.m2;
    float3 v132 = float3(v129, v130, v131);
    (&v122)->reset(raytracing::ray(v128, v132, 0.0f, 9.0f), reinterpret_cast<const device T35*>(v123)->it, 255u, [&]() { raytracing::intersection_params asked; asked.accept_any_intersection((0u & 4u) != 0u); return asked; }());
    constant S7* v133 = &v16->m1;
    constant ulong* v135 = &v133->m0;
    ulong v136 = *v135;
    device float* v137 = reinterpret_cast<device float*>(v136);
    device float* v138 = &v137[3u];
    float v139 = (&v122)->get_committed_distance();
    *v138 = v139;
    return;
}
