#version 460
#extension GL_EXT_scalar_block_layout : require

// What `Root` of `main.hype` is.
layout(push_constant, scalar) uniform Root {
    vec2 turn;
    vec2 scale;
} root;

layout(location = 0) out vec3 color;

const float HALF_ROOT_3 = 0.8660254;
const vec2 CORNERS[3] = vec2[](vec2(0, 1), vec2(-HALF_ROOT_3, -0.5), vec2(HALF_ROOT_3, -0.5));
const vec3 COLORS[3] = vec3[](vec3(1, 0, 0), vec3(0, 1, 0), vec3(0, 0, 1));

void main() {
    vec2 corner = CORNERS[gl_VertexIndex];
    vec2 turned = vec2(
        corner.x * root.turn.x - corner.y * root.turn.y,
        corner.x * root.turn.y + corner.y * root.turn.x);
    gl_Position = vec4(turned * root.scale, 0, 1);
    color = COLORS[gl_VertexIndex];
}
