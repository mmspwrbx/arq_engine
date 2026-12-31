// Three intersected decks, sheared by the light. Each sample has a soft
// transition across its own altitude, including nearly horizontal sight lines.
vec2 arqClouds(vec3 ray,float glow){
    float total=0.,value=0.;
    float slope=sqrt(ray.y*ray.y+.008);
    for(int i=0;i<3;i++){
        float k=float(i);
        float layer=ray.y>0.?k:2.-k;
        float delta=310.+layer*51.-eye.y;
        float t=abs(delta)/slope;
        float facing=mix(1.-smoothstep(-32.,32.,delta),smoothstep(-32.,32.,delta),smoothstep(-.06,.06,ray.y));
        float fade=facing*(1.-smoothstep(2100.,3450.,t));
        vec2 p=eye.xz+ray.xz*t;
        float mass=arqDensity(field,p,layer);
        float shade=arqDensity(field,p+sunlight.xz*104.,layer+.25);
        float brush=clouds(p*.0014-motion*1.35)-.5;
        float a=smoothstep(.558,.648,mass+.046*brush)*fade;
        float light=clamp(.48+.19*layer+2.7*(mass-shade)+.17*glow+.21*brush,0.,1.);
        value+=(1.-total)*a*mix(light,smoothstep(.34,.75,light),.42);
        total+=(1.-total)*a;
    }
    return vec2(total,value/max(.001,total));
}
