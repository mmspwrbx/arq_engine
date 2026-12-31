layout(binding=14)uniform sampler2D arqField;
float arqDistance(vec2 uv){
    float z=textureLod(sceneZ,uv,0.).x;
    return env[29].z/(1.-z*(1.-env[29].z/env[29].w));
}
// Paired depth slopes reject planar receivers and discontinuities.
float arqContact(vec2 uv,float z){
    float sum=0.;
    int taps=arq[3].w>1.?4:2;
    vec2 offset=vec2(1.,.34)*clamp(19./z,1.4,6.);
    for(int i=0;i<taps;i++){
        vec2 stepUV=offset*screen.xy;
        vec2 dz=z-vec2(arqDistance(uv+stepUV),arqDistance(uv-stepUV));
        vec2 w=1.-smoothstep(vec2(.09),vec2(.39),abs(dz));
        sum+=smoothstep(.002,.06,dot(w,dz));
        offset=i==1 ? vec2(1.8,3.8) : vec2(-offset.y,offset.x);
    }
    return sum/float(taps);
}
vec3 arqAerial(vec3 c,vec2 uv){
    float z=arqDistance(uv);
    vec3 dir=transpose(mat3(vw))*vec3((uv*2.-1.+proj[2].xy)/vec2(proj[0].x,proj[1].y),-1.);
    vec3 p=eye.xyz+dir*z;
    float d=length(dir)*z;
    float daylight=1.-env[1].y;
    if(arqEnabled(32)&&z<21.)c*=1.-.17*arqContact(uv,z)*(1.-smoothstep(10.,21.,z));
    if(arqEnabled(16)&&p.y<412.&&z<env[29].w*.99){
        vec3 sun=arq[3].xyz;
        vec2 footprint=p.xz+sun.xz*max(0.,310.-p.y)/max(.04,sun.y);
        float cover=smoothstep(.49,.65,arqDensity(arqField,footprint,0.));
        float shade=cover*smoothstep(.02,.18,sun.y)*(1.-smoothstep(290.,412.,p.y));
        shade*=arq[1].x*(1.-smoothstep(.34,.91,env[3].x))*(1.-smoothstep(500.,1700.,d));
        c*=1.-vec3(.25,.19,.09)*shade;
    }
    if(arqEnabled(4)&&z<env[29].w*.99){
        vec3 scatter=mix(vec3(.29,.50,.70),arq[4].rgb,smoothstep(420.,2350.,d));
        float air=1.-arqLut(sqrt(d/2400.)).w;
        c=mix(c,scatter,air*.18*daylight*(1.-smoothstep(2200.,3200.,d)));
    }
    if(arqEnabled(64)){
        float valley=1.-smoothstep(1.,31.,p.y);
        float shore=1.-smoothstep(.1,2.9,abs(p.y));
        float canopy=(1.-smoothstep(6.,19.,p.y))*(1.-smoothstep(.18,.53,luma(c)));
        float bank=.067*valley+.081*shore+.044*canopy;
        float moist=.41+.55*env[16].y+.42*env[1].x+.33*env[3].x;
        float fog=bank*moist*arq[1].y*smoothstep(4.,65.,d)*(1.-smoothstep(160.,480.,d));
        c=mix(c,mix(vec3(.09,.15,.21),arq[4].rgb,daylight),fog);
    }
    // The sky draw only fills uncovered pixels. Clip the cloud slab against
    // opaque terrain as well when the observer flies through or over a bank.
    if(arqEnabled(8) && eye.y>278. && z<env[29].w*.99){
        // Fixed distances avoid stretching three thin samples over the horizon.
        vec3 ray=normalize(dir);
        float optical=0.;
        for(int i=0;i<8;i++){
            float t=62.5+125.*float(i);
            vec3 q=eye.xyz+ray*t;
            float slab=smoothstep(282.,333.,q.y)*(1.-smoothstep(382.,443.,q.y));
            float visible=1.-smoothstep(d-75.,d+75.,t);
            float mass=arqDensity(arqField,q.xz,clamp((q.y-310.)/51.,0.,2.));
            optical+=slab*visible*smoothstep(.537,.692,mass)*(1.-smoothstep(560.,1000.,t));
        }
        float alpha=1.-exp(-.51*optical);
        vec3 tint=mix(vec3(.46,.555,.68),vec3(.943,.938,.878),smoothstep(278.,490.,eye.y));
        tint=mix(tint,vec3(.06,.13,.18),env[1].y);
        c=mix(c,tint,alpha*smoothstep(278.,315.,eye.y));
    }
    return c;
}
