@group(0) @binding(0) var<uniform> viewport: vec4<f32>;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(2) @binding(0) var brush_texture: texture_2d<f32>;

struct Instance {
    @location(0) rect:vec4<f32>,
    @location(1) color:vec4<f32>,
    @location(2) region:vec4<f32>,
    @location(3) matrix:vec4<f32>,
    @location(4) translation:vec2<f32>,
    @location(5) gradient:vec4<f32>,
}
struct Quad {
    @builtin(position) position:vec4<f32>,
    @location(0) uv:vec2<f32>,
    @location(1) color:vec4<f32>,
    @location(2) local:vec2<f32>,
    @location(3) @interpolate(flat) gradient:vec4<f32>,
    @location(4) @interpolate(flat) center:vec2<f32>,
}
fn corner_uv(corner:u32)->vec2<f32>{return vec2<f32>(f32(corner&1u),f32(corner>>1u));}
fn position(local:vec2<f32>,i:Instance)->vec4<f32>{
    let world=i.matrix.xy*local.x+i.matrix.zw*local.y+i.translation;
    return vec4(world*viewport.xy+vec2(-1.,1.),0.,1.);
}
@vertex fn vertex(@builtin(vertex_index) corner:u32,i:Instance)->Quad{
    let uv=corner_uv(corner);
    let local=i.rect.xy+uv*i.rect.zw;
    return Quad(position(local,i),i.region.xy+uv*i.region.zw,i.color,local,i.gradient,i.rect.xy+0.5*i.rect.zw);
}
@vertex fn layer_vertex(@builtin(vertex_index) corner:u32,i:Instance)->Quad{
    let uv=corner_uv(corner);
    return Quad(vec4(uv*vec2(2.,-2.)+vec2(-1.,1.),0.,1.),uv,i.color,uv,i.gradient,vec2(0.));
}

// Signed distance from a sample to a circular-cornered rectangle in local pixels.
fn rounded_distance(point:vec2<f32>, half_size:vec2<f32>, radius:f32)->f32 {
    let delta=abs(point)-half_size+radius;
    return length(max(delta,vec2(0.)))+min(max(delta.x,delta.y),0.)-radius;
}
fn rounded_coverage(q:Quad)->f32 {
    let d=rounded_distance(q.uv,q.gradient.xy,q.gradient.z);
    return clamp(0.5-d/max(fwidth(d),0.0001),0.,1.);
}

// Standard normal CDF (Abramowitz and Stegun 26.2.17).
fn normal_cdf(z: f32) -> f32 {
    let t=1./(1.+0.2316419*abs(z));
    let tail=0.39894228*exp(-0.5*z*z)*t*(0.31938153+t*(-0.35656378+t*(1.78147794+t*(-1.82125598+t*1.33027443))));
    return select(tail,1.-tail,z>=0.);
}
fn gaussian_span(center: f32, half_width: f32, sigma: f32) -> f32 {
    return normal_cdf((half_width-center)/sigma)-normal_cdf((-half_width-center)/sigma);
}
// Integrate horizontal slices of a circular cap in standard deviations.
// Beyond four sigma the omitted mass is below one RGBA8 alpha level.
fn blurred_cap(p:vec2<f32>, half_size:vec2<f32>, radius:f32, sigma:f32) -> f32 {
    let base=half_size.y-radius;
    let lo=max(-4.,(base-p.y)/sigma);
    let hi=min(4.,(half_size.y-p.y)/sigma);
    if hi<=lo {return 0.;}
    let step=(hi-lo)/16.;
    var sum=0.;
    for(var i=0;i<16;i++) {
        let z=lo+(f32(i)+0.5)*step;
        let dy=p.y+z*sigma-base;
        let half_width=half_size.x-radius+sqrt(max(0.,radius*radius-dy*dy));
        sum+=exp(-0.5*z*z)*gaussian_span(p.x,half_width,sigma);
    }
    return sum*step*0.39894228;
}
fn blurred_box(p:vec2<f32>,half_size:vec2<f32>,radius:f32,sigma:f32) -> f32 {
    let horizontal=gaussian_span(p.x,half_size.x,sigma);
    if radius==0. || abs(p.x)<half_size.x-radius-4.*sigma || abs(p.y)<half_size.y-radius-4.*sigma {
        return horizontal*gaussian_span(p.y,half_size.y,sigma);
    }
    let middle=horizontal*gaussian_span(p.y,half_size.y-radius,sigma);
    return middle+blurred_cap(p,half_size,radius,sigma)+blurred_cap(vec2(p.x,-p.y),half_size,radius,sigma);
}

