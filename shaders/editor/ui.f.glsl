#version 450
layout(binding=0) uniform sampler2D font;
layout(location=0) in vec2 local;
layout(location=1) in vec4 col;
layout(location=2) flat in vec4 atlas;
layout(location=0) out vec4 color;
void main() {
    float a=col.a;
    if(atlas.x>=0) a*=texture(font,atlas.xy+local*atlas.zw).a;
    else {
        vec2 p=(local-.5)*(atlas.zw+4);
        float d;
        if(atlas.x==-10) {
            vec2 v=vec2(cos(atlas.y),sin(atlas.y));
            p=(local-.5)*(atlas.z+4);
            d=length(p-v*clamp(dot(v,p),-atlas.z*.5,atlas.z*.5))-atlas.w*.5;
        } else {
            float r=atlas.y;
            vec2 q=abs(p)-atlas.zw*.5+r;
            d=length(max(q,0))+min(max(q.x,q.y),0)-r;
        }
        a*=1-smoothstep(-.55,.55,d);
    }
    color=vec4(col.rgb*a,a);
}
