#version 460
#extension GL_EXT_buffer_reference : require
#extension GL_EXT_scalar_block_layout : require

struct Rect {
    // Its lower left corner and its upper right one.
    vec4 place;
    vec4 color;
    float depth;
};

layout(buffer_reference, scalar) readonly buffer Rects { Rect at[]; };

layout(push_constant, scalar) uniform Root {
    Rects rects;
} root;

layout(location = 0) out flat vec4 color;

// The corners 0 to 3 are lower left, lower right, upper left and upper right.
void main() {
    Rect rect = root.rects.at[gl_DrawID + gl_InstanceIndex];
    gl_Position = vec4(
        (gl_VertexIndex & 1) == 0 ? rect.place.x : rect.place.z,
        (gl_VertexIndex & 2) == 0 ? rect.place.y : rect.place.w,
        rect.depth, 1);
    color = rect.color;
}
