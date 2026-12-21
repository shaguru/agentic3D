struct ShadowNode { min: vec4<f32>, max: vec4<f32>, links: vec4<u32>, };
struct ShadowTriangle {
    a: vec3<f32>, b: vec3<f32>, c: vec3<f32>,
    uv01: vec4<f32>, uv2: vec2<f32>, opacity: f32, transmission: f32,
    image: vec3<u32>, mode: u32,
};
struct ShadowHit { distance: f32, coverage: f32, mode: u32, found: bool, };
@group(0) @binding(1) var<storage, read> shadow_nodes: array<ShadowNode>;
// 24 words per triangle followed by deduplicated packed 8-bit alpha planes.
// Keeping one data buffer preserves the two-storage-buffer capability gate.
@group(0) @binding(2) var<storage, read> shadow_data: array<u32>;

fn shadow_triangle(index: u32) -> ShadowTriangle {
    let p=index*24u;
    var t:ShadowTriangle;
    t.a=vec3<f32>(bitcast<f32>(shadow_data[p]),bitcast<f32>(shadow_data[p+1u]),bitcast<f32>(shadow_data[p+2u]));
    t.b=vec3<f32>(bitcast<f32>(shadow_data[p+4u]),bitcast<f32>(shadow_data[p+5u]),bitcast<f32>(shadow_data[p+6u]));
    t.c=vec3<f32>(bitcast<f32>(shadow_data[p+8u]),bitcast<f32>(shadow_data[p+9u]),bitcast<f32>(shadow_data[p+10u]));
    t.uv01=vec4<f32>(bitcast<f32>(shadow_data[p+12u]),bitcast<f32>(shadow_data[p+13u]),bitcast<f32>(shadow_data[p+14u]),bitcast<f32>(shadow_data[p+15u]));
    t.uv2=vec2<f32>(bitcast<f32>(shadow_data[p+16u]),bitcast<f32>(shadow_data[p+17u]));
    t.opacity=bitcast<f32>(shadow_data[p+18u]); t.transmission=bitcast<f32>(shadow_data[p+19u]);
    t.image=vec3<u32>(shadow_data[p+20u],shadow_data[p+21u],shadow_data[p+22u]);
    t.mode=shadow_data[p+23u];
    return t;
}
fn alpha_pixel(image:vec3<u32>, x:i32, y:i32) -> f32 {
    let w=i32(image.y); let h=i32(image.z);
    let pixel=u32(((y%h+h)%h)*w+(x%w+w)%w);
    let word=shadow_data[image.x+pixel/4u];
    return f32((word>>((pixel%4u)*8u))&255u)/255.0;
}
fn sampled_alpha(image:vec3<u32>, uv:vec2<f32>) -> f32 {
    if(image.y==0u || image.z==0u){ return 1.0; }
    let pixel=vec2<f32>(fract(uv.x),1.0-fract(uv.y))*vec2<f32>(f32(image.y),f32(image.z))-vec2<f32>(0.5);
    let base=vec2<i32>(floor(pixel)); let f=fract(pixel);
    let a=mix(alpha_pixel(image,base.x,base.y),alpha_pixel(image,base.x+1,base.y),f.x);
    let b=mix(alpha_pixel(image,base.x,base.y+1),alpha_pixel(image,base.x+1,base.y+1),f.x);
    return mix(a,b,f.y);
}
fn shadow_coverage(t:ShadowTriangle, bary:vec3<f32>) -> f32 {
    if(t.mode==1u){ return 1.0; }
    let uv=t.uv01.xy*bary.x+t.uv01.zw*bary.y+t.uv2*bary.z;
    let alpha=clamp(t.opacity*sampled_alpha(t.image,uv),0.0,1.0);
    if(t.mode==0u){ return select(0.0,1.0,alpha>=0.5); }
    return alpha*(1.0-t.transmission);
}

fn bounds_hit(node: ShadowNode, o: vec3<f32>, d: vec3<f32>, limit: f32) -> bool {
    var near = 0.0;
    var far = limit;
    for(var axis = 0u; axis < 3u; axis += 1u) {
        if(abs(d[axis]) < 1.0e-20) {
            if(o[axis] < node.min[axis] || o[axis] > node.max[axis]) { return false; }
        } else {
            let a = (node.min[axis] - o[axis]) / d[axis];
            let b = (node.max[axis] - o[axis]) / d[axis];
            near = max(near, min(a,b)); far = min(far, max(a,b));
            if(far < near) { return false; }
        }
    }
    return true;
}
fn triangle_hit(t: ShadowTriangle, o: vec3<f32>, d: vec3<f32>, limit: f32) -> vec3<f32> {
    let e1 = t.b - t.a; let e2 = t.c - t.a;
    let p = cross(d,e2); let det = dot(e1,p);
    if(abs(det) < 1.0e-12) { return vec3<f32>(0.0); }
    let inv = 1.0 / det; let v = o - t.a;
    let u = dot(v,p) * inv;
    if(u < 0.0 || u > 1.0) { return vec3<f32>(0.0); }
    let q = cross(v,e1); let w = dot(d,q) * inv;
    if(w < 0.0 || u + w > 1.0) { return vec3<f32>(0.0); }
    let distance = dot(e2,q) * inv;
    if(distance<=1.0e-7 || distance>=limit){ return vec3<f32>(0.0); }
    return vec3<f32>(distance,u,w);
}
fn nearest_shadow(o:vec3<f32>, d:vec3<f32>, limit:f32) -> ShadowHit {
    var hit:ShadowHit; hit.distance=limit; hit.coverage=0.0; hit.mode=1u; hit.found=false;
    var i = 0u;
    // Preorder escape links avoid per-fragment stacks or depth truncation.
    while(i < camera.light_count.y) {
        let node = shadow_nodes[i];
        if(!bounds_hit(node,o,d,hit.distance)) { i = node.links.x; continue; }
        for(var j = 0u; j < node.links.z; j += 1u) {
            let triangle=shadow_triangle(node.links.y+j);
            let candidate=triangle_hit(triangle,o,d,hit.distance);
            if(candidate.x<=0.0){ continue; }
            let coverage=shadow_coverage(triangle,vec3<f32>(1.0-candidate.y-candidate.z,candidate.y,candidate.z));
            if(coverage<=0.0){ continue; }
            hit.distance=candidate.x; hit.coverage=coverage; hit.mode=triangle.mode; hit.found=true;
        }
        i += 1u;
    }
    return hit;
}
fn light_transmittance(origin:vec3<f32>, d:vec3<f32>, limit:f32) -> f32 {
    var o=origin; var remaining=limit; var visibility=1.0;
    // Match CPU bounded compositing. Nearest hits avoid counting both
    // triangles along a shared face diagonal.
    for(var layer=0u; layer<8u; layer+=1u){
        if(remaining<=0.00001){ break; }
        let hit=nearest_shadow(o,d,remaining);
        if(!hit.found){ break; }
        if(hit.mode!=2u){ return 0.0; }
        visibility*=1.0-hit.coverage;
        if(visibility<=0.0001){ return 0.0; }
        let advance=hit.distance+max(hit.distance*0.0000009536743164,0.00001);
        o+=d*advance; remaining-=advance;
    }
    return visibility;
}
