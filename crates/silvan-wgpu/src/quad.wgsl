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

// Stops and layer texels both hold premultiplied linear-light colors.
fn paint(q:Quad)->vec4<f32>{
    if q.gradient.w < 0. {
        let shadow=rounded_distance(q.local-q.center,q.gradient.xy,q.gradient.z);
        let box_edge=rounded_distance(q.local-q.uv,q.gradient.xy,q.gradient.z);
        let width=max(max(fwidth(shadow)*0.5,0.0001),-1.-q.gradient.w);
        let alpha=(1.-smoothstep(-width,width,shadow))*clamp(0.5+box_edge/max(fwidth(box_edge),0.0001),0.,1.);
        return vec4(q.color.rgb*q.color.a,q.color.a)*alpha;
    }
    if q.gradient.w==3.{return textureLoad(brush_texture,vec2<i32>(q.position.xy),0)*rounded_coverage(q);}
    if q.gradient.w==4.{return vec4(q.color.rgb*q.color.a,q.color.a)*(1.-rounded_coverage(q));}
    if q.gradient.w==2.{return textureLoad(brush_texture,vec2<i32>(q.position.xy),0)*q.color.a;}
    if q.gradient.w==1.{
        let t=dot(q.local,q.gradient.xy)+q.gradient.z;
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
    return vec4(q.color.rgb*q.color.a,q.color.a);
}
@fragment fn raster_fragment(q:Quad)->@location(0) vec4<f32>{
    let pixel=vec2<i32>(q.uv*vec2<f32>(textureDimensions(image)));
    return paint(q)*textureLoad(image,pixel,0).r;
}
fn sampled_image(q:Quad)->vec4<f32>{
    let size=vec2<i32>(textureDimensions(image));
    let pixel=clamp(vec2<i32>(q.uv*vec2<f32>(size)),vec2(0),size-vec2(1));
    return textureLoad(image,pixel,0);
}
@fragment fn premultiplied_fragment(q:Quad)->@location(0) vec4<f32>{return sampled_image(q)*paint(q);}
@fragment fn fragment(q:Quad)->@location(0) vec4<f32>{
    let c=sampled_image(q);
    return vec4(c.rgb*c.a,c.a)*paint(q);
}
