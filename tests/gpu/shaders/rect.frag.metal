#include <metal_stdlib>
using namespace metal;

struct Corner {
    float4 place [[position]];
    float4 color [[flat]];
};

[[fragment]] float4 main0(Corner corner [[stage_in]]) {
    return corner.color;
}
