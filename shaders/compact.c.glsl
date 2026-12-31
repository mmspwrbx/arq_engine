#version 450
layout(local_size_x=64)in;
layout(binding=0) uniform Cam{mat4 vw;mat4 proj;mat4 ls[4];vec4 eye;vec4 screen;vec4 env[26];};
struct Pose{vec4 x;vec4 y;vec4 z;vec4 data;};
struct Work{uvec4 draw;uvec4 offsets;vec4 bounds;vec4 options;};
struct Command{uint indices;uint count;uint first;uint vertex;uint base;};
layout(std430,binding=1)readonly buffer InputList{Work jobs[];};
layout(std430,binding=2)readonly buffer Original{Pose poses[];};
layout(std430,binding=3)writeonly buffer Packed{Pose result[];};
layout(std430,binding=4)writeonly buffer Args{Command commands[];};
shared uint n;

vec3 annual(vec3 root,float kind){
 int speciesIndex=clamp(int(round(kind*8.)),0,8);
 vec4 clockTree=env[17+speciesIndex];
 float treeID=fract(dot(floor(root.xz*4.+.5),vec2(.1327,.3713))+env[16].x*31.37);
 float localShift=(treeID-.5)*23.+3.*sin(dot(root.xz,vec2(.007,.002)));
 float coldShift=clamp(.15*root.y-.26*env[2].w,-6.,38.);
 float d=mod(env[2].x+42.,365.2422)-42.;
 float flush=clockTree.x+coldShift+localShift;
 float spring=smoothstep(flush,flush+32.,d);
 float young=spring*(1.-smoothstep(flush+34.,flush+75.,d));
 if(kind>.55)return vec3(1.,0.,young*.36);
 float autumn=d+coldShift-localShift;
 float gold=smoothstep(clockTree.y,clockTree.y+39.,autumn);
 float leaves=spring*(1.-smoothstep(clockTree.z-clockTree.w,clockTree.z+clockTree.w,autumn));
 return vec3(leaves,gold,young);
}
void main(){
 uint index=gl_WorkGroupID.x;Work job=jobs[index];uint tid=gl_LocalInvocationID.x;
 if(tid==0)n=0;
 barrier();
 mat4 vp=proj*vw;
 if(job.offsets.z<4u)vp=ls[job.offsets.z];
 for(uint i=tid;i<job.draw.w;i+=64u){
  Pose p=poses[job.offsets.x+i];vec3 base=vec3(p.x.w,p.y.w,p.z.w);
  float d=distance(base.xz,eye.xz);
  // Geometry at the skyline is lowered by up to 20 m during the handoff.
  // Clip only if every fragment falls outside the material's radial envelope.
  if(job.offsets.w==2u){
   mat3 m=transpose(mat3(p.x.xyz,p.y.xyz,p.z.xyz));
   vec3 mid=base+m*job.bounds.xyz;
   float reach=job.bounds.w*max(length(m[0]),max(length(m[1]),length(m[2])))+.25;
   float dist=distance(mid.xz,eye.xz);
   if(dist+reach<626.||dist-reach>1840.)continue;
  }
  if(d>job.options.x||d<job.options.y)continue;
  if(job.bounds.w>0.){
   mat3 m=transpose(mat3(p.x.xyz,p.y.xyz,p.z.xyz));
   vec3 center=base+m*job.bounds.xyz;
   float radius=job.bounds.w*max(length(m[0]),max(length(m[1]),length(m[2])))+job.options.z+job.options.w*p.data.w;
   if(job.offsets.w==3u){
    // Full tree bounds already include each endpoint. Mix towards the root
    // during retirement and bound both vertical grid correction terms.
    radius+=length(m*job.bounds.xyz)+abs(p.data.z)+abs(p.data.w);
    center=base;
   }
   if(job.offsets.w==4u){
    center=base;
    radius=job.bounds.w*max(length(m[0]),max(length(m[1]),length(m[2])))+.5;
   }
   mat4 a=transpose(vp);bool keep=true;
   for(int j=0;j<4;j++){vec4 plane=a[3]+a[j/2]*(j%2==0?1.:-1.);if(dot(plane,vec4(center,1))< -radius*length(plane.xyz))keep=false;}
   if(!keep)continue;
  }
  // Three bytes in the unused elevation lane of the compact copy. Original poses stay immutable.
  if(job.offsets.w!=0u){
   vec3 state=annual(vec3(base.x,p.data.x,base.z),p.data.y);
   p.data.x=-512.-float(packUnorm4x8(vec4(state.xy,state.z*.5,0.)));
  }
  uint dst=atomicAdd(n,1);result[job.offsets.y+dst]=p;
 }
 barrier();
 if(tid==0)commands[index]=Command(job.draw.x,n,job.draw.y,job.draw.z,job.offsets.y);
}
