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
    float ao=baked?mix(.47,1.,pigment.a):1.;
    float foot=1.-smoothstep(.0,1.,elevation);
    float pane=(1.-smoothstep(.35,.52,surface.x))*(1.-hasNormal);
    float night=v.sun.w,cloud=clamp(env[3].x,0.,1.);
    float visibility=shade(world+N*.021,-vertex.z);
    float direct=max(0.,dot(norm,v.sun.xyz))*visibility*v.air.z;
    // Warm highlights, cool skylight and a little reflected ground colour.
    float up=.5+.5*norm.y;
    vec3 sky=mix(vec3(.39,.50,.63),vec3(.69,.78,.87),up);
    sky+=vec3(.09,.084,.035)*(1.-up);
    // The shadow key switches to the moon. Its phase/altitude weight in
    // air.z can still reach one, so it must not reuse the warm solar key.
    vec3 key=mix(vec3(1.05,.92,.72),vec3(.85,1.,1.16),night);
    vec3 light=sky*(1.-.36*night)+direct*key;
    light=mix(light,vec3(.55,.63,.73)*(1.-night*.58),cloud*.48);
    // Metre-scale strokes follow the grain of each timber. Use derivatives
    // of the undistorted basis so seams and thin slivers do not sparkle.
    float broad=wash(brush.xy*1.35);
    float footprint=max(length(dFdx(vertex)),length(dFdy(vertex)));
    float coarse=1.-smoothstep(.028,.085,footprint);
    float fine=1.-smoothstep(.005,.024,footprint);
    float micro=1.-smoothstep(.002,.009,footprint);
    float timber=smoothstep(.058,.155,paint.r-paint.b)*(1.-smoothstep(.60,.755,paint.r));
    float chalk=smoothstep(.62,.81,paint.g);
    float clay=smoothstep(.13,.25,paint.r-paint.g)*smoothstep(.55,.74,paint.r);
    float footShade=(1.-smoothstep(.02,.62,elevation+.11*broad))*hasNormal;
    vec2 uv=brush.zw;
    vec2 patchUV=vec2(uv.x+.31*uv.y,uv.y-.18*uv.x);
    float cloudlet=wash(patchUV*vec2(8.,6.)+broad);
    float stroke=wash(patchUV*vec2(54.,27.)+1.5*cloudlet);
    float chip=wash(patchUV*vec2(132.,109.)+stroke);
    float grit=wash(patchUV*vec2(258.,213.));
    // Cut facets and small mineral inclusions, with soft edges at distance.
    float fleck=smoothstep(-.065,.085,stroke+.25*cloudlet)-.5;
    float mineral=.136*coarse*cloudlet+.122*fine*fleck+
        micro*(chip*.25+grit*.125-.12*smoothstep(.23,.41,chip+grit*.3));
    float width=fwidth(uv.x);
    float bend=wash(uv*vec2(6.,1.4));
    float warp=uv.x+.025*bend+.006*cloudlet;
    float annual=wash(vec2(32.*warp,uv.y*1.7));
    float fibre=wash(vec2(122.*warp+annual*1.27,uv.y*6.));
    float veins=wash(vec2(310.*warp+fibre*.6,uv.y*16.));
    float cut=smoothstep(.21,.36,fibre+annual*.19);
    float wood=.235*annual*(1.-smoothstep(.4,1.3,width*32.))+
        (.225*fibre-.145*cut)*(1.-smoothstep(.37,1.3,width*122.))+
        .25*veins*(1.-smoothstep(.37,1.25,width*310.));
    float ink=mix(mineral*(1.-.39*chalk),wood+.06*fine*stroke,timber);
    paint*=vec3(1.013,.986,.951);
    paint*=1.+.108*broad+ink*hasNormal;
    paint*=mix(vec3(1.),vec3(.966,.90,.865),timber);
    paint=mix(paint,paint*vec3(1.134,1.12,1.096),chalk);
    paint*=mix(vec3(1.),vec3(.946,.97,1.045),clay);
    paint*=mix(vec3(1.),vec3(.72,.79,.69),footShade);
    vec3 base=pow(max(paint,vec3(0.)),vec3(2.16));
    base*=1.-.15*clamp(v.air.y,0.,1.);
    float snow=clamp(v.air.x*2.,0.,1.)*smoothstep(.42,.82,N.y);
    base=mix(base,vec3(.91,.95,1.),snow);
    vec3 color=base*light;
    arqSurface(color,mat3(vw)*norm,vertex,visibility,0.,0.,0.);
    color*=mix(vec3(1.),vec3(.69,.76,.88),cloud*(1.-night));
    color*=mix(ao,1.,.31*chalk)*mix(vec3(1.),vec3(.75,.80,.73),foot);
    color+=vec3(.006,.011,.016)*(1.-night)*ao;
    // Match terrain's night palette in paint space, before adding emitters.
    if(night>0.){
        vec3 c=pow(max(color,vec3(0.)),vec3(1./2.16));
        float l=dot(c,vec3(.25,.57,.18));
        // Carry some luminance into blue so red clay keeps its relief.
        vec3 cool=c*vec3(.092,.176,.232)+l*vec3(.036,.088,.128)+vec3(.008,.028,.034)*ao;
        color=pow(mix(c,cool*(1.-.36*cloud),night),vec3(2.16));
    }
    // Low-gloss panes retain their own tint without atlas normals.
    vec3 reflected=reflect(normalize(world-v.eye.xyz),N);
    float horizon=smoothstep(-.07,.36,reflected.y+.035*broad);
    vec3 glass=mix(vec3(.029,.05,.058),vec3(.15,.239,.31),horizon);
    float streak=1.-smoothstep(.008,.045,abs(reflected.y+.13*reflected.x-.157));
    glass+=vec3(.031,.039,.041)*streak;
    color=mix(color,mix(.23*color+glass*.83*ao,vec3(.63,.289,.083)*ao,night),pane);
    color+=vec3(1.,.72,.35)*min(surface.y,1.)*night;
    // Terrain mixes its aerial veil in paint space, before linearisation.
    // Mixing a pale sRGB fog directly into linear HDR used to bleach facades.
    float d=length(vertex),low=1.-smoothstep(20.,185.,world.y);
    float evening=env[1].x, mist=env[3].y;
    float air=(.00036+.00012*env[16].y)*d+.27*low*(1.-exp(-.007*max(0.,d-19.)))
             +.32*low*smoothstep(171.,557.,d);
    float fog=1.-exp(-air-max(d-5.,0.)*(.041*mist*mist+.00125*evening+.0034*night));
    fog*=1.-.59*smoothstep(75.,173.,world.y)*(1.-mist)*(1.-evening)*(1.-night);
    vec3 veil=mix(vec3(.087,.232,.262),vec3(.232,.442,.592),smoothstep(64.,613.,d));
    veil=mix(veil,mix(vec3(.29,.24,.36),vec3(.75,.49,.56),smoothstep(35.,160.,d)),evening);
    veil=mix(veil,mix(vec3(.036,.104,.114),vec3(.056,.136,.185),smoothstep(43.,162.,d)),night);
    vec3 overcast=mix(mix(vec3(.68,.765,.8),vec3(.68,.514,.52),evening),vec3(.065,.121,.156),night);
    veil=mix(veil,overcast*(1.-.39*cloud*cloud),clamp(mist+.42*cloud,0.,1.));
    vec3 inkColor=pow(max(color,vec3(0.)),vec3(1./2.16));
    result=vec4(pow(mix(inkColor,veil,fog),vec3(2.16)),1.);
}
