// A light the user placed: position and reach, color and strength, direction and how much it is bundled
struct Lamp {
    place: vec4<f32>,
    color: vec4<f32>,
    direction: vec4<f32>,
}
struct Frame {
    view_projection: mat4x4<f32>,
    inverse: mat4x4<f32>,
    shadow: mat4x4<f32>,
    eye: vec4<f32>,
    // xyz: direction of the scene light, w: 0 off, 1 on, 2 fully lit scene
    light: vec4<f32>,
    // Colors in display space; ground.w: height of the ground, sun.w: strength
    sky: vec4<f32>,
    horizon: vec4<f32>,
    ground: vec4<f32>,
    sun: vec4<f32>,
    // exposure, contrast, saturation, vignette
    post: vec4<f32>,
    // x: strength of the ground reflection, y: shading, z: 1 in the mirrored picture, w: distance where the ground ends
    extra: vec4<f32>,
    // width and height of the picture, z: strength of the shadow, w: soft boxes of the studio
    size: vec4<f32>,
    // Color of the lines on the ground, w: strength
    grid: vec4<f32>,
    // x: number of lights, y: cut the model open, z: where, w: snow on the ground
    glow: vec4<f32>,
    // fog, rain, snow (0 to 1), time in seconds
    weather: vec4<f32>,
    // Middle of the falling rain and snow, y: hills and trees at the horizon, w: size of its box
    cloud: vec4<f32>,
    lights: array<Lamp, 64>,
}
struct Draw {
    world: mat4x4<f32>,
    normal: mat4x4<f32>,
    color: vec4<f32>,
    // x: specular strength, y: shininess, z: use texture, w: selected
    surface: vec4<f32>,
    // x: what it is made of, see FINISH; y, z: inner and outer radius; w: roughness, or -1
    made: vec4<f32>,
    // xy: repeats of the texture, z: strength of the relief, w: change of the roughness
    detail: vec4<f32>,
    // Whether there are textures for relief, roughness, holes and glow
    maps: vec4<f32>,
    // x: there are baked shadows
    baked: vec4<f32>,
}
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var shadow_map: texture_depth_2d;
@group(0) @binding(2) var shadow_sampler: sampler_comparison;
@group(0) @binding(3) var mirror: texture_2d<f32>;
@group(0) @binding(4) var mirror_sampler: sampler;
@group(0) @binding(5) var near_map: texture_depth_2d;
@group(1) @binding(0) var<uniform> draw: Draw;
@group(2) @binding(0) var diffuse_texture: texture_2d<f32>;
@group(2) @binding(1) var diffuse_sampler: sampler;
@group(2) @binding(2) var normal_texture: texture_2d<f32>;
@group(2) @binding(3) var surface_texture: texture_2d<f32>;
@group(2) @binding(4) var alpha_texture: texture_2d<f32>;
@group(2) @binding(5) var glow_texture: texture_2d<f32>;
@group(2) @binding(6) var baked_texture: texture_2d<f32>;

const SOLID = 0.0;
const RENDERED = 1.0;
const NORMALS = 2.0;
const CHECKER = 3.0;

fn linear(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3(0.0)), vec3(2.2));
}

// The corrections of the Post tab, for colors as they are shown
fn adjust(color: vec3<f32>, at: vec2<f32>) -> vec3<f32> {
    var c = (color - 0.5) * frame.post.y + 0.5;
    c = mix(vec3(dot(c, vec3(0.299, 0.587, 0.114))), c, frame.post.z);
    let from_middle = (at / frame.size.xy - 0.5) * 2.0;
    return clamp(c * (1.0 - frame.post.w * 0.35 * dot(from_middle, from_middle)), vec3(0.0), vec3(1.0));
}

// Tone curve by Krzysztof Narkowicz for light on the model
fn finish(color: vec3<f32>, at: vec2<f32>) -> vec3<f32> {
    let x = color * frame.post.x;
    let c = clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3(0.0), vec3(1.0));
    return adjust(pow(c, vec3(1.0 / 2.2)), at);
}

// Sky and ground have exactly the chosen colors; only the exposure changes them.
fn backdrop(color: vec3<f32>, at: vec2<f32>) -> vec3<f32> {
    return adjust(color * pow(frame.post.x, 1.0 / 2.2), at);
}

fn rain() -> f32 { return frame.weather.y; }
fn snow() -> f32 { return max(frame.weather.z, frame.glow.w); }

fn hash(p: vec3<f32>) -> f32 {
    let q = fract(p * vec3(0.1031, 0.1030, 0.0973));
    let r = q + dot(q, q.yzx + 33.33);
    return fract((r.x + r.y) * r.z);
}

// Soft noise in space, 0 to 1
fn cloudy(p: vec3<f32>) -> f32 {
    let cell = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    var sum = 0.0;
    for (var i = 0; i < 8; i++) {
        let corner = vec3(f32(i & 1), f32((i >> 1) & 1), f32((i >> 2) & 1));
        let w = mix(1.0 - u, u, corner);
        sum += hash(cell + corner) * w.x * w.y * w.z;
    }
    return sum;
}

fn fog_color() -> vec3<f32> {
    return mix(frame.horizon.rgb, vec3(dot(frame.horizon.rgb, vec3(0.3333))), 0.35) * 1.15 + 0.02;
}

// Shown color seen through the fog
fn in_fog(color: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let offset = world - frame.eye.xyz;
    // Denser close to the ground, with slow swathes
    let low = exp(-max(world.y - frame.ground.w, 0.0) * 0.45);
    let swathes = 0.7 + 0.6 * cloudy(world * 0.55 + vec3(frame.weather.w * 0.12, 0.0, frame.weather.w * 0.05));
    let density = frame.weather.x * frame.weather.x * 0.32 * mix(0.55, 1.25, low) * swathes + (rain() + frame.weather.z) * 0.006;
    return mix(color, fog_color(), 1.0 - exp(-length(offset) * density));
}

fn sky_at(height: f32) -> vec3<f32> {
    return mix(frame.horizon.rgb, frame.sky.rgb, clamp((height - 0.07) / 0.53, 0.0, 1.0));
}

// Light that arrives from a direction. `sharp` is 1 for mirrors and 0 for matt surfaces.
fn surroundings(direction: vec3<f32>, sharp: f32) -> vec3<f32> {
    let d = normalize(direction);
    let soft = mix(0.6, 0.12, sharp);
    var color = linear(sky_at(d.y)) * 1.6 + 0.012;
    // Snow throws a lot of light back.
    let below = mix(linear(frame.ground.rgb) * 1.4, linear(ground_base()) * 0.42, smoothstep(0.0, 0.5, snow()));
    color = mix(below, color, smoothstep(-soft, soft, d.y));
    let toward = max(dot(d, -normalize(frame.light.xyz)), 0.0);
    color += linear(frame.sun.rgb) * frame.sun.w * (pow(toward, mix(6.0, 160.0, sharp)) * mix(0.35, 2.4, sharp) + pow(toward, 5.0) * 0.16);
    // Long lamps above the car, as in a photo studio
    let side = abs(abs(d.x) - 0.42);
    let lamp = smoothstep(0.13, 0.05, side) * smoothstep(0.35, 0.6, d.y);
    return color + frame.size.w * lamp * mix(0.25, 1.6, sharp);
}

