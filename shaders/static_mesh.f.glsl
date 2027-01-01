#version 450
layout(push_constant) uniform View {mat4 vp;vec4 eye;vec4 sun;vec4 air;} v;
layout(location=0) in vec3 tex;
layout(location=1) in vec3 n;
layout(location=2) in vec4 tangent;
layout(location=3) in vec3 world;
layout(location=4) in vec2 surface;
layout(binding=0) uniform sampler2DArray atlas;
layout(location=0) out vec4 result;
layout(binding=1) uniform sampler2D shadows;
layout(binding=2) uniform Cascades {mat4 camera[6];};
float shade(vec3 p){
 for(int i=0;i<4;i++){
  vec3 q=(camera[2+i]*vec4(p,1)).xyz;
  if(max(abs(q.x),abs(q.y))>.995)continue;
  vec2 uv=q.xy*.25+.25+vec2(i%2,i/2)*.5;
  float sum=0.;
  for(int x=-1;x<=1;x++)for(int y=-1;y<=1;y++)
   sum+=step(q.z-.00012,textureLod(shadows,uv+vec2(x,y)/4096.,0.).r);
  return sum/9.;
 }
 return 1.;
}
void main(){
 vec3 N=normalize(n),T=normalize(tangent.xyz);
 vec3 map=texture(atlas,tex+vec3(0,0,1)).rgb*2.-1.;
 vec3 norm=normalize(N+0.6*(map.x*T+map.y*cross(N,T)*tangent.w));
 vec3 base=pow(texture(atlas,tex).rgb,vec3(2.2));
 float snow=clamp(v.air.x*2.,0.,1.)*smoothstep(.42,.82,N.y);
 base=mix(base*(1.-.15*clamp(v.air.y,0.,1.)),vec3(.91,.95,1.),snow);
 float direct=max(0.,dot(norm,v.sun.xyz))*v.air.z*shade(world+N*.032);
 vec3 light=mix(vec3(.56,.64,.78),vec3(.19,.28,.44),v.sun.w)*(.86+.14*norm.y)+direct*vec3(.96,.85,.67);
 vec3 color=base*light+vec3(1.,.72,.35)*min(surface.y,1.)*v.sun.w;
 float fog=1.-exp(-max(0.,distance(world,v.eye.xyz)-25.)*(.0017+.004*v.air.w));
 result=vec4(mix(color,mix(vec3(.68,.81,.9),vec3(.09,.15,.24),v.sun.w),fog),1);
}
