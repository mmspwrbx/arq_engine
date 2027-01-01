#version 450
layout(push_constant) uniform View {mat4 vp;vec4 eye;vec4 sun;vec4 air;} v;
layout(binding=2) uniform Camera {mat4 view;mat4 projection;};
layout(location=5) in vec4 flags;
layout(location=10) in vec4 paint;
layout(location=5) out vec4 pigment;
layout(location=6) out float hasNormal;
layout(location=7) out vec4 brush;
layout(location=8) out float elevation;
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
 vec3 local=mat3(model)*pos;
 // Embed only the pile tips in the bed, preserving deck and braces.
 local.y-=model[1].w*smoothstep(1.6,1.98,-pos.y);
 world=model[3].xyz+local;
 if(v.eye.w>0.) {
    gl_Position=v.vp*vec4(world,1);
 } else {
    // Do not subtract large world coordinates in clip space. The tiny
    // difference between z and w must survive changes of camera angle.
    precise vec3 relative=(model[3].xyz-v.eye.xyz)+local;
    precise vec4 clip=projection*vec4(mat3(view)*relative,1.);
    gl_Position=clip;
 }
 pigment=paint;
 hasNormal=step(.25,flags.z); // little endian float 1.0 at byte 56
 // Object-space wash and strokes following the long axis of each UV patch.
 elevation=local.y;
 brush=vec4(pos.x+.69*pos.z,pos.y+.17*pos.z,dot(pos,t.xyz),dot(pos,cross(normal,t.xyz)));
 n=mat3(model)*normal;tangent=vec4(mat3(model)*t.xyz,t.w);
 tex=vec3(uv,model[0].w);surface=roughEmit;
}