// Light of the placed lamps on a surface; with shine for polished ones
fn lamps(world: vec3<f32>, n: vec3<f32>, view: vec3<f32>, polished: f32, color: vec3<f32>) -> vec3<f32> {
    var sum = vec3(0.0);
    for (var i = 0; i < i32(frame.glow.x); i++) {
        let lamp = frame.lights[i];
        let offset = lamp.place.xyz - world;
        let distance = length(offset);
        let reach = max(lamp.place.w, 0.01);
        if distance > reach {
            continue;
        }
        let to = offset / max(distance, 1e-4);
        let edge = 1.0 - pow(distance / reach, 4.0);
        let near = edge * edge / (1.0 + 28.0 * distance * distance / (reach * reach) );
        let bundle = mix(1.0, pow(max(dot(-to, lamp.direction.xyz), 0.0), 2.0 + 30.0 * lamp.direction.w), min(lamp.direction.w * 4.0, 1.0));
        let light = linear(lamp.color.rgb) * lamp.color.w * near * bundle;
        let gloss = pow(max(dot(n, normalize(to + view)), 0.0), mix(20.0, 260.0, polished)) * mix(0.05, 1.2, polished);
        sum += light * (color * max(dot(n, to), 0.0) + gloss);
    }
    return sum * 6.0;
}

// Glow of the lamps on the ground as it is shown: a bright, saturated core that fades out softly
fn pool(world: vec3<f32>) -> vec3<f32> {
    var sum = vec3(0.0);
    for (var i = 0; i < i32(frame.glow.x); i++) {
        let lamp = frame.lights[i];
        let offset = world - lamp.place.xyz;
        let reach = max(lamp.place.w, 0.01);
        let distance = length(offset) / reach;
        if distance > 1.6 {
            continue;
        }
        let bundle = mix(1.0, pow(max(dot(normalize(offset), lamp.direction.xyz), 0.0), 1.0 + 24.0 * lamp.direction.w), min(lamp.direction.w * 4.0, 1.0));
        // Lamps that shine upwards leave only a faint light below.
        let down = mix(0.12, 1.0, smoothstep(-0.7, 0.2, -lamp.direction.y));
        let core = exp(-distance * distance * 9.0) * 1.5 + exp(-distance * distance * 2.6) * 0.42;
        sum += lamp.color.rgb * lamp.color.w * core * bundle * down;
    }
    return sum;
}

fn shadow_at(world: vec3<f32>, normal: vec3<f32>) -> f32 {
    if frame.size.z <= 0.0 {
        return 1.0;
    }
    let p = frame.shadow * vec4(world + normal * 0.006, 1.0);
    let uv = vec2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    if any(uv < vec2(0.0)) || any(uv > vec2(1.0)) || p.z > 1.0 {
        return 1.0;
    }
    let step = 1.2 / vec2<f32>(textureDimensions(shadow_map));
    var lit = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2(f32(x), f32(y)) * step, p.z - 0.0012);
        }
    }
    return mix(1.0, lit / 25.0, frame.size.z);
}

// Point in the world that is seen at a place of the picture
fn seen_at(pixel: vec2<i32>) -> vec4<f32> {
    let depth = textureLoad(near_map, pixel, 0);
    let at = (vec2<f32>(pixel) + 0.5) / frame.size.xy;
    let p = frame.inverse * vec4(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, depth, 1.0);
    return vec4(p.xyz / p.w, depth);
}

// Soft shadow where other parts stand close: gaps, corners, folds. 1 is open.
fn corners(clip: vec4<f32>, world: vec3<f32>, n: vec3<f32>) -> f32 {
    if frame.sky.w <= 0.0 {
        return 1.0;
    }
    let distance = length(frame.eye.xyz - world);
    // Meters across one pixel
    let size = length(seen_side(clip, world));
    let reach = clamp(distance * 0.06, 0.02, 0.16);
    let radius = min(reach / max(size, 1e-6), 160.0);
    if radius < 2.0 {
        return 1.0;
    }
    let turn = noise(clip.xy) * 6.2831853;
    let limit = vec2<i32>(frame.size.xy) - 1;
    var sum = 0.0;
    for (var i = 0; i < 20; i++) {
        let k = (f32(i) + 0.5) / 20.0;
        let angle = f32(i) * 2.3999632 + turn;
        let at = vec2<i32>(clip.xy + vec2(cos(angle), sin(angle)) * max(k * k * radius, 1.0));
        if any(at < vec2(0)) || any(at > limit) {
            continue;
        }
        let other = seen_at(at);
        let way = other.xyz - world;
        let far = length(way);
        let above = max(dot(way, n) - 0.0006 - distance * 0.0004, 0.0) / max(far, 1e-5);
        // Things further away than the reach do not count.
        sum += smoothstep(0.08, 0.75, above) * (1.0 - smoothstep(reach * 0.45, reach, far)) * step(other.w, 0.99999);
    }
    return clamp(1.0 - sum / 20.0 * 1.9 * frame.sky.w, 0.0, 1.0);
}

fn seen_side(clip: vec4<f32>, world: vec3<f32>) -> vec3<f32> {
    let at = (clip.xy + vec2(1.0, 0.0)) / frame.size.xy;
    let p = frame.inverse * vec4(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, clip.z, 1.0);
    return p.xyz / p.w - world;
}

// ---------------------------------------------------------------- models

struct Vertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // Place and direction on the part itself, so that patterns turn with it
    @location(3) place: vec3<f32>,
    @location(4) way: vec3<f32>,
    // Layout of the baked shadows
    @location(5) atlas: vec2<f32>,
}

@vertex
fn mesh_vertex(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) atlas: vec2<f32>) -> Vertex {
    let world = draw.world * vec4(position, 1.0);
    return Vertex(frame.view_projection * world, world.xyz, (draw.normal * vec4(normal, 0.0)).xyz, uv, position, normal, atlas);
}

@vertex
fn shadow_vertex(@location(0) position: vec3<f32>) -> @builtin(position) vec4<f32> {
    return frame.view_projection * draw.world * vec4(position, 1.0);
}

// FINISH, in the order of the program
const CARBON = 1.0;
const LEATHER = 2.0;
const FABRIC = 3.0;
const BRUSHED = 4.0;
const METAL = 5.0;
const CHROME = 6.0;
const RUBBER = 7.0;
const TIRE = 8.0;
const ROTOR = 9.0;
const FORGED = 10.0;
const PAINTED = 11.0;
const SCREW = 12.0;
const MACHINED = 13.0;
// Kinds of brake discs
const DRILLED = 2.0;
const SLOTTED = 3.0;
const CERAMIC = 4.0;

// Weave of carbon in 2 x 2 twill. xy: tilt of the thread, z: brightness, w: how much of it can be seen
fn twill(p: vec2<f32>, pixel: f32) -> vec4<f32> {
    let q = p / 0.0042;
    let cell = floor(q);
    let f = q - cell - 0.5;
    let warp = (cell.x + cell.y) - 4.0 * floor((cell.x + cell.y) / 4.0) < 2.0;
    let across = select(f.y, f.x, warp);
    let along = select(f.x, f.y, warp);
    // The threads bend up in the middle and dive below the others at their ends.
    let tilt = select(vec2(along * 0.22, across * 1.1), vec2(across * 1.1, along * 0.22), warp);
    let gap = 1.0 - smoothstep(0.36, 0.5, abs(across)) * 0.75;
    let fibres = 0.85 + 0.3 * soft(select(vec2(q.x * 1.5, q.y * 14.0), vec2(q.x * 14.0, q.y * 1.5), warp));
    return vec4(tilt, select(0.5, 1.5, warp) * gap * fibres, 1.0 - smoothstep(0.35, 1.1, pixel / 0.0042));
}

