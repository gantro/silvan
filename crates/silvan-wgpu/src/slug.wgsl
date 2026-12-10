
// Slug v1. Each ray visits the monotone quadratics in its band.
// Integrate the signed crossing over the pixel width; sample the other axis
// across the footprint as well, so shallow curves and thin stems stay smooth.
@vertex
fn slug_vertex(@builtin(vertex_index) corner:u32, @location(0) rect:vec4<f32>,
               @location(1) color:vec4<f32>) -> Quad {
    let uv = vec2<f32>(f32(corner & 1u), f32(corner >> 1u));
    let pad = (uv - 0.5) * viewport.z;
    let xy = (rect.xy + uv * rect.zw + pad) * viewport.xy + vec2(-1.0,1.0);
    return Quad(vec4(xy,0.0,1.0), uv + pad / rect.zw, color);
}

fn data(index:u32) -> vec4<f32> {
    let width = textureDimensions(image).x;
    return textureLoad(image, vec2<i32>(i32(index % width),i32(index / width)), 0);
}

fn scan(uv:vec2<f32>, pixel:vec2<f32>, vertical:bool, header:vec4<f32>) -> f32 {
    let p = select(uv,uv.yx,vertical);
    if p.y < 0.0 || p.y >= 1.0 { return 0.0; }
    let band = data(1u + min(u32(p.y * header.x),u32(header.x)-1u));
    let span = select(band.xy,band.zw,vertical);
    let footprint = select(pixel.x,pixel.y,vertical);
    var winding = 0.0;
    for (var i=0u; i<u32(span.y); i++) {
        let index = u32(span.x) + i*2u;
        let ab = data(index);
        let end = data(index+1u).xy;
        let a = select(ab.xy,ab.yx,vertical);
        let b = select(ab.zw,ab.wz,vertical);
        let c = select(end,end.yx,vertical);
        if p.y < min(a.y,c.y) || p.y >= max(a.y,c.y) { continue; }
        // Stable quadratic root on a monotone segment (including straight lines).
        let d = p.y-a.y;
        let v = b.y-a.y;
        let discriminant = max(0.0,v*v+(a.y-2.0*b.y+c.y)*d);
        let denominator = v + sign(c.y-a.y)*sqrt(discriminant);
        var t = 0.0;
        if denominator != 0.0 { t = clamp(d/denominator,0.0,1.0); }
        let crossing = mix(mix(a.x,b.x,t),mix(b.x,c.x,t),t);
        winding += sign(c.y-a.y)*clamp(0.5+(crossing-p.x)/footprint,0.0,1.0);
    }
    let magnitude = abs(winding);
    if header.y > 0.5 { return 1.0-abs(1.0-(magnitude%2.0)); }
    return min(magnitude,1.0);
}

@fragment
fn slug_fragment(quad:Quad) -> @location(0) vec4<f32> {
    let pixel = max(fwidth(quad.uv),vec2(1e-8));
    let header = data(0u);
    var coverage = 0.0;
    for (var i=0u; i<4u; i++) {
        let delta = (f32(i)+0.5)*0.25-0.5;
        coverage += scan(quad.uv+vec2(0.0,pixel.y*delta),pixel,false,header);
        coverage += scan(quad.uv+vec2(pixel.x*delta,0.0),pixel,true,header);
    }
    let alpha = coverage * 0.125 * quad.color.a;
    return vec4(quad.color.rgb*alpha,alpha);
}
