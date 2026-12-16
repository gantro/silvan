// Draw the near bracket first. Only depth testing prevents the base plate
// from overwriting it. The second camera pans half a viewport radius.
struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) id: u32,
}

@vertex fn vertex(@builtin(vertex_index) index: u32, @builtin(instance_index) instance: u32) -> Vertex {
    let corners = array(vec2f(-1,-1), vec2f(1,-1), vec2f(-1,1),
                        vec2f(-1,1), vec2f(1,-1), vec2f(1,1));
    let uv = corners[index];
    let front = (instance & 1u) == 0u;
    let pan = f32(instance >> 1u) * 0.5;
    let p = uv * select(vec2f(1.65, 1.1), vec2f(0.32, 0.68), front);
    return Vertex(vec4f(p.x + pan, p.y, select(0.8, 0.2, front), 1.), uv, select(7u, 42u, front));
}

fn cut(v: Vertex) {
    let q = abs(v.uv);
    if v.id == 42u && (q.x + q.y > 1.78 || length((q - vec2f(0.65,0.76))*vec2f(0.65,1.)) < 0.105) {
        discard;
    }
}

@fragment fn color(v: Vertex) -> @location(0) vec4f {
    cut(v);
    if v.id == 42u {
        let bevel = select(1., 0.7, max(abs(v.uv.x),abs(v.uv.y)) > 0.93);
        return vec4f(vec3f(1., 0.32, 0.05) * bevel, 1.);
    }
    // Premultiplied in linear light.
    return vec4f(0.015, 0.08, 0.2, 0.5);
}

@fragment fn pick(v: Vertex) -> @location(0) u32 {
    cut(v);
    return v.id;
}