// Forged carbon: short chips pressed in every direction. xy: tilt, z: brightness, w: how much can be seen
fn chips(p: vec2<f32>, pixel: f32) -> vec4<f32> {
    let q = p / 0.015;
    let cell = floor(q);
    var near = 9.0;
    var second = 9.0;
    var way = vec2(1.0, 0.0);
    var id = 0.0;
    var at = vec2(0.0);
    for (var i = 0; i < 25; i++) {
        let other = cell + vec2(f32(i % 5) - 2.0, f32(i / 5) - 2.0);
        let angle = hash2(other + 3.0) * 6.2831853;
        let d = vec2(cos(angle), sin(angle));
        let offset = q - other - vec2(hash2(other), hash2(other + 17.0));
        // Longer than wide, with torn edges
        let along = dot(offset, d);
        let across = dot(offset, vec2(-d.y, d.x));
        let torn = (soft(offset * 5.0 + other) - 0.5) * 0.28;
        let far = max(abs(along) * 0.5, abs(across) * 1.7) + torn + hash2(other + 41.0) * 0.35;
        if far < near {
            second = near;
            near = far;
            way = d;
            id = hash2(other + 71.0);
            at = vec2(along, across);
        } else {
            second = min(second, far);
        }
    }
    let fibre = soft(vec2(at.x * 1.6, at.y * 34.0) + id * 50.0);
    let edge = smoothstep(0.0, 0.07, second - near);
    let lean = vec2(-way.y, way.x) * (0.55 * (id - 0.5) + 0.35 * (fibre - 0.5)) + way * 0.35 * (hash2(vec2(id, 5.0)) - 0.5);
    return vec4(lean, mix(0.35, 1.0, edge) * (0.52 + 0.75 * id * id + 0.36 * fibre), 1.0 - smoothstep(0.30, 1.0, pixel / 0.015));
}

// Folds between the grains of leather
fn grain(p: vec2<f32>) -> f32 {
    let q = p / 0.0016;
    let cell = floor(q);
    var near = 9.0;
    var second = 9.0;
    for (var i = 0; i < 9; i++) {
        let other = cell + vec2(f32(i % 3) - 1.0, f32(i / 3) - 1.0);
        let d = length(other + vec2(hash2(other), hash2(other + 17.0)) - q);
        second = min(second, max(d, near));
        near = min(near, d);
    }
    return smoothstep(0.0, 0.55, second - near);
}

// Tire or brake disc, drawn around the axis (X). xyz: change of the normal, w: brightness
fn turned_part(kind: f32, place: vec3<f32>, way: vec3<f32>, pixel: f32) -> vec4<f32> {
    let radius = length(place.yz);
    let outward = vec3(0.0, place.yz / max(radius, 1e-4));
    let around = vec3(0.0, -outward.z, outward.y);
    let turn = atan2(place.z, place.y) / 6.2831853;
    let t = clamp((radius - draw.made.y) / max(draw.made.z - draw.made.y, 1e-4), 0.0, 1.0);
    if kind == ROTOR {
        return brake_disc(radius, turn, t, abs(way.x), outward, around, pixel);
    }
    let seen = 1.0 - smoothstep(0.0010, 0.0034, pixel);
    let side = smoothstep(0.55, 0.9, abs(way.x));
    var tilt = vec3(0.0);
    var shade = 1.0;
    // Sidewall: rim guard, rings and a band of fine ribs
    let e = max(0.004, pixel / max(draw.made.z - draw.made.y, 1e-3));
    let h = tire_wall(t, turn, radius);
    tilt += -outward * (tire_wall(t + e, turn, radius) - h) * 2.2 * side;
    tilt += -around * (tire_wall(t, turn + 0.0002, radius) - h) * 2.0 * side;
    // Tread: slanted grooves between the rings that run around
    let count = 64.0;
    let across = place.x / max(draw.made.z * 0.86, 1e-3);
    let slant = turn * count + abs(across - 0.45) * 5.5;
    let wave = abs(fract(slant) - 0.5);
    let groove = smoothstep(0.045, 0.085, wave);
    let sipe = smoothstep(0.012, 0.03, abs(fract(slant * 3.0 + 0.17) - 0.5));
    let tread = 1.0 - side;
    shade *= mix(1.0, mix(0.30, 1.0, groove) * mix(0.72, 1.0, sipe), tread * seen);
    shade *= mix(1.0, 0.86 + 0.28 * h, side);
    shade *= 0.92 + 0.16 * soft(vec2(turn * 900.0, t * 40.0)) * seen;
    return vec4(tilt * seen, shade);
}

// The pads polish the face between two narrow borders. Between the plates the air channels can be seen.
fn brake_disc(radius: f32, turn: f32, t: f32, facing: f32, outward: vec3<f32>, around: vec3<f32>, pixel: f32) -> vec4<f32> {
    let made = draw.made.w;
    let blur = max(pixel, 0.00015);
    if facing < 0.5 {
        let count = 54.0;
        let step = 6.2831853 * radius / count;
        let wall = (abs(fract(turn * count) - 0.5) - 0.27) * step;
        let open = 1.0 - smoothstep(-blur, blur, wall);
        return vec4(0.0, 0.0, 0.0, mix(0.75, 0.10, open * (1.0 - smoothstep(0.004, 0.012, pixel))));
    }
    let seen = 1.0 - smoothstep(0.0003, 0.0022, pixel);
    let ring = soft(vec2(radius * 3400.0, 3.0)) * 0.5 + soft(vec2(radius * 1100.0, 9.0)) * 0.5 - 0.5;
    let bands = soft(vec2(radius * 170.0, 5.0)) - 0.5;
    let worn = smoothstep(0.035, 0.06, t) * smoothstep(0.985, 0.965, t);
    var tilt = outward * ring * 0.07 * seen * worn;
    var shade = mix(0.42, 1.25, worn) * (1.0 + bands * 0.16 * worn) + ring * 0.12 * seen * worn;
    if made == CERAMIC {
        // Short fibres in every direction, darker than steel
        let p = vec2(cos(turn * 6.2831853), sin(turn * 6.2831853)) * radius;
        let fibre = soft(p * vec2(900.0, 260.0)) * 0.5 + soft(p * vec2(240.0, 1000.0) + 40.0) * 0.5;
        shade *= 0.50 + (fibre - 0.5) * 0.55 * (1.0 - smoothstep(0.0006, 0.003, pixel));
        tilt *= 0.5;
    }
    let height = draw.made.z - draw.made.y;
    if made == DRILLED || made == CERAMIC {
        let rows = max(floor(height * 0.80 / 0.0125), 2.0);
        let at = (t - 0.10) / 0.80 * rows;
        if at > 0.0 && at < rows {
            let row = floor(at);
            let count = 30.0;
            // The holes run outwards in curves.
            let along = (fract(turn * count + row * 0.38) - 0.5) * 6.2831853 * radius / count;
            let up = (at - row - 0.5) / rows * 0.80 * height;
            let far = length(vec2(along, up));
            let clear = 1.0 - smoothstep(0.002, 0.008, pixel);
            let rim = smoothstep(0.0040, 0.0034, far) * smoothstep(0.0024, 0.0030, far);
            tilt += (outward * up + around * along) / max(far, 1e-4) * rim * 0.6 * clear;
            shade *= mix(1.0, 0.03, (1.0 - smoothstep(0.0027 - blur, 0.0027 + blur, far)) * clear);
        }
    }
    if made == SLOTTED {
        let count = 12.0;
        let lean = t * 0.55;
        let across = (fract(turn * count + lean) - 0.5) * 6.2831853 * radius / count;
        let inside = smoothstep(0.09, 0.11, t) * smoothstep(0.93, 0.91, t);
        shade *= mix(1.0, 0.10, (1.0 - smoothstep(0.0011 - blur, 0.0011 + blur, abs(across))) * inside);
    }
    return vec4(tilt, shade);
}

