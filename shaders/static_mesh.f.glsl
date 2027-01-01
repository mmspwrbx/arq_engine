#version 450
layout(push_constant) uniform View {mat4 vp;vec4 eye;vec4 sun;vec4 air;} v;
layout(location=0) in vec3 tex;
layout(location=1) in vec3 n;
layout(location=2) in vec4 tangent;
layout(location=3) in vec3 world;
layout(location=4) in vec2 surface;
layout(binding=0) uniform sampler2DArray atlas;
layout(location=0) out vec4 result;
layout(location=5) in vec4 pigment;
layout(location=6) in float hasNormal;
layout(location=7) in vec4 brush;
layout(location=8) in float elevation;
layout(binding=1) uniform sampler2DShadow shadows;
layout(binding=2) uniform Camera {
    mat4 vw;mat4 projection;mat4 ls[4];vec4 eye;vec4 screen;vec4 env[30];
    layout(offset=6304) vec4 arq[24];
};
#include "arq/lighting.glsl"

float shade(vec3 p,float depth){
    float remaining=1.,light=0.;
    const vec4 ends=vec4(10.74,26.73,50.84,82.);
    for(int i=0;i<4;i++){
        if(depth>=ends[i])continue;
        vec3 q=(ls[i]*vec4(p,1)).xyz;
        float edge=max(abs(q.x),abs(q.y));
        if(edge>=.995)continue;
        float blend=max(smoothstep(.88,.995,edge),smoothstep(.84,1.,depth/ends[i]));
        vec2 uv=q.xy*.25+.25+.5*vec2(i%2,i/2);
        float sum=0.;
        for(int x=-1;x<=1;x+=2)for(int y=-1;y<=1;y+=2)
            sum+=textureLod(shadows,vec3(uv+vec2(x,y)*(.58/4096.),q.z-.00013-.00007*i),0.);
        light+=remaining*(1.-blend)*sum*.25;
        remaining*=blend;
        if(remaining<=0.)break;
    }
    return light+remaining;
}

float hash(vec2 p){
    vec3 v=fract(p.xyx*vec3(.1031,.1030,.0973));
    v+=dot(v,v.yzx+33.33);
    return fract((v.x+v.y)*v.z);
}
float wash(vec2 p){
    vec2 i=floor(p),f=fract(p);
    f=f*f*(3.-2.*f);
    return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),
               mix(hash(i+vec2(0,1)),hash(i+vec2(1)),f.x),f.y)-.5;
}
void main(){
    vec3 N=normalize(n),T=normalize(tangent.xyz);
    vec3 vertex=mat3(vw)*(world-v.eye.xyz);
    vec3 map=texture(atlas,tex+vec3(0,0,1)).rgb*2.-1.;
    vec3 sampled=texture(atlas,tex).rgb;
    float lod=textureQueryLod(atlas,tex.xy).x;
    float detail=1.-smoothstep(.0,2.1,lod);
    vec3 norm=normalize(N+.42*detail*hasNormal*(map.x*T+map.y*cross(N,T)*tangent.w));
    // Keep fine brushwork up close but never let a remote UV island
    // determine the colour of the whole face in the mip tail.
    bool baked=pigment.a>0.;
    float value=dot(sampled-pigment.rgb,vec3(.24,.67,.09));
    vec3 paint=baked?pigment.rgb+detail*.64*clamp(value,-.063,.063):sampled;
    float ao=baked?mix(.55,1.,pigment.a):1.;
    float foot=1.-smoothstep(.0,1.,elevation);
    float pane=(1.-smoothstep(.35,.52,surface.x))*(1.-hasNormal);
    float night=v.sun.w,cloud=clamp(env[3].x,0.,1.);
    float visibility=shade(world+N*.021,-vertex.z);
    float direct=max(0.,dot(norm,v.sun.xyz))*visibility*v.air.z;
    // Warm highlights, cool skylight and a little reflected ground colour.
    float up=.5+.5*norm.y;
    vec3 sky=mix(vec3(.39,.50,.63),vec3(.69,.78,.87),up);
    sky+=vec3(.09,.084,.035)*(1.-up);
    vec3 light=mix(sky,vec3(.095,.17,.29),night)+direct*vec3(1.05,.92,.72);
    light=mix(light,vec3(.55,.63,.73)*(1.-night*.78),cloud*.48);
    // Soft mineral washes and broken strokes. Fade narrow marks before
    // they become smaller than a pixel, even on steeply foreshortened trim.
    float broad=wash(brush.xy*1.35);
    float fleck=wash(brush.xy*10.+broad)*detail;
    float grain=wash(brush.zw*vec2(36.,2.8)+vec2(.55*broad,0.));
    grain*=1.-smoothstep(.38,1.3,36.*fwidth(brush.z));
    float timber=smoothstep(.065,.17,paint.r-paint.b)*(1.-smoothstep(.56,.74,paint.r));
    float chalk=smoothstep(.62,.81,paint.g);
    paint*=vec3(1.022,.995,.961);
    paint*=1.+.112*broad+.094*fleck+.225*timber*grain;
    paint*=mix(vec3(1.),vec3(.996,.935,.906),timber);
    paint=mix(paint,paint*vec3(1.17,1.155,1.12),chalk);
    vec3 base=pow(max(paint,vec3(0.)),vec3(2.16));
    base*=1.-.15*clamp(v.air.y,0.,1.);
    float snow=clamp(v.air.x*2.,0.,1.)*smoothstep(.42,.82,N.y);
    base=mix(base,vec3(.91,.95,1.),snow);
    vec3 color=base*light;
    arqSurface(color,mat3(vw)*norm,vertex,visibility,0.,0.,0.);
    color*=mix(ao,1.,.31*chalk)*mix(vec3(1.),vec3(.75,.80,.73),foot);
    color+=vec3(.006,.011,.016)*(1.-night)*ao;
    // Low-gloss panes retain their own tint without atlas normals.
    vec3 reflected=reflect(normalize(world-v.eye.xyz),N);
    float horizon=smoothstep(-.07,.36,reflected.y+.035*broad);
    vec3 glass=mix(vec3(.029,.05,.058),vec3(.15,.239,.31),horizon);
    float streak=1.-smoothstep(.008,.045,abs(reflected.y+.13*reflected.x-.157));
    glass+=vec3(.031,.039,.041)*streak;
    color=mix(color,mix(.23*color+glass*.83*ao,vec3(.63,.289,.083)*ao,night),pane);
    color+=vec3(1.,.72,.35)*min(surface.y,1.)*night;
    float fog=1.-exp(-max(0.,length(vertex)-25.)*(.0017+.004*v.air.w));
    result=vec4(mix(color,mix(vec3(.68,.81,.9),vec3(.09,.15,.24),night),fog),1);
}
