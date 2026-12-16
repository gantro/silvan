// B7 input fixture. One depth-tested draw of 36 vertices and 10,000 instances.
// camera = [cos(yaw), sin(yaw), zoom, highlighted zero-based instance].
@group(0) @binding(0) var<uniform> camera: vec4f;

struct Output {
    @builtin(position) position: vec4f,
    @location(0) color: vec3f,
}

@vertex
fn vertex(@builtin(vertex_index) i: u32, @builtin(instance_index) id: u32) -> Output {
    let indices = array(
        0u, 2u, 1u, 2u, 3u, 1u, 4u, 5u, 6u, 6u, 5u, 7u,
        0u, 1u, 4u, 4u, 1u, 5u, 2u, 6u, 3u, 3u, 6u, 7u,
        0u, 4u, 2u, 2u, 4u, 6u, 1u, 3u, 5u, 5u, 3u, 7u
    );
    let corner = indices[i];
    let bits = vec3u(corner & 1u, (corner >> 1u) & 1u, corner >> 2u);
    let center = vec3f(f32(id % 100u) - 49.5, f32(id / 100u) - 49.5, 0.);
    let p = center + (vec3f(bits) - 0.5) * vec3f(0.65, 0.65, 0.35);
    let x = camera.x * p.x + camera.y * p.z;
    let z = camera.x * p.z - camera.y * p.x;
    let face = 0.45 + 0.09 * f32(i / 6u);
    let color = select(vec3f(0.12, 0.42, 0.7), vec3f(1., 0.65, 0.1), f32(id) == camera.w);
    return Output(vec4f(vec2f(x, p.y) * (camera.z / 54.), z / 108. + 0.5, 1.), color * face);
}

@fragment
fn fragment(in: Output) -> @location(0) vec4f {
    return vec4f(in.color, 1.);
}