// Height of the sidewall. t: from the rim to the tread
fn tire_wall(t: f32, turn: f32, radius: f32) -> f32 {
    var h = smoothstep(0.05, 0.08, t) - smoothstep(0.15, 0.18, t);
    for (var i = 0; i < 3; i++) {
        let at = 0.26 + f32(i) * 0.022;
        h += 0.35 * (smoothstep(at, at + 0.005, t) - smoothstep(at + 0.009, at + 0.014, t));
    }
    let band = smoothstep(0.66, 0.67, t) * (1.0 - smoothstep(0.80, 0.81, t));
    let ribs = smoothstep(0.15, 0.4, abs(fract(turn * 360.0) - 0.5));
    // The band is broken where a name would stand.
    let gap = step(0.18, abs(fract(turn * 2.0) - 0.5));
    return h + band * ribs * gap * 0.35;
}

struct Structure {
    // Change of the normal on the part, brightness, roughness
    tilt: vec3<f32>,
    shade: f32,
}

// The structure seen from the three sides of the part; the side that faces the surface counts most.
fn structure(kind: f32, place: vec3<f32>, way: vec3<f32>, pixel: f32) -> Structure {
    var weight = pow(abs(way), vec3(select(6.0, 14.0, kind == CARBON || kind == FORGED)));
    weight /= weight.x + weight.y + weight.z;
    var result = Structure(vec3(0.0), 0.0);
    for (var side = 0; side < 3; side++) {
        let w = weight[side];
        if w < 0.02 {
            continue;
        }
        let u = (side + 1) % 3;
        let v = (side + 2) % 3;
        let p = vec2(place[u], place[v]);
        var tilt = vec2(0.0);
        var shade = 1.0;
        if kind == CARBON {
            // Woven diagonally to the car, as it is laid
            let turned = vec2(p.x + p.y, p.y - p.x) * 0.7071;
            let t = twill(turned, pixel);
            tilt = vec2(t.x - t.y, t.x + t.y) * 0.7071 * t.w;
            shade = mix(1.0, t.z, t.w);
        } else if kind == FORGED {
            let t = chips(p, pixel);
            tilt = t.xy * t.w;
            shade = mix(1.0, t.z, t.w);
        } else if kind == LEATHER {
            let seen = 1.0 - smoothstep(0.0005, 0.0016, pixel);
            let e = 0.0003;
            let h = grain(p);
            tilt = vec2(h - grain(p + vec2(e, 0.0)), h - grain(p + vec2(0.0, e))) * 0.2 * seen;
            shade = mix(1.0, 0.8 + 0.22 * h, seen);
        } else if kind == FABRIC {
            let seen = 1.0 - smoothstep(0.0006, 0.002, pixel);
            shade = 1.0 + (soft(p * 1100.0) * 0.55 + soft(p * 260.0) * 0.45 - 0.5) * 0.9 * seen + (soft(p * 45.0) - 0.5) * 0.25;
        } else if kind == BRUSHED {
            let seen = 1.0 - smoothstep(0.002, 0.01, pixel);
            let line = soft(vec2(p.x * 1700.0, p.y * 22.0)) - 0.5;
            tilt = vec2(line * 0.22, 0.0) * seen;
            shade = 1.0 + line * 0.35 * seen;
        } else {
            shade = 1.0;
        }
        var turned = vec3(0.0);
        turned[u] = tilt.x;
        turned[v] = tilt.y;
        result.tilt += turned * w;
        result.shade += shade * w;
    }
    return result;
}

