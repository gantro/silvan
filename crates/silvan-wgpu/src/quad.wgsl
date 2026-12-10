@group(0) @binding(0) var<uniform> viewport: vec4<f32>;
@group(1) @binding(0) var image: texture_2d<f32>;

struct Quad {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
}

@vertex
fn vertex(@builtin(vertex_index) corner: u32, @location(0) rect: vec4<f32>,
          @location(1) color: vec4<f32>, @location(2) region: vec4<f32>) -> Quad {
    let uv = vec2<f32>(f32(corner & 1u), f32(corner >> 1u));
    let xy = (rect.xy + uv * rect.zw) * viewport.xy + vec2(-1.0, 1.0);
    return Quad(vec4(xy, 0.0, 1.0), region.xy + uv * region.zw, color);
}

@fragment
fn raster_fragment(quad: Quad) -> @location(0) vec4<f32> {
    let texel = vec2<i32>(quad.uv * vec2<f32>(textureDimensions(image)));
    let alpha = textureLoad(image, texel, 0).r * quad.color.a;
    return vec4(quad.color.rgb * alpha, alpha);
}

@fragment
fn fragment(quad: Quad) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(image));
    let texel = clamp(vec2<i32>(quad.uv * vec2<f32>(size)), vec2(0), size - vec2(1));
    let color = textureLoad(image, texel, 0) * quad.color;
    return vec4(color.rgb * color.a, color.a);
}