fn gradient_color(t: f32) -> vec4<f32> {
    let count=i32(textureDimensions(brush_texture).x);
    var lo=0; var hi=count;
    // Upper bound gives coincident stops a sharp edge.
    while lo<hi {
        let mid=(lo+hi)/2;
        if textureLoad(brush_texture,vec2(mid,1),0).x<=t {lo=mid+1;}else{hi=mid;}
    }
    if lo==0 {return textureLoad(brush_texture,vec2(0,0),0);}
    if lo==count{return textureLoad(brush_texture,vec2(count-1,0),0);}
    let a=textureLoad(brush_texture,vec2(lo-1,1),0).x;
    let b=textureLoad(brush_texture,vec2(lo,1),0).x;
    return mix(textureLoad(brush_texture,vec2(lo-1,0),0),textureLoad(brush_texture,vec2(lo,0),0),(t-a)/(b-a));
}
fn paint(q:Quad)->vec4<f32>{
    if q.gradient.w==3.{return textureLoad(brush_texture,vec2<i32>(q.position.xy),0)*rounded_coverage(q);}
    if q.gradient.w==4.{return vec4(q.color.rgb*q.color.a,q.color.a)*(1.-rounded_coverage(q));}
    if q.gradient.w==2.{return textureLoad(brush_texture,vec2<i32>(q.position.xy),0)*q.color.a;}
    if q.gradient.w==8. {return gradient_color(distance(q.local,q.gradient.xy)*q.gradient.z);}
    var coords=q.local;
    if q.gradient.w==6. || q.gradient.w==7. {
        coords=fract(q.uv)*q.color.xy;
        if any(coords>=vec2<f32>(1.)){return vec4(0.);}
        if q.gradient.w==6.{return vec4(1.);}
    }
    if q.gradient.w==1. || q.gradient.w==5. || q.gradient.w==7.{
        let t=dot(coords,q.gradient.xy)+q.gradient.z;
        let c = gradient_color(t);
        if q.gradient.w==1. || c.a==0. {return c;}
        let rgb = c.rgb/c.a;
        let linear = select(pow((rgb+0.055)/1.055, vec3<f32>(2.4)),rgb/12.92,rgb<=vec3<f32>(0.04045));
        return vec4(linear*c.a,c.a);
    }
    return vec4(q.color.rgb*q.color.a,q.color.a);
}
@fragment fn raster_fragment(q:Quad)->@location(0) vec4<f32>{
    let pixel=vec2<i32>(q.uv*vec2<f32>(textureDimensions(image)));
    return paint(q)*textureLoad(image,pixel,0).r;
}
fn sampled_image(q:Quad)->vec4<f32>{
    let size=vec2<i32>(textureDimensions(image));
    let uv=select(q.uv,fract(q.uv)*q.color.xy,q.gradient.w==6.);
    let pixel=clamp(vec2<i32>(uv*vec2<f32>(size)),vec2(0),size-vec2(1));
    return textureLoad(image,pixel,0);
}
@fragment fn premultiplied_fragment(q:Quad)->@location(0) vec4<f32>{return sampled_image(q)*paint(q);}
@fragment fn fragment(q:Quad)->@location(0) vec4<f32>{
    let c=sampled_image(q);
    return vec4(c.rgb*c.a,c.a)*paint(q);
}