@fragment
fn mesh_fragment(v: Vertex) -> @location(0) vec4<f32> {
    if frame.glow.y > 0.5 && v.world.x > frame.glow.z {
        discard;
    }
    var base = draw.color;
    let uv = v.uv * draw.detail.xy;
    let texel = textureSample(diffuse_texture, diffuse_sampler, uv);
    let relief = textureSample(normal_texture, diffuse_sampler, uv);
    let coat = textureSample(surface_texture, diffuse_sampler, uv).rgb;
    let hole = textureSample(alpha_texture, diffuse_sampler, uv).r;
    let shine_through = textureSample(glow_texture, diffuse_sampler, uv).rgb;
    // Directions of the texture on the surface, as the relief needs them
    let dp1 = dpdx(v.world);
    let dp2 = dpdy(v.world);
    let du1 = dpdx(v.uv);
    let du2 = dpdy(v.uv);
    let rounded = max(length(dpdx(normalize(v.normal))), length(dpdy(normalize(v.normal))));
    if frame.extra.z > 0.5 && v.world.y < frame.ground.w - 0.002 {
        discard;
    }
    if draw.surface.z > 0.5 {
        // Logos end where their picture is transparent.
        if draw.surface.z > 1.5 && texel.a < 0.5 {
            discard;
        }
        base = vec4(texel.rgb * base.rgb, base.a);
    }
    if draw.maps.z > 0.5 && hole < 0.5 {
        discard;
    }
    let pixel = max(length(dpdx(v.place)), length(dpdy(v.place)));
    let view = normalize(frame.eye.xyz - v.world);
    // Triangles are drawn from both sides, so the normal is turned towards the viewer.
    var n = normalize(v.normal);
    if dot(n, view) < 0.0 {
        n = -n;
    }
    if frame.extra.y == NORMALS {
        return mark(vec4(n * 0.5 + 0.5, 1.0));
    }
    if frame.extra.y == CHECKER {
        let cell = floor(v.uv * 16.0);
        let odd = abs(cell.x + cell.y) % 2.0;
        let tint = vec3(fract(v.uv), 0.35);
        base = vec4(mix(vec3(0.16), vec3(0.85), odd) * mix(vec3(1.0), tint, 0.45), 1.0);
    }
    if frame.light.w > 1.5 {
        return mark(base);
    }
    if frame.extra.y == SOLID || frame.extra.y == CHECKER {
        return simple(base, n, view);
    }

    // Rain makes everything glossy and darker. Snow stays off the model.
    let drops = rain() * smoothstep(0.55, 0.8, cloudy(v.world * 70.0)) * 0.5;
    let kind = draw.made.x;
    var made = Structure(vec3(0.0), 1.0);
    if kind >= CARBON && kind <= BRUSHED || kind == FORGED {
        made = structure(kind, v.place, normalize(v.way), pixel);
    }
    if kind == TIRE || kind == ROTOR {
        let part = turned_part(kind, v.place, normalize(v.way), pixel);
        made = Structure(part.xyz, part.w);
    }
    if kind == SCREW {
        // The game cuts the head out of a square; its picture is drawn here.
        let corner = fract(v.uv) - 0.5;
        let far = length(corner);
        if far > 0.46 {
            discard;
        }
        let hexagon = max(abs(corner.x), abs(corner.x) * 0.5 + abs(corner.y) * 0.866);
        let blur = max(fwidth(far), 0.01);
        let socket = 1.0 - smoothstep(0.20 - blur, 0.20 + blur, hexagon);
        made.shade = mix(1.3, 0.12, socket) * mix(1.0, 0.55, smoothstep(0.36, 0.46, far));
    }
    // Lines left by the lathe or the pads; along them the light is drawn out.
    var turned = 0.0;
    let from_axis = length(v.place.yz);
    if kind == MACHINED {
        let line = soft(vec2(from_axis * 5200.0, 3.0)) * 0.6 + soft(vec2(from_axis * 1500.0, 9.0)) * 0.4 - 0.5;
        let seen = 1.0 - smoothstep(0.00015, 0.0012, pixel);
        turned = smoothstep(0.6, 0.9, abs(normalize(v.way).x));
        made.shade = 1.0 + line * 0.16 * seen * turned;
    }
    if kind == ROTOR {
        turned = smoothstep(0.75, 0.95, abs(normalize(v.way).x)) * select(1.0, 0.45, draw.made.w == CERAMIC);
    }
    let color = linear(base.rgb) * made.shade * (1.0 - 0.3 * rain());
    let shininess = draw.surface.y;
    var gloss_of = clamp((shininess - 32.0) / 48.0, 0.0, 1.0);
    if kind == CARBON || kind == FORGED { gloss_of = 1.0; }
    if kind == LEATHER { gloss_of = 0.28; }
    if kind == FABRIC || kind == RUBBER || kind == TIRE { gloss_of = 0.0; }
    if kind == BRUSHED { gloss_of = 0.5; }
    if kind == METAL { gloss_of = 0.68; }
    if kind == CHROME { gloss_of = 1.0; }
    if kind == TIRE { gloss_of = 0.12; }
    if kind == ROTOR { gloss_of = 0.62; }
    if kind == PAINTED { gloss_of = 0.82; }
    if kind == SCREW { gloss_of = 0.6; }
    if kind == MACHINED { gloss_of = 0.72; }
    var metal = select(0.0, 1.0, kind >= BRUSHED && kind <= CHROME || kind == ROTOR || kind == SCREW || kind == MACHINED);
    // The game bakes an open surface as a middle grey.
    var covered = 1.0;
    let baked = select(1.0, clamp((textureSample(baked_texture, diffuse_sampler, v.atlas).r - 0.04) / 0.52, 0.0, 1.0), draw.baked.x > 0.5);
    if draw.maps.y > 0.5 {
        gloss_of = 1.0 - smoothstep(0.05, 0.75, clamp(coat.r + draw.detail.w, 0.0, 1.0));
        metal = coat.g;
        covered = coat.b;
    } else if draw.made.w >= 0.0 && kind != ROTOR {
        gloss_of = max(1.0 - smoothstep(0.05, 0.75, draw.made.w), gloss_of * 0.5);
    }
    // Small bends would sparkle, so they are taken as roughness.
    gloss_of *= 1.0 - 0.6 * smoothstep(0.25, 1.2, rounded);
    let polished = max(gloss_of, rain() * 0.75);
    n = normalize(n + (vec3(cloudy(v.world * 90.0), cloudy(v.world * 90.0 + 9.0), cloudy(v.world * 90.0 + 21.0)) - 0.5) * drops);
    // The clear coat of carbon stays smooth; below it every thread has its own direction.
    let smooth_way = n;
    if made.tilt.x != 0.0 || made.tilt.y != 0.0 || made.tilt.z != 0.0 {
        n = normalize(n + (draw.normal * vec4(made.tilt, 0.0)).xyz);
    }
    if draw.maps.x > 0.5 {
        let across = cross(dp2, n);
        let along = cross(n, dp1);
        let t = across * du1.x + along * du2.x;
        let b = across * du1.y + along * du2.y;
        let size = max(dot(t, t), dot(b, b));
        if size > 1e-20 {
            let slope = (relief.xy * 2.0 - 1.0) * draw.detail.z;
            n = normalize(n + (t * slope.x + b * slope.y) / sqrt(size));
        }
    }
    covered *= min(baked, corners(v.clip, v.world, smooth_way));
    let to_light = -normalize(frame.light.xyz);
    let facing = max(dot(n, to_light), 0.0);
    let lit = facing * shadow_at(v.world, n) * frame.light.w * frame.sun.w * mix(0.45, 1.0, covered);
    // Close to the ground less light comes from the sides.
    let height = clamp((v.world.y - frame.ground.w) / 0.5, 0.0, 1.0);
    let occlusion = mix(mix(0.55, 0.85, n.y * 0.5 + 0.5), 1.0, height) * covered;
    var result = color * (surroundings(n, 0.0) * 1.15 * occlusion + linear(frame.sun.rgb) * lit * 1.35);
    result += lamps(v.world, n, view, polished, color);
    // Metal has hardly a color of its own; it shows what is around it.
    var metallic = vec3(0.0);
    if metal > 0.01 {
        var around = surroundings(reflect(-view, n), polished);
        var shine = pow(max(dot(n, normalize(to_light + view)), 0.0), mix(30.0, 300.0, polished)) * lit * mix(0.8, 3.0, polished);
        if turned > 0.0 && from_axis > 1e-4 {
            // Every line mirrors a whole fan of directions across itself.
            let out = normalize((draw.normal * vec4(0.0, v.place.yz / from_axis, 0.0)).xyz);
            var fan = vec3(0.0);
            for (var i = 0; i < 7; i++) {
                let lean = (f32(i) - 3.0) / 3.0;
                fan += surroundings(reflect(-view, normalize(n + out * lean * 0.55)), polished) * (1.0 - 0.6 * abs(lean));
            }
            around = mix(around, fan / 4.6, turned);
            let along = dot(normalize(cross(n, out)), normalize(to_light + view));
            shine = mix(shine, pow(max(1.0 - along * along, 0.0), 60.0) * lit * 0.55, turned);
        }
        let tint = max(linear(base.rgb) * made.shade * 1.5, vec3(0.01));
        metallic = tint * (around * occlusion * 1.1 + linear(frame.sun.rgb) * shine) + color * (0.15 + 0.3 * lit) + lamps(v.world, n, view, polished, color);
    }
    if kind == CARBON || kind == FORGED {
        let sheen = pow(max(dot(n, normalize(to_light + view)), 0.0), 14.0) * lit * 0.35;
        result += (linear(frame.sun.rgb) * sheen + surroundings(reflect(-view, n), 0.35) * 0.10) * made.shade * vec3(0.55, 0.57, 0.6);
        n = smooth_way;
    }
    let half_way = normalize(to_light + view);
    let gloss = pow(max(dot(n, half_way), 0.0), mix(24.0, 420.0, polished)) * mix(0.18, 3.0, polished);
    let fresnel = mix(0.03, 0.05, polished) + 0.95 * pow(1.0 - max(dot(n, view), 0.0), 5.0) * mix(0.22, 1.0, polished);
    let reflected = surroundings(reflect(-view, n), polished);
    // Rubber and cloth swallow the light even at a flat angle.
    let dull = select(1.0, 0.22, kind == TIRE || kind == RUBBER || kind == FABRIC);
    result += reflected * fresnel * dull * mix(occlusion, 1.0, polished * 0.6) + linear(frame.sun.rgb) * gloss * lit * 0.5;
    if kind == PAINTED {
        // A wide soft lamp above the viewer, as a photographer uses it, shows the edges of dark parts.
        let mirrored = reflect(-view, n);
        let sky = dot(surroundings(vec3(0.0, 1.0, 0.0), 0.0), vec3(0.333));
        let soft_box = pow(max(dot(mirrored, normalize(view + vec3(0.0, 1.1, 0.0))), 0.0), 4.0);
        let edge = pow(1.0 - max(dot(n, view), 0.0), 2.0);
        result += vec3(0.95, 0.98, 1.0) * (soft_box * 0.26 + edge * 0.10) * min(sky * 2.5 + 0.15, 1.0) * covered;
    }
    result = mix(result, metallic, metal);
    if draw.maps.w > 0.5 {
        result += linear(shine_through) * 1.2;
    }
    let alpha = clamp(base.a + fresnel * polished * (1.0 - base.a), 0.0, 1.0);
    return mark(vec4(in_fog(finish(result, v.clip.xy), v.world), alpha));
}

