@group(0) @binding(0) var<uniform> sample_data: vec4<f32>;

struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vertex(@builtin(vertex_index) i: u32) -> Vertex {
    let uv = array(vec2f(0.,0.), vec2f(2.,0.), vec2f(0.,2.))[i];
    return Vertex(vec4f(uv * vec2f(2., -2.) + vec2f(-1., 1.), 0., 1.), uv);
}

// Flow lines bend with the same field used to shade the sea.
@fragment
fn field(v: Vertex) -> @location(0) vec4f {
    let time = sample_data.x * 0.075;
    let p = (v.uv - 0.5) * vec2f(sample_data.w, 1.);
    let upwind = vec2f(sin(sample_data.y), -cos(sample_data.y));
    let x = -dot(p, upwind);
    let y = dot(p, vec2f(upwind.y, -upwind.x));
    let flow = y + 0.115*sin(5.*x + 3.*y + time) + 0.033*cos(11.*x - 4.*y + 2.*time);
    let wind = sin(6.*flow + time) * 0.27 + 0.12*cos(12.*flow - 4.*x)
             + 0.5 + 0.05*(sample_data.z - 11.);
    let sea = mix(vec3f(0.004,0.035,0.086), vec3f(0.006,0.24,0.32), smoothstep(0.,0.7,wind));
    let color = mix(sea, vec3f(0.012,0.52,0.41), smoothstep(0.65,1.1,wind));
    let row = floor(flow*54.);
    let lane = abs(fract(flow*54.) - 0.5);
    let random = fract(sin(row*36.21)*4375.2);
    let dash = fract(x*(2.+random*4.) + random*61. - time);
    let streak = (1.-smoothstep(0.02,0.12,lane)) * (0.06 + 0.42*dash*dash);
    return vec4f(color + streak*vec3f(0.45,0.8,0.82),1.);
}

@fragment
fn compass(v: Vertex) -> @location(0) vec4f {
    let p = v.uv*2. - 1.;
    let radius = length(p);
    let angle = atan2(p.x,-p.y);
    let ticks = abs(sin(16.*angle));
    let long_tick = abs(sin(2.*angle)) < 0.08;
    let edge = select(0.82,0.69,long_tick);
    let dial = vec3f(0.91,0.96,0.96);
    let ink = vec3f(0.023,0.087,0.12);
    var color = mix(dial, ink, (1.-smoothstep(0.13,0.38,ticks))*smoothstep(edge,edge+0.03,radius));
    color = mix(color,vec3f(1.), smoothstep(0.95,0.99,radius));
    let needle = vec2f(sin(sample_data.y),-cos(sample_data.y));
    let along = dot(p,needle);
    let across = abs(dot(p,vec2f(needle.y,-needle.x)));
    let tip = select(ink, vec3f(0.,0.34,0.26), along > 0.);
    let width = (0.77 - abs(along))*0.25;
    color = mix(color, tip, 1. - smoothstep(width-0.016,width+0.016,across));
    return vec4f(mix(vec3f(1.),color,smoothstep(0.05,0.08,radius)),1.);
}
