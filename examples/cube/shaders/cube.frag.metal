#include <metal_stdlib>
using namespace metal;

struct Seen {
    float4 place [[position]];
    float3 color;
};

[[fragment]] float4 main0(Seen seen [[stage_in]]) {
    return float4(seen.color, 1);
}