// Without surroundings, with the light directions of the older viewer: key, fill and back light plus ambient
fn simple(base: vec4<f32>, n: vec3<f32>, view: vec3<f32>) -> vec4<f32> {
    var directions = array(frame.light.xyz, vec3(1.0, -0.5, -1.0), vec3(0.0, 1.0, 1.0));
    var strengths = array(0.85 * frame.light.w, 0.42, 0.25);
    var light = 0.31;
    var shine = 0.0;
    for (var i = 0; i < 3; i++) {
        let to_light = -normalize(directions[i]);
        light += strengths[i] * max(dot(n, to_light), 0.0);
        let half_way = normalize(to_light + view);
        shine += strengths[i] * pow(max(dot(n, half_way), 0.0), draw.surface.y);
    }
    let alpha = clamp(base.a + shine * draw.surface.x * (1.0 - base.a), 0.0, 1.0);
    return mark(vec4(base.rgb * light + shine * draw.surface.x, alpha));
}

fn mark(color: vec4<f32>) -> vec4<f32> {
    if draw.surface.w > 0.5 {
        return vec4(mix(color.rgb, vec3(1.0, 0.85, 0.1), 0.45), color.a);
    }
    return color;
}

// ---------------------------------------------------------------- surroundings

struct Screen {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec2<f32>,
}

@vertex
fn sky_vertex(@builtin(vertex_index) i: u32) -> Screen {
    let at = vec2(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0);
    return Screen(vec4(at, 1.0, 1.0), at);
}

// Snow in the sun and in the shadow, where only the sky shines on it
fn snow_colors() -> array<vec3<f32>, 2> {
    let around = frame.horizon.rgb * 0.5 + frame.sky.rgb * 0.5;
    let white = min(0.30 + 0.62 * dot(around, vec3(0.3333)) + 0.14 * frame.sun.w, 0.95);
    let grey = vec3(dot(frame.sky.rgb, vec3(0.3333)));
    let blue = max(grey + (frame.sky.rgb - grey) * 1.25, vec3(0.0));
    let shade = mix(blue, vec3(white), mix(0.72, 0.16, smoothstep(0.04, 0.3, frame.sky.b - frame.sky.r))) * 0.94;
    return array(white * mix(vec3(1.0), frame.sun.rgb, 0.45) * vec3(0.985, 0.98, 1.0), min(shade, vec3(white * 0.9)));
}

fn ground_base() -> vec3<f32> {
    let colors = snow_colors();
    return mix(frame.ground.rgb, mix(colors[1], colors[0], 0.78), smoothstep(0.0, 0.5, snow()));
}

fn hash2(p: vec2<f32>) -> f32 {
    let q = fract(vec3(p.xyx) * vec3(0.1031, 0.1030, 0.0973));
    let r = q + dot(q, q.yzx + 33.33);
    return fract((r.x + r.y) * r.z);
}

fn soft(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let f = p - cell;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let low = mix(hash2(cell), hash2(cell + vec2(1.0, 0.0)), u.x);
    let high = mix(hash2(cell + vec2(0.0, 1.0)), hash2(cell + vec2(1.0, 1.0)), u.x);
    return mix(low, high, u.y);
}

// Where people and cars have been, 0 to 1
fn trodden(p: vec2<f32>) -> f32 {
    return smoothstep(0.40, 0.62, soft(p * 0.33 + 7.0) * 0.65 + soft(p * 0.9) * 0.35);
}

// Height of the snow in metres. `detail` removes what would be smaller than a pixel.
fn snow_height(p: vec2<f32>, tread: f32, detail: vec3<f32>) -> f32 {
    let turned = vec2(p.x * 0.8 - p.y * 0.6, p.x * 0.6 + p.y * 0.8);
    var h = soft(p * 0.7) * 0.10 + soft(turned * 2.1) * 0.022;
    // Clumps with steep edges, as snow breaks under wheels and feet
    let clump = soft(turned * 7.0);
    h += (smoothstep(0.32, 0.68, clump) * 0.045 + soft(p * 15.0) * 0.022) * tread * detail.x;
    h += soft(turned * 34.0) * mix(0.0016, 0.009, tread) * detail.y;
    return h + soft(p * 95.0) * mix(0.0007, 0.0022, tread) * detail.z;
}

fn snow_ground(p: vec2<f32>, lit: f32, distance: f32) -> vec3<f32> {
    let pixel = max(max(fwidth(p).x, fwidth(p).y), 1e-5);
    let detail = 1.0 - smoothstep(vec3(0.05, 0.012, 0.0045), vec3(0.16, 0.034, 0.012), vec3(pixel));
    let tread = trodden(p);
    let h = snow_height(p, tread, detail);
    let e = max(0.0035, pixel * 0.7);
    let slope = vec2(snow_height(p + vec2(e, 0.0), tread, detail) - h, snow_height(p + vec2(0.0, e), tread, detail) - h) / e;
    let n = normalize(vec3(-slope.x, 1.0, -slope.y));
    let to_light = -normalize(frame.light.xyz);
    // Clumps throw shadows on the snow behind them.
    let flat = normalize(to_light.xz + vec2(1e-5, 0.0));
    let rise = to_light.y / max(length(to_light.xz), 0.05);
    var open = 1.0;
    for (var i = 1; i <= 5; i++) {
        let step = f32(i) * f32(i) * 0.011;
        let higher = snow_height(p + flat * step, tread, vec3(detail.xy, 0.0)) - h - step * rise;
        open = min(open, 1.0 - smoothstep(0.0, 0.012, higher));
    }
    let sun = clamp(dot(n, to_light) / max(to_light.y, 0.2), 0.0, 1.25) * open * lit * smoothstep(0.0, 1.2, frame.sun.w * frame.light.w);
    let colors = snow_colors();
    // Hollows see less of the sky.
    let hollow = mix(1.0, 0.72 + 0.28 * smoothstep(0.0, 0.05, h - soft(p * 0.7) * 0.10), tread * detail.x);
    var color = mix(colors[1] * hollow, colors[0], clamp(sun, 0.0, 1.0));
    color += max(sun - 1.0, 0.0) * 0.12;
    // Earth and stones show through where the snow is thin.
    let thin = smoothstep(0.52, 0.80, soft(p * 0.23 + 31.0) * 0.6 + soft(p * 1.3 + 3.0) * 0.4) * tread;
    let grain = smoothstep(0.50, 0.66, soft(p * 27.0) * 0.55 + soft(p * 61.0) * 0.45 - clamp(h - 0.10, -0.05, 0.05) * 2.0);
    let earth = vec3(0.36, 0.32, 0.29) * mix(0.55, 1.0, sun) * dot(colors[0], vec3(0.3333));
    color = mix(color, earth, grain * (thin * 0.85 + 0.05 * tread) * detail.y);
    // Crystals that mirror the sun
    let cell = floor(p * 230.0);
    let turn = hash2(cell + floor(frame.eye.xz * 9.0));
    let sparkle = step(0.9988, turn) * detail.z * lit * clamp(sun, 0.0, 1.0) * (1.0 - smoothstep(4.0, 9.0, distance));
    return color + sparkle * 0.5;
}

