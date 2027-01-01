#version 450
layout(location=0) in vec3 position;
layout(location=1) in vec3 normal;
layout(location=5) in vec4 color;
layout(location=6) in mat4 instance;
layout(push_constant) uniform View { mat4 vp; vec4 eye; } view;
layout(location=0) out vec3 rgb;
layout(location=1) out vec3 world;
layout(location=2) flat out float flag;
void main(){
    mat3 m=mat3(instance);
    world=m*position+instance[3].xyz;
    vec3 n=normalize(transpose(inverse(m))*normal);
    vec3 light=normalize(vec3(-.72,1,.48));
    vec3 tint=vec3(instance[0].w,instance[1].w,instance[2].w);
    flag=instance[3].w;
    vec3 b=color.rgb*tint;
    rgb=b*b*(vec3(.39,.48,.62)+vec3(1,.9,.71)*max(dot(n,light),0));
    if(flag==2){
        world.xz-=world.y*light.xz/light.y;
        world.y=.009;
        rgb=vec3(.101,.154,.09);
    }
    if(flag==1) rgb+=vec3(.08,.035,.005);
    gl_Position=view.vp*vec4(world,1);
}
