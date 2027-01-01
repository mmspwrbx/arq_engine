#version 450
layout(push_constant) uniform View { mat4 vp; vec4 eye; } view;
layout(location=0) in vec3 rgb;
layout(location=1) in vec3 world;
layout(location=2) flat in float flag;
layout(location=0) out vec4 result;
void main(){
    vec3 c=rgb;
    float dist=length(world-view.eye.xyz);
    if(flag==3 && abs(world.y+1.42)<.001){
        c=vec3(.03,.46,.54)+.08*sin(world.z*6+sin(world.x*3));
    }
    if(flag==3 && view.eye.w>0 && abs(world.y)<.001){
        vec2 g=abs(fract(world.xz+.5)-.5)/max(fwidth(world.xz),vec2(.0001));
        c+=.11*(1-min(min(g.x,g.y),1));
    }
    result=vec4(mix(c,vec3(.58,.8,.96),1-exp(-max(0.,dist-13.)*.012)),1);
}
