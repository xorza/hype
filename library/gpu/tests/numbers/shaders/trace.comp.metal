#include <metal_stdlib>
using namespace metal;
using namespace raytracing;

struct Ray { packed_float3 from; packed_float3 along; float farthest; uint mask; };
struct Met { uint id; uint triangle; uint is_front; packed_uint3 place; };

struct Root {
    instance_acceleration_structure scene;
    const device Ray* rays;
    device Met* mets;
};

// What each ray meets first, by numbers in 256ths. Where it is asked, it takes the second triangle of each two.
[[kernel]] void main0(constant Root& root [[buffer(0)]], uint at [[thread_position_in_grid]]) {
    Ray one = root.rays[at];
    intersection_query<triangle_data, instancing> query;
    query.reset(ray(one.from, one.along, 0.0, one.farthest), root.scene, one.mask);
    while (query.next()) {
        if (query.get_candidate_primitive_id() % 2 == 1) {
            query.commit_triangle_intersection();
        }
    }
    Met met = { 0xffffffff, 0, 0, uint3(0) };
    if (query.get_committed_intersection_type() != intersection_type::none) {
        met.id = query.get_committed_user_instance_id();
        met.triangle = query.get_committed_primitive_id();
        met.is_front = query.is_committed_triangle_front_facing() ? 1 : 0;
        float3 place = float3(query.get_committed_distance(), query.get_committed_triangle_barycentric_coord());
        met.place = uint3(round(place * 256.0));
    }
    root.mets[at] = met;
}
