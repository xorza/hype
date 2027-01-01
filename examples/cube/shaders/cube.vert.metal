#include <metal_stdlib>
using namespace metal;

// What `Corner` and `Root` of `main.hype` are.
struct Corner {
    packed_float3 at;
    packed_float3 out_of;
};

struct Root {
    packed_float4 clip[4];
    packed_float4 turn[3];
    const device Corner* corners;
};

struct Seen {
    float4 place [[position]];
    float3 color;
};

constant float3 LIGHT = float3(0.48, 0.6, 0.64);

float4x4 of_columns(constant packed_float4* columns) { return float4x4(columns[0], columns[1], columns[2], columns[3]); }

[[vertex]] Seen main0(constant Root& root [[buffer(0)]], uint nth [[vertex_id]]) {
    Corner corner = root.corners[nth];
    float3 out_of = corner.out_of;
    float3x3 turn = float3x3(float4(root.turn[0]).xyz, float4(root.turn[1]).xyz, float4(root.turn[2]).xyz);
    Seen seen;
    seen.place = of_columns(root.clip) * float4(corner.at, 1);
    float light = 0.15 + 0.85 * max(dot(turn * out_of, LIGHT), 0.0);
    seen.color = (0.55 + 0.45 * out_of) * light;
    return seen;
}