// Frosted trees, hills and mountains at the horizon. `clear` is the sky behind them.
fn landscape(d: vec3<f32>, clear: vec3<f32>) -> vec3<f32> {
    let around = normalize(d.xz + vec2(1e-6, 0.0));
    let angle = atan2(d.x, d.z);
    let height = d.y / max(length(d.xz), 1e-4);
    let to_sun = normalize(-frame.light.xz + vec2(1e-6, 0.0));
    let sunny = 0.62 + 0.38 * dot(around, -to_sun);
    let colors = snow_colors();
    var color = clear;
    let pixel = max(fwidth(height), 1e-5);
    // Mountains with rocks
    let ridge = 0.055 + 0.17 * pow(soft(around * 2.3 + 5.0), 1.6) + 0.035 * soft(around * 9.0) + 0.014 * soft(around * 31.0) + 0.005 * soft(around * 90.0);
    // Ribs run down the slopes; the side away from the sun lies in blue shadow.
    let face = vec2(angle * 30.0, height * 34.0);
    let bend = vec2(soft(face * 1.3), soft(face * 1.3 + 40.0)) * 1.1;
    let ribs = abs(soft(vec2(face.x * 1.6 + bend.x + face.y * 0.6, face.y * 0.45 + bend.y)) - 0.5) * 1.1
        + abs(soft(vec2(face.x * 4.3 - face.y * 1.4, face.y * 1.3) + bend) - 0.5) * 0.7
        + abs(soft(vec2(face.x * 11.0 + face.y * 3.0, face.y * 4.0)) - 0.5) * 0.4
        + (soft(face * 26.0) - 0.5) * 0.16;
    var rock = mix(colors[1], colors[0], smoothstep(0.26, 0.50, ribs + 0.10 * (sunny - 0.62)));
    let bare = soft(face * vec2(5.0, 9.0) + bend) * 0.4 + soft(face * vec2(16.0, 25.0)) * 0.35 + soft(face * vec2(41.0, 60.0)) * 0.25;
    rock = mix(rock, vec3(0.38, 0.38, 0.41), smoothstep(0.53, 0.68, bare) * 0.75);
    color = mix(color, mix(rock, frame.horizon.rgb, 0.42), smoothstep(-pixel, pixel, ridge - height));
    // Two rows of forest, the further one in haze
    for (var row = 0; row < 2; row++) {
        let r = f32(row);
        let hill = mix(0.040, 0.012, r) + mix(0.055, 0.030, r) * soft(around * mix(2.9, 3.7, r) + 11.0 + r * 17.0);
        let count = mix(420.0, 190.0, r);
        let place = (angle + 3.1415927) / 6.2831853 * count;
        var top = 0.0;
        for (var k = -1; k <= 1; k++) {
            let tree = floor(place) + f32(k);
            let size = mix(0.010, 0.026, r) * (0.45 + 0.9 * hash2(vec2(tree, 3.0 + r)));
            let middle = tree + 0.5 + (hash2(vec2(tree, 9.0 + r)) - 0.5) * 0.7;
            let wide = 0.95 + 0.4 * hash2(vec2(tree, 5.0));
            let ragged = (soft(vec2(place * 9.0, height * mix(1500.0, 800.0, r))) - 0.5) * 0.35;
            top = max(top, size * (1.0 - abs(place - middle) / wide + ragged));
        }
        let shape = smoothstep(-pixel, pixel, hill + top - height);
        // As fine in height as in width
        let leaf = vec2(place, height * count / 6.2831853);
        let needles = soft(leaf * vec2(3.0, 2.4)) * 0.45 + soft(leaf * vec2(7.0, 6.0)) * 0.35 + soft(leaf * vec2(15.0, 14.0)) * 0.2;
        let light = dot(frame.horizon.rgb, vec3(0.3333));
        var wood = mix(vec3(0.17, 0.20, 0.22), vec3(0.42, 0.47, 0.52), smoothstep(0.38, 0.75, needles)) * light;
        wood = mix(wood, frame.horizon.rgb, mix(0.42, 0.10, r));
        color = mix(color, wood * mix(0.75, 1.1, sunny), shape);
        // Snow-covered slope below the trees
        let slope = smoothstep(-pixel, pixel, hill * mix(0.32, 0.45, r) - height);
        color = mix(color, mix(mix(colors[1], colors[0], 0.7), frame.horizon.rgb, mix(0.25, 0.0, r)), slope);
    }
    return color;
}

fn sky_color(direction: vec3<f32>) -> vec3<f32> {
    let height = normalize(direction).y;
    var clear = mix(ground_base(), sky_at(height), smoothstep(-0.075, 0.03, height));
    if frame.cloud.y > 0.5 {
        let toward = max(dot(normalize(direction), -normalize(frame.light.xyz)), 0.0);
        clear = sky_at(height) + frame.sun.rgb * min(frame.sun.w, 2.0) * (pow(toward, 900.0) * 1.2 + pow(toward, 90.0) * 0.22 + pow(toward, 9.0) * 0.05);
        clear = mix(ground_base(), landscape(normalize(direction), clear), smoothstep(-0.006, 0.002, height));
    }
    let grey = (rain() * 0.55 + frame.weather.z * 0.35);
    let covered = mix(clear, vec3(dot(clear, vec3(0.3333))) * mix(0.85, 1.05, frame.weather.z), grey);
    return mix(covered, fog_color(), frame.weather.x * exp(-max(height, 0.0) * mix(7.0, 1.2, frame.weather.x)));
}

fn noise(at: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(at, vec2(0.06711056, 0.00583715))));
}

@fragment
fn sky_fragment(v: Screen) -> @location(0) vec4<f32> {
    let near = frame.inverse * vec4(v.at, 0.0, 1.0);
    let far = frame.inverse * vec4(v.at, 1.0, 1.0);
    let color = backdrop(sky_color(far.xyz / far.w - near.xyz / near.w), v.clip.xy);
    // A little noise hides the steps of the gradient. In the mirrored picture alpha marks the model.
    return vec4(color + (noise(v.clip.xy) - 0.5) / 255.0, 1.0 - frame.extra.z);
}

struct Floor {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
}

@vertex
fn ground_vertex(@builtin(vertex_index) i: u32) -> Floor {
    var corners = array(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0), vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(1.0, 1.0));
    let at = frame.eye.xz + corners[i] * frame.extra.w * 1.5;
    let world = vec3(at.x, frame.ground.w, at.y);
    return Floor(frame.view_projection * vec4(world, 1.0), world);
}

// How much of a point belongs to a line of the grid
fn grid_line(at: vec2<f32>, spacing: f32) -> f32 {
    let p = at / spacing;
    let width = fwidth(p);
    let near = abs(fract(p - 0.5) - 0.5) / max(width, vec2(1e-6));
    let line = 1.0 - min(min(near.x, near.y), 1.0);
    // Lines closer together than a pixel would flicker.
    return line * (1.0 - smoothstep(0.15, 0.6, max(width.x, width.y)));
}

// Slope of the rings that drops leave in puddles
fn ripples(at: vec2<f32>) -> vec2<f32> {
    var sum = vec2(0.0);
    for (var layer = 0; layer < 3; layer++) {
        let p = at * (4.0 + f32(layer) * 1.7) + f32(layer) * 5.3;
        let cell = floor(p);
        let start = hash(vec3(cell, f32(layer)));
        let age = fract(frame.weather.w * 0.9 + start);
        let middle = vec2(hash(vec3(cell, 7.0)), hash(vec3(cell, 13.0))) * 0.5 + 0.25;
        let offset = fract(p) - middle;
        let distance = length(offset);
        let ring = sin((distance - age * 0.5) * 50.0) * smoothstep(0.09, 0.0, abs(distance - age * 0.5)) * (1.0 - age);
        sum += offset / max(distance, 0.01) * ring;
    }
    return sum;
}

