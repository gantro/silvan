@vertex fn vertex(@builtin(vertex_index) i:u32)->@builtin(position) vec4<f32>{
    let p=array<vec2<f32>,3>(vec2(-1.,-1.),vec2(3.,-1.),vec2(-1.,3.));
    return vec4(p[i],0.,1.);
}
@fragment fn fragment(@builtin(position) pixel:vec4<f32>)->@location(0) vec4<f32>{
    let p=pixel.xy/vec2(720.,320.);
    let q=vec2(p.x*1.75,p.y);
    let field=length(q-vec2(0.58,0.83))+0.28*sin(3.6*q.x-2.2*q.y)+0.14*cos(6.8*q.x+2.8*q.y);
    let rings=field*24.;
    let distance=abs(fract(rings+0.5)-0.5);
    let line=1.-smoothstep(0.075,0.075+fwidth(rings),distance);
    let ink=mix(vec3(0.12,0.12,0.33),vec3(0.24,0.16,0.48),p.x);
    let thread=mix(vec3(0.64,0.68,0.98),vec3(0.95,0.53,0.34),smoothstep(0.4,0.88,p.x+p.y*0.18));
    return vec4(mix(ink,thread,line),1.);
}
