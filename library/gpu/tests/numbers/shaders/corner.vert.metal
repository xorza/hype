#include <metal_stdlib>
using namespace metal;

// What `CornerRoot` of `draws.hype` is.
struct Root {
    packed_float4 clip[4];
    packed_float4 turn[3];
    packed_float3 at;
};

struct Corner {
    float4 place [[position]];
    float4 color [[flat]];
};

float4x4 of_columns(constant packed_float4* columns) { return float4x4(columns[0], columns[1], columns[2], columns[3]); }

[[vertex]] Corner main0(constant Root& root [[buffer(0)]]) {
    float3x3 turn = float3x3(float4(root.turn[0]).xyz, float4(root.turn[1]).xyz, float4(root.turn[2]).xyz);
    Corner corner;
    corner.place = of_columns(root.clip) * float4(turn * float3(root.at), 1);
    corner.color = float4(0, 1, 0, 1);
    return corner;
}
