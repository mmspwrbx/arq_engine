#version 450
struct Quad { vec4 rect, uv, left, right; };
layout(std430,binding=1) readonly buffer Items { Quad items[]; };
layout(location=0) out vec2 local;
layout(location=1) out vec4 col;
layout(location=2) flat out vec4 atlas;
void main() {
    const vec2 pts[6]=vec2[](vec2(0),vec2(1,0),vec2(1),vec2(1),vec2(0,1),vec2(0));
    Quad q=items[gl_InstanceIndex];
    local=pts[gl_VertexIndex];
    vec2 p=q.rect.xy+local*q.rect.zw;
    gl_Position=vec4(2*p-1,0,1);
    atlas=q.uv;
    col=mix(q.left,q.right,local.x);
}
