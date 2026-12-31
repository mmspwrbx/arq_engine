#version 450
layout(local_size_x=8,local_size_y=8) in;
layout(binding=0) uniform sampler2D depthTex;
layout(binding=1,rg16f) writeonly uniform image2D velocity;
layout(binding=2) uniform sampler2D scene;
layout(binding=3,r8) writeonly uniform image2D reactive;
layout(push_constant) uniform Reprojection{mat4 previousFromCurrent; vec4 offsetSize;} pc;
void main(){
 ivec2 p=ivec2(gl_GlobalInvocationID.xy);
 if(any(greaterThanEqual(p,imageSize(velocity))))return;
 vec2 uv=(vec2(p)+0.5-pc.offsetSize.xy)*pc.offsetSize.zw;
 float z=texelFetch(depthTex,p,0).r;
 vec4 q=pc.previousFromCurrent*vec4(uv*2.-1.,z,1.);
 vec2 v=q.w>0.00001?q.xy/q.w*0.5+0.5-uv:vec2(0);
 imageStore(velocity,p,vec4(v,0,0));
 // The opaque alpha channel stores history confidence. Water attenuates
 // that confidence in proportion to coverage, independently of RGB.
 float change=1.-texelFetch(scene,p,0).a;
 float motion=smoothstep(.35,6.,length(v/pc.offsetSize.zw));
 imageStore(reactive,p,vec4(min(.84,change*(.68+.32*motion))));
}