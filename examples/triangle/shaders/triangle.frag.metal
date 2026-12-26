#include <metal_stdlib>
using namespace metal;

struct Corner {
    float4 place [[position]];
    float3 color;
};

[[fragment]] float4 main0(Corner corner [[stage_in]]) {
    return float4(corner.color, 1);
}
