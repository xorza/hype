#include <metal_stdlib>
using namespace metal;

// What `Root` of `main.hype` is.
struct Root {
    float2 turn;
    float2 scale;
};

struct Corner {
    float4 place [[position]];
    float3 color;
};

constant float HALF_ROOT_3 = 0.8660254;
constant float2 CORNERS[3] = {float2(0, 1), float2(-HALF_ROOT_3, -0.5), float2(HALF_ROOT_3, -0.5)};
constant float3 COLORS[3] = {float3(1, 0, 0), float3(0, 1, 0), float3(0, 0, 1)};

[[vertex]] Corner main0(constant Root& root [[buffer(0)]], uint nth [[vertex_id]]) {
    float2 at = CORNERS[nth];
    float2 turned = float2(at.x * root.turn.x - at.y * root.turn.y, at.x * root.turn.y + at.y * root.turn.x);
    Corner corner;
    corner.place = float4(turned * root.scale, 0, 1);
    corner.color = COLORS[nth];
    return corner;
}
