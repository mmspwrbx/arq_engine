#version 450
layout(push_constant) uniform View {mat4 vp;vec4 eye;vec4 sun;vec4 air;} v;
layout(location=0) out vec3 tex;
layout(location=1) out vec3 n;
layout(location=2) out vec4 tangent;
layout(location=3) out vec3 world;
layout(location=4) out vec2 surface;
layout(location=0) in vec3 pos;
layout(location=1) in vec3 normal;
layout(location=2) in vec4 t;
layout(location=3) in vec2 uv;
layout(location=4) in vec2 roughEmit;
layout(location=6) in mat4 model;
void main(){
 world=mat3(model)*pos+model[3].xyz;
 // Embed only the pile tips in the bed, preserving deck and braces.
 world.y-=model[1].w*smoothstep(1.6,1.98,-pos.y);
 gl_Position=v.vp*vec4(world,1);
 n=mat3(model)*normal;tangent=vec4(mat3(model)*t.xyz,t.w);
 tex=vec3(uv,model[0].w);surface=roughEmit;
}