@fragment
fn ground_fragment(v: Floor) -> @location(0) vec4<f32> {
    let line = grid_line(v.world.xz, 1.0) * (1.0 - smoothstep(0.0, 0.4, snow()));
    // Rain: a wet floor mirrors sharply, with puddles and rings from the drops.
    let puddles = rain() * smoothstep(0.35, 0.62, cloudy(vec3(v.world.xz * 0.8, 3.0)) * 0.6 + rain() * 0.45);
    let offset = frame.eye.xyz - v.world;
    let view = normalize(offset);
    let up = vec3(0.0, 1.0, 0.0);
    let lit = shadow_at(v.world, up);
    let distance = length(offset.xz);
    var color = mix(frame.ground.rgb, frame.grid.rgb, line * frame.grid.w);
    color *= 1.0 - 0.45 * rain() * (1.0 - snow());
    color *= mix(0.34, 1.0, lit);
    // With little snow the ground shows through in patches.
    let cover = smoothstep(0.0, 0.18, snow() * 1.25 - soft(v.world.xz * 1.1) * 0.55 - soft(v.world.xz * 9.0) * 0.18 - 0.02);
    color = mix(color, snow_ground(v.world.xz, lit, distance), cover);
    let mirror_strength = max(frame.extra.x, puddles) * (1.0 - smoothstep(0.1, 0.6, snow()));
    if mirror_strength > 0.0 {
        // A satin floor: the picture in it gets softer the further away it is.
        let uv = v.clip.xy / frame.size.xy + ripples(v.world.xz) * puddles / max(length(offset), 1.0) * 0.05;
        let aspect = vec2(frame.size.y / frame.size.x, 1.0);
        let turn = noise(v.clip.xy) * 6.2831853;
        let spread = (0.010 + 0.016 * clamp(length(offset) / 12.0, 0.0, 1.0)) * mix(1.0, 0.22, puddles);
        var sum = vec4(0.0);
        for (var i = 0; i < 24; i++) {
            let k = f32(i) + 0.5;
            let angle = k * 2.3999632 + turn;
            let at = uv + vec2(cos(angle), sin(angle)) * sqrt(k / 24.0) * spread * aspect;
            sum += textureSampleLevel(mirror, mirror_sampler, at, 0.0);
        }
        sum /= 24.0;
        let fresnel = 0.48 + 0.52 * pow(1.0 - max(view.y, 0.0), 3.0);
        let strength = clamp(mirror_strength * mix(fresnel, 1.0, puddles * 0.5), 0.0, 1.0);
        // Only the model is mirrored; the sky is part of the chosen ground color.
        color = mix(color, color * 0.45 + sum.rgb * 0.75, sum.a * strength);
        // Broad glow of the light in the floor
        let mirrored = reflect(-view, up);
        let toward = max(dot(mirrored, -normalize(frame.light.xyz)), 0.0);
        color += frame.sun.rgb * frame.sun.w * frame.light.w * lit * strength * (pow(toward, 40.0) * 0.26 + pow(toward, 9.0) * 0.07);
    }
    let glow = pool(v.world);
    let light = 1.0 - exp(-glow * 1.15);
    // The middle turns a little lighter than the color itself.
    let strongest = max(max(glow.r, glow.g), glow.b);
    let lighter = mix(light, vec3(1.0), smoothstep(0.9, 3.2, strongest) * 0.32);
    color = color * (1.0 - max(max(light.r, light.g), light.b) * 0.8) + lighter;
    color += (noise(v.clip.xy + 17.0) - 0.5) / 200.0;
    let reach = frame.extra.w;
    let fade = 1.0 - smoothstep(reach * 0.12, reach * 0.9, distance);
    color = in_fog(color, v.world);
    return vec4(backdrop(color, v.clip.xy), fade * step(0.0, offset.y));
}

// ---------------------------------------------------------------- rain and snow

struct Fall {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec2<f32>,
    // Strength, 1 for snow
    @location(1) kind: vec2<f32>,
}

@vertex
fn fall_vertex(@builtin(vertex_index) i: u32, @builtin(instance_index) n: u32) -> Fall {
    var corners = array(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0), vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(1.0, 1.0));
    let at = corners[i];
    let id = f32(n);
    let falling = frame.weather.z;
    let white = f32(n % 1000u) < 1000.0 * falling / max(falling + rain(), 0.001);
    let random = vec3(hash(vec3(id, 1.0, 5.0)), hash(vec3(id, 2.0, 7.0)), hash(vec3(id, 3.0, 11.0)));
    let size = frame.cloud.w;
    let height = size * 0.6;
    let time = frame.weather.w;
    let speed = select(9.0 + 3.0 * random.y, 0.55 + 0.5 * random.y, white);
    var place = vec3(random.x - 0.5, 0.0, random.z - 0.5) * size;
    let fallen = fract(random.y + time * speed / height);
    place.y = (1.0 - fallen) * height;
    if white {
        place.x += sin(time * 0.9 + id) * 0.18;
        place.z += cos(time * 0.7 + id * 1.7) * 0.18;
    } else {
        place.x += fallen * 0.35;
    }
    let world = vec3(frame.cloud.x, frame.ground.w, frame.cloud.z) + place;
    let view = normalize(frame.eye.xyz - world);
    var up = vec3(0.04, -1.0, 0.0);
    if white {
        up = normalize(cross(view, vec3(view.z, 0.0, -view.x) + vec3(1e-4, 0.0, 0.0)));
    }
    let side = normalize(cross(up, view));
    let distance = length(frame.eye.xyz - world);
    let wide = select(0.0016 + distance * 0.00035, 0.006 + 0.007 * random.x, white);
    let long = select(0.09 + 0.07 * random.x, 0.006 + 0.007 * random.x, white);
    var out: Fall;
    out.clip = frame.view_projection * vec4(world + side * at.x * wide + up * at.y * long, 1.0);
    out.at = at;
    // Drops right in front of the eye would fill the picture.
    let strength = smoothstep(0.35, 1.2, distance) * smoothstep(0.0, 0.08, fallen);
    out.kind = vec2(strength * select(0.30, 0.95, white), select(0.0, 1.0, white));
    return out;
}

@fragment
fn fall_fragment(v: Fall) -> @location(0) vec4<f32> {
    let bright = clamp(dot(frame.horizon.rgb, vec3(0.3333)) * 0.8 + 0.45, 0.0, 1.0);
    let round = smoothstep(1.0, 0.25, length(v.at));
    let streak = (1.0 - abs(v.at.x)) * (1.0 - v.at.y * v.at.y);
    let alpha = mix(streak, round, v.kind.y) * v.kind.x;
    return vec4(vec3(bright) * mix(vec3(0.85, 0.92, 1.0), vec3(1.0), v.kind.y), alpha);
}

// ---------------------------------------------------------------- lines

struct LineVertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex
fn line_vertex(@location(0) position: vec3<f32>, @location(1) color: vec4<f32>) -> LineVertex {
    return LineVertex(frame.view_projection * vec4(position, 1.0), color);
}

@fragment
fn line_fragment(v: LineVertex) -> @location(0) vec4<f32> {
    return v.color;
}