@fragment fn shadow_fragment(q:Quad)->@location(0) vec4<f32>{
    let shadow=rounded_distance(q.local-q.center,q.gradient.xy,q.gradient.z);
    let box_edge=rounded_distance(q.local-q.uv,q.gradient.xy,q.gradient.z);
    var coverage=clamp(0.5-shadow/max(fwidth(shadow),0.0001),0.,1.);
    let blur=q.gradient.w;
    if blur>0. {
        coverage=blurred_box(q.local-q.center,q.gradient.xy,q.gradient.z,blur*0.5);
    }
    let alpha=coverage*clamp(0.5+box_edge/max(fwidth(box_edge),0.0001),0.,1.);
    return vec4(q.color.rgb*q.color.a,q.color.a)*alpha;
}

// Evaluate each corner in its own elliptical coordinate system.
fn corner_distance(p:vec2<f32>, size:vec2<f32>, rx:vec4<f32>, ry:vec4<f32>)->f32{
    let edges=vec4(p.y,size.x-p.x,size.y-p.y,p.x);
    var d=-min(min(edges.x,edges.y),min(edges.z,edges.w));
    for(var i=0u;i<4u;i++){
        let delta=vec2(select(edges.w,edges.y,i==1u || i==2u),select(edges.x,edges.z,i>=2u));
        let radius=vec2(rx[i],ry[i]);
        if all(radius>vec2(0.)) && all(delta<radius){
            d=max(d,(length((radius-delta)/radius)-1.)*min(radius.x,radius.y));
        }
    }
    return d;
}
// Horizontal inset of an elliptical corner at a given distance from its top or bottom.
fn cap_inset(y: f32, rx: f32, ry: f32) -> f32 {
    if y >= ry || ry == 0. { return 0.; }
    let t = 1. - y / ry;
    return rx * (1. - sqrt(max(0., 1. - t*t)));
}
fn corner_coverage(p:vec2<f32>,size:vec2<f32>,rx:vec4<f32>,ry:vec4<f32>,sigma:f32)->f32{
    let edge = corner_distance(p, size, rx, ry);
    var coverage = clamp(0.5 - edge / max(fwidth(edge), 0.0001), 0., 1.);

    if sigma > 0. {
        // Convolve horizontal silhouette spans analytically, integrating vertically over ±4σ.
        let lo = max(-4., -p.y / sigma);
        let hi = min(4., (size.y - p.y) / sigma);
        let step = max(0., hi - lo) / 32.;
        var sum = 0.;
        for (var i = 0u; i < 32u; i++) {
            let z = lo + (f32(i) + 0.5) * step;
            let y = p.y + z * sigma;
            let left = max(cap_inset(y, rx.x, ry.x), cap_inset(size.y-y, rx.w, ry.w));
            let right = size.x - max(cap_inset(y, rx.y, ry.y), cap_inset(size.y-y, rx.z, ry.z));
            let span = gaussian_span(p.x - (right+left)*0.5, (right-left)*0.5, sigma);
            sum += exp(-0.5*z*z) * span;
        }
        coverage = sum * step * 0.39894228;
    }
    return coverage;
}
@fragment fn corner_shadow_fragment(q: Quad) -> @location(0) vec4<f32> {
    let rx = textureLoad(image, vec2(0,0), 0);
    let ry = textureLoad(image, vec2(1,0), 0);
    let size = q.gradient.xy * 2.;
    let p = q.local - q.center + q.gradient.xy;
    let owner = corner_distance(q.local - q.uv + q.gradient.xy, size, rx, ry);
    let coverage=corner_coverage(p,size,rx,ry,q.gradient.w*0.5);
    let outside = clamp(0.5 + owner / max(fwidth(owner), 0.0001), 0., 1.);
    return vec4(q.color.rgb * q.color.a, q.color.a) * coverage * outside;
}
@fragment fn edge_fragment(q:Quad)->@location(0) vec4<f32>{
    let rx=textureLoad(image,vec2(0,0),0);
    let ry=textureLoad(image,vec2(1,0),0);
    let w=textureLoad(image,vec2(2,0),0);
    let size=q.gradient.xy;
    let d=corner_distance(q.uv,size,rx,ry);
    let outer=clamp(0.5-d/max(fwidth(d),0.0001),0.,1.);
    if q.gradient.w==1.{return textureLoad(brush_texture,vec2<i32>(q.position.xy),0)*outer;}
    let inner_size=size-vec2(w.y+w.w,w.x+w.z);
    let inside=corner_distance(q.uv-w.wx,inner_size,max(vec4(0.),rx-w.wyyw),max(vec4(0.),ry-w.xxzz));
    let ring=outer*select(1.,clamp(0.5+inside/max(fwidth(inside),0.0001),0.,1.),all(inner_size>vec2(0.)));
    let dist=vec4(q.uv.y,size.x-q.uv.x,size.y-q.uv.y,q.uv.x);
    let relative=select(vec4(1e20),dist/max(w,vec4(0.00001)),w>vec4(0.));
    var side=0u;
    for(var i=1u;i<4u;i++){if relative[i]<relative[side]{side=i;}}
    let c=textureLoad(image,vec2(i32(side)+4,0),0);
    let style=textureLoad(image,vec2(3,0),0)[side];
    let width=max(w[side],0.001);
    let along=select(q.uv.x,q.uv.y,side%2u==1u);
    var ink=1.;
    if style==3.{
        let curve=1.5*width+sin(q.local.x*1.57/width)*width;
        let wave=abs(q.uv.y-curve)-width*0.5;
        return vec4(c.rgb*c.a,c.a)*clamp(0.5-wave/max(fwidth(wave),0.0001),0.,1.);
    }
    if style==1.{ink=select(0.,1.,fract(along/(6.*width))<0.5);}
    if style==2.{
        let x=(fract(along/(2.*width)+0.25)-0.5)*2.*width;
        let depth=select(dist[side],clamp(-d/max(inside-d,0.0001),0.,1.)*width,all(inner_size>vec2(0.)));
        let dot=length(vec2(x,depth-width*0.5))-width*0.5;
        ink=clamp(0.5-dot/max(fwidth(dot),0.0001),0.,1.);
    }
    return vec4(c.rgb*c.a,c.a)*ring*ink;
}

