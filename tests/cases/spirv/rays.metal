// main.many
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S10;
struct S24;
struct S51;
struct S101;
struct S7 {
    ulong m0;
};
struct S10 {
    S7 m0;
    device float* m1;
    uint m2;
};
struct S24 {
    uint m0;
    uint m1;
};
struct S51 {
    float m0;
    float m1;
    float m2;
};
struct S101 {
    float m0;
    float m1;
};
struct T64 { raytracing::instance_acceleration_structure it; };
kernel void main0(
    constant S10& v16 [[buffer(0)]]
) {
    S24 v28;
    raytracing::intersection_query<raytracing::triangle_data, raytracing::instancing> v62;
    uint v77;
    constant S10* v19 = &v16;
    constant uint* v22 = &v19->m2;
    uint v23 = *v22;
    S24 v25 = S24{0u, v23};
    v28 = v25;
    while (true) {
        thread uint* v34 = &v28.m0;
        uint v35 = *v34;
        thread uint* v37 = &v28.m1;
        uint v38 = *v37;
        bool v39 = v35 < v38;
        if (!v39) {
            break;
        }
        thread uint* v41 = &v28.m0;
        uint v42 = *v41;
        thread uint* v43 = &v28.m0;
        uint v44 = *v43;
        uint v45 = v44 + 1u;
        *v43 = v45;
        constant S7* v47 = &v19->m0;
        float v48 = float(v42);
        S51 v52 = S51{v48, 0.5f, 2.0f};
        S7 v54 = *v47;
        S7 v55 = v54;
        S51 v58 = S51{0.0f, 0.0f, -1.0f};
        ulong v63 = v55.m0;
        float v67 = v52.m0;
        float v68 = v52.m1;
        float v69 = v52.m2;
        float3 v70 = float3(v67, v68, v69);
        float v71 = v58.m0;
        float v72 = v58.m1;
        float v73 = v58.m2;
        float3 v74 = float3(v71, v72, v73);
        (&v62)->reset(raytracing::ray(v70, v74, 0.0f, 9.0f), reinterpret_cast<const device T64*>(v63)->it, 255u, [&]() { raytracing::intersection_params asked; asked.accept_any_intersection((0u & 4u) != 0u); return asked; }());
        v77 = 8u;
        while (true) {
            bool v82 = (&v62)->next();
            if (!v82) {
                break;
            }
            uint v84 = v77;
            uint v85 = v84 - 1u;
            v77 = v85;
            uint v86 = v77;
            bool v87 = v86 == 0u;
            if (v87) {
                (&v62)->abort();
            } else {
                (&v62)->commit_triangle_intersection();
            }
        }
        device float* constant* v92 = &v19->m1;
        device float* v93 = *v92;
        device float* v95 = &v93[v42];
        float v96 = (&v62)->get_committed_distance();
        float2 v98 = (&v62)->get_committed_triangle_barycentric_coord();
        float v99 = v98[0];
        float v100 = v98[1];
        S101 v102 = S101{v99, v100};
        float v103 = v102.m1;
        float v104 = v96 + v103;
        *v95 = v104;
    }
    return;
}
// main.two
#include <metal_stdlib>
#pragma METAL fp math_mode(fast)
using namespace metal;
struct S7;
struct S10;
struct S25;
struct S7 {
    ulong m0;
};
struct S10 {
    S7 m0;
    device float* m1;
    uint m2;
};
struct S25 {
    float m0;
    float m1;
    float m2;
};
struct T37 { raytracing::instance_acceleration_structure it; };
kernel void main0(
    constant S10& v16 [[buffer(0)]]
) {
    raytracing::intersection_query<raytracing::triangle_data, raytracing::instancing> v35;
    raytracing::intersection_query<raytracing::triangle_data, raytracing::instancing> v55;
    raytracing::intersection_query<raytracing::triangle_data, raytracing::instancing> v86;
    raytracing::intersection_query<raytracing::triangle_data, raytracing::instancing> v114;
    constant S10* v19 = &v16;
    constant S7* v21 = &v19->m0;
    S25 v26 = S25{0.0f, 0.5f, 2.0f};
    S7 v28 = *v21;
    S7 v29 = v28;
    S25 v31 = S25{0.0f, 0.0f, -1.0f};
    ulong v36 = v29.m0;
    float v40 = v26.m0;
    float v41 = v26.m1;
    float v42 = v26.m2;
    float3 v43 = float3(v40, v41, v42);
    float v44 = v31.m0;
    float v45 = v31.m1;
    float v46 = v31.m2;
    float3 v47 = float3(v44, v45, v46);
    (&v35)->reset(raytracing::ray(v43, v47, 0.0f, 9.0f), reinterpret_cast<const device T37*>(v36)->it, 255u, [&]() { raytracing::intersection_params asked; asked.accept_any_intersection((0u & 4u) != 0u); return asked; }());
    constant S7* v49 = &v19->m0;
    S25 v51 = S25{1.0f, 0.5f, 2.0f};
    S7 v52 = *v49;
    S7 v53 = v52;
    S25 v54 = S25{0.0f, 0.0f, -1.0f};
    ulong v56 = v53.m0;
    float v58 = v51.m0;
    float v59 = v51.m1;
    float v60 = v51.m2;
    float3 v61 = float3(v58, v59, v60);
    float v62 = v54.m0;
    float v63 = v54.m1;
    float v64 = v54.m2;
    float3 v65 = float3(v62, v63, v64);
    (&v55)->reset(raytracing::ray(v61, v65, 0.0f, 9.0f), reinterpret_cast<const device T37*>(v56)->it, 255u, [&]() { raytracing::intersection_params asked; asked.accept_any_intersection((0u & 4u) != 0u); return asked; }());
    bool v67 = (&v55)->next();
    bool v68 = (&v35)->next();
    device float* constant* v71 = &v19->m1;
    device float* v72 = *v71;
    device float* v74 = &v72[0u];
    float v75 = (&v35)->get_committed_distance();
    float v76 = (&v55)->get_committed_distance();
    float v77 = v75 - v76;
    *v74 = v77;
    device float* constant* v78 = &v19->m1;
    device float* v79 = *v78;
    device float* v80 = &v79[1u];
    constant S7* v81 = &v19->m0;
    S25 v82 = S25{2.0f, 0.5f, 2.0f};
    S7 v83 = *v81;
    S7 v84 = v83;
    S25 v85 = S25{0.0f, 0.0f, -1.0f};
    ulong v87 = v84.m0;
    float v89 = v82.m0;
    float v90 = v82.m1;
    float v91 = v82.m2;
    float3 v92 = float3(v89, v90, v91);
    float v93 = v85.m0;
    float v94 = v85.m1;
    float v95 = v85.m2;
    float3 v96 = float3(v93, v94, v95);
    (&v86)->reset(raytracing::ray(v92, v96, 0.0f, 9.0f), reinterpret_cast<const device T37*>(v87)->it, 255u, [&]() { raytracing::intersection_params asked; asked.accept_any_intersection((0u & 4u) != 0u); return asked; }());
    bool v97 = (&v86)->next();
    float v101;
    if (v97) {
        v101 = 1.0f;
    } else {
        v101 = 0.0f;
    }
    *v80 = v101;
    device float* constant* v102 = &v19->m1;
    device float* v104 = *v102;
    device float* v105 = &v104[2u];
    uint v106 = (&v35)->get_candidate_primitive_id();
    float v107 = float(v106);
    *v105 = v107;
    constant S7* v108 = &v19->m0;
    S25 v110 = S25{3.0f, 0.5f, 2.0f};
    S7 v111 = *v108;
    S7 v112 = v111;
    S25 v113 = S25{0.0f, 0.0f, -1.0f};
    ulong v115 = v112.m0;
    float v117 = v110.m0;
    float v118 = v110.m1;
    float v119 = v110.m2;
    float3 v120 = float3(v117, v118, v119);
    float v121 = v113.m0;
    float v122 = v113.m1;
    float v123 = v113.m2;
    float3 v124 = float3(v121, v122, v123);
    (&v114)->reset(raytracing::ray(v120, v124, 0.0f, 9.0f), reinterpret_cast<const device T37*>(v115)->it, 255u, [&]() { raytracing::intersection_params asked; asked.accept_any_intersection((0u & 4u) != 0u); return asked; }());
    device float* constant* v125 = &v19->m1;
    device float* v127 = *v125;
    device float* v128 = &v127[3u];
    float v129 = (&v114)->get_committed_distance();
    *v128 = v129;
    return;
}
