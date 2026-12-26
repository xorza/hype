#version 460

layout(location = 0) in flat vec4 color;
layout(location = 0) out vec4 picture;

void main() {
    picture = color;
}
