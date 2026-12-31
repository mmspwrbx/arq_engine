// arq[0] sun, sky, bounce, coverage. arq[1] cloud shade, mist, chroma, exposure.
// arq[2] seasonal reflectance and effect bits. arq[3] solar vector and preset.
bool arqEnabled(int bit){return (int(arq[2].w)&bit)!=0;}
vec4 arqLut(float u){
    float x=clamp(u,0.,1.)*15.;
    int j=min(14,int(x));
    return mix(arq[4+j],arq[5+j],x-float(j));
}
float arqDensity(sampler2D noiseMap,vec2 xz,float layer){
    vec2 p=xz*.000135-env[9].xy;
    float core=textureLod(noiseMap,p*.82,0.).r;
    float lobe=textureLod(noiseMap,p*2.7+env[9].xy*.46+layer*.017,0.).r;
    return .78*core+.22*lobe+.185*env[11].x+.14*(arq[0].w-1.)-.037*layer;
}
void arqSurface(inout vec3 rgb,vec3 n,vec3 vertex,float visibility,float thin,float crown,float rock){
    if(vertex.z<=-660. || (int(arq[2].w)&3)==0)return;
    vec3 dir=mat3(vw)*arq[3].xyz;
    float facing=dot(n,dir);
    float up=clamp(.5+.5*dot(n,vw[1].xyz),0.,1.);
    float nearWeight=1.-smoothstep(80.,660.,-vertex.z);
    float direct=visibility*nearWeight*arq[20].w;
    float day=1.-env[1].y;
    float lum=dot(rgb,vec3(.24,.67,.09));
    if(arqEnabled(1)){
        float cavity=clamp(.63+.37*visibility,0.,1.);
        float skyWeight=(.44+.56*up+.15*facing)*cavity;
        vec3 soil=mix(arq[22].rgb,arq[23].rgb,clamp(rock,0.,1.));
        vec3 indirect=arq[20].rgb*skyWeight+soil*(1.-.81*up);
        rgb*=mix(mix(vec3(1.),vec3(.78)+.19*indirect,nearWeight),arq[21].rgb,direct);
        rgb+=(.009+.11*lum)*nearWeight*indirect*(1.-.84*direct)*day;
    }
    if(thin>0. && arqEnabled(2)){
        float through=max(0.,-dot(vertex,dir)*inversesqrt(max(.001,dot(vertex,vertex))));
        float rim=through*through*(.38+.62*abs(facing));
        float volume=clamp(.52*crown+.27*up+.21*(.5+.5*facing),0.,1.);
        vec3 leaf=mix(rgb,vec3(lum),.10*day);
        leaf*=mix(vec3(.81,.86,.99),vec3(1.16,1.05,.94),volume);
        leaf+=vec3(.97,.69,.21)*rim*direct*(.038+.28*lum);
        leaf+=vec3(.006,.011,.021)*day*(1.-direct);
        rgb=mix(rgb,leaf,thin*nearWeight);
    }
}
