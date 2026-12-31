#version 450
layout(binding=0) uniform Cam{mat4 vw;mat4 proj;mat4 ls[4];vec4 eye;vec4 screen;vec4 env[30];};
layout(binding=3) uniform sampler2D frame;
layout(location=0) out vec4 result;
void main(){
    vec2 uv=gl_FragCoord.xy/vec2(480.,270.);
    vec2 axis=env[13].xy-uv;
    float sum=0.;
    for(int i=0;i<12;i++){
        float t=(float(i)+.5)/12.;
        vec2 q=uv+axis*(.93*t);
        vec2 edge=min(q,1.-q);
        vec3 c=textureLod(frame,q,1.7+t*1.3).rgb;
        float source=smoothstep(.55,.89,dot(c,vec3(.53,.35,.12)));
        sum+=source*smoothstep(0.,.045,min(edge.x,edge.y))*(.36+1.28*t);
    }
    float radius=length(axis*vec2(screen.y/screen.x,1.));
    float light=sum/12.;
    result=vec4(light*(1.55-.86*light)*(1.-smoothstep(.11,1.46,radius)),0.,0.,1.);
}