@fragment fn spread_shadow_fragment(q:Quad)->@location(0) vec4<f32>{
    let shape=textureLoad(image,vec2(4,0),0);
    let edge=textureLoad(image,vec2(5,0),0);
    let d=corner_distance(q.uv,edge.xy,textureLoad(image,vec2(2,0),0),textureLoad(image,vec2(3,0),0));
    let inside=clamp(0.5-d/max(fwidth(d),0.0001),0.,1.);
    let mask=corner_coverage(q.uv-shape.xy,shape.zw,textureLoad(image,vec2(0,0),0),textureLoad(image,vec2(1,0),0),edge.z*0.5);
    let coverage=select(0.,mask,all(shape.zw>vec2(0.)));
    let alpha=select(coverage*(1.-inside),(1.-coverage)*inside,edge.w>0.);
    return vec4(q.color.rgb*q.color.a,q.color.a)*alpha;
}
@fragment fn glyph_blur_fragment(q:Quad)->@location(0) vec4<f32>{
    let sigma=q.gradient.xy;
    let radius=min(64,i32(ceil(4.*length(sigma))));
    var sum=0.; var weight=0.;
    let step=sigma*4./f32(max(1,radius));
    for(var i=-radius;i<=radius;i++){
        let z=4.*f32(i)/f32(max(1,radius));
        let w=exp(-0.5*z*z);
        let xy=vec2<i32>(floor(q.position.xy+f32(i)*step));
        let size=vec2<i32>(textureDimensions(brush_texture));
        if all(xy>=vec2(0)) && all(xy<size) {sum+=textureLoad(brush_texture,xy,0).a*w;}
        weight+=w;
    }
    return vec4(q.color.rgb*q.color.a,q.color.a)*(sum/weight);
}
