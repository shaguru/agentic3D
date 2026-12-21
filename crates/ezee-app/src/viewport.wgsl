struct Camera {
    view_projection:mat4x4<f32>,
    eye:vec4<f32>,
    light_positions:array<vec4<f32>,32>,
    light_colors_intensity:array<vec4<f32>,32>,
    light_count:vec4<u32>,
    environment:vec4<f32>,
};
@group(0) @binding(0) var<uniform> camera:Camera;
@group(1) @binding(0) var base_color_map:texture_2d<f32>;
@group(1) @binding(1) var normal_map:texture_2d<f32>;
@group(1) @binding(2) var height_map:texture_2d<f32>;
@group(1) @binding(3) var material_sampler:sampler;
struct Input {
    @location(0) position:vec3<f32>, @location(1) normal:vec3<f32>,
    @location(2) color:vec3<f32>, @location(3) metallic:f32, @location(4) roughness:f32,
    @location(5) emission:vec3<f32>, @location(6) ambient_occlusion:f32,
    @location(7) uv0:vec2<f32>, @location(8) has_uv0:f32, @location(9) opacity:f32,
    @location(10) normal_scale:f32, @location(11) height_scale:f32,
    @location(12) blend_mode:f32, @location(13) transmission:f32
};
struct Output {
    @builtin(position) clip:vec4<f32>, @location(0) position:vec3<f32>,
    @location(1) normal:vec3<f32>, @location(2) color:vec3<f32>,
    @location(3) metallic:f32, @location(4) roughness:f32,
    @location(5) emission:vec3<f32>, @location(6) ambient_occlusion:f32,
    @location(7) uv0:vec2<f32>, @location(8) has_uv0:f32, @location(9) opacity:f32,
    @location(10) normal_scale:f32, @location(11) height_scale:f32,
    @location(12) blend_mode:f32, @location(13) transmission:f32
};
@vertex fn vs_main(v:Input) -> Output {
    var o:Output;
    o.clip=camera.view_projection*vec4<f32>(v.position,1.0);
    o.position=v.position; o.normal=v.normal; o.color=v.color;
    o.metallic=v.metallic; o.roughness=v.roughness;
    o.emission=v.emission; o.ambient_occlusion=v.ambient_occlusion;
    o.uv0=v.uv0; o.has_uv0=v.has_uv0; o.opacity=v.opacity;
    o.normal_scale=v.normal_scale; o.height_scale=v.height_scale;
    o.blend_mode=v.blend_mode; o.transmission=v.transmission;
    return o;
}
fn mapped_normal(v:Output, geometric:vec3<f32>) -> vec3<f32> {
    if(v.has_uv0<0.5){ return geometric; }
    let p_dx=dpdx(v.position); let p_dy=dpdy(v.position);
    let uv_dx=dpdx(v.uv0); let uv_dy=dpdy(v.uv0);
    let tangent_raw=p_dx*uv_dy.y-p_dy*uv_dx.y;
    let tangent=normalize(tangent_raw-geometric*dot(geometric,tangent_raw));
    let bitangent=normalize(cross(geometric,tangent));
    var map=textureSample(normal_map,material_sampler,vec2<f32>(v.uv0.x,1.0-v.uv0.y)).xyz*2.0-vec3<f32>(1.0);
    map.x*=v.normal_scale;
    map.y*=v.normal_scale;
    map.z=max(map.z,0.001);
    let step=vec2<f32>(0.002,0.002);
    let height_u=textureSample(height_map,material_sampler,vec2<f32>(v.uv0.x+step.x,1.0-v.uv0.y)).r
        -textureSample(height_map,material_sampler,vec2<f32>(v.uv0.x-step.x,1.0-v.uv0.y)).r;
    let height_v=textureSample(height_map,material_sampler,vec2<f32>(v.uv0.x,1.0-v.uv0.y+step.y)).r
        -textureSample(height_map,material_sampler,vec2<f32>(v.uv0.x,1.0-v.uv0.y-step.y)).r;
    map.x+=-height_u*v.height_scale;
    map.y+=-height_v*v.height_scale;
    return normalize(tangent*map.x+bitangent*map.y+geometric*map.z);
}
fn pbr_color(v:Output) -> vec3<f32> {
    let texel=textureSample(base_color_map,material_sampler,vec2<f32>(v.uv0.x,1.0-v.uv0.y)).rgb;
    let albedo=v.color*mix(vec3<f32>(1.0),texel,step(0.5,v.has_uv0));
    let view=normalize(camera.eye.xyz-v.position);
    // Match the CPU tracer's two-sided opaque shading convention.
    let geometric=select(normalize(v.normal),-normalize(v.normal),dot(v.normal,view)<0.0);
    let n=mapped_normal(v,geometric);
    let nv=max(dot(n,view),0.000001);
    let rough=max(v.roughness,0.045); let a=rough*rough; let a2=a*a;
    let f0=mix(vec3<f32>(0.04),albedo,vec3<f32>(v.metallic));
    // Constant-environment IBL approximation. The diffuse lobe is reduced
    // for metals while the specular lobe uses Schlick Fresnel and a bounded
    // roughness fade. This keeps environment-only previews useful without
    // pretending that a constant color is an HDR reflection map.
    let env_f=f0+(vec3<f32>(1.0)-f0)*pow(1.0-nv,5.0);
    let env_diffuse=albedo*camera.environment.rgb*(1.0-v.metallic)*0.5;
    let env_specular=env_f*camera.environment.rgb*(1.0-0.5*rough);
    let environment=env_diffuse+env_specular;
    var direct=vec3<f32>(0.0);
    for(var i:u32=0u; i<32u; i=i+1u) {
        if(i>=camera.light_count.x) { break; }
        let to_light=camera.light_positions[i].xyz-v.position;
        let distance_squared=dot(to_light,to_light);
        let epsilon=max(max(max(abs(v.position.x),abs(v.position.y)),abs(v.position.z))*0.0000009536743164,0.00001);
        if(distance_squared<=epsilon*epsilon || camera.light_colors_intensity[i].a==0.0) { continue; }
        let l=to_light/sqrt(distance_squared);
        let nl=max(dot(n,l),0.0);
        if(nl<=0.0) { continue; }
        let visibility=light_transmittance(v.position+n*epsilon,l,sqrt(distance_squared)-epsilon);
        if(visibility<=0.0) { continue; }
        let half_vector=l+view;
        let h=half_vector/max(length(half_vector),0.000000000001);
        let nh=max(dot(n,h),0.0); let vh=max(dot(view,h),0.000001);
        let denom=nh*nh*(a2-1.0)+1.0;
        let d=a2/max(3.14159265*denom*denom,0.000000000001);
        let gv=2.0*nv/(nv+sqrt(a2+(1.0-a2)*nv*nv));
        let gl=2.0*nl/(nl+sqrt(a2+(1.0-a2)*nl*nl));
        let f=f0+(vec3<f32>(1.0)-f0)*pow(1.0-vh,5.0);
        let spec=d*gv*gl*f/max(4.0*nv*nl,0.000000000001);
        let diffuse=(vec3<f32>(1.0)-f)*(1.0-v.metallic)*albedo/3.14159265;
        let light=camera.light_colors_intensity[i].rgb*camera.light_colors_intensity[i].a/distance_squared;
        direct+=(diffuse+spec)*nl*light*visibility;
    }
    let color=direct+environment*v.ambient_occlusion+v.emission;
    // Simple Reinhard display mapping. Output target performs sRGB encoding.
    return color/(color+vec3<f32>(1.0));
}
@fragment fn fs_pbr(v:Output) -> @location(0) vec4<f32> {
    // Alpha-mask remains the default compatibility mode. Opaque materials
    // ignore authored alpha; blended materials are drawn by the second pass.
    let alpha=surface_alpha(v);
    if(v.blend_mode>1.5 || (v.blend_mode<0.5 && alpha<0.5)){ discard; }
    return vec4<f32>(pbr_color(v),1.0);
}
@fragment fn fs_pbr_blend(v:Output) -> @location(0) vec4<f32> {
    if(v.blend_mode<1.5){ discard; }
    let alpha=clamp(surface_alpha(v)*(1.0-v.transmission),0.0,1.0);
    return vec4<f32>(pbr_color(v),alpha);
}
fn surface_alpha(v:Output) -> f32 {
    // sRGB texture formats decode RGB only; alpha remains linear coverage.
    let sampled=textureSampleLevel(base_color_map,material_sampler,vec2<f32>(v.uv0.x,1.0-v.uv0.y),0.0).a;
    return v.opacity*select(1.0,sampled,abs(v.has_uv0)>0.5);
}
// Neutral clay shading used by the viewport's Solid display mode. Keeping a
// separate entry point avoids changing the material-preview path or texture
// bindings while still retaining the same depth and lighting behavior.
@fragment fn fs_solid(v:Output) -> @location(0) vec4<f32> {
    if(v.blend_mode<0.5 && surface_alpha(v)<0.5){ discard; }
    // A negative UV-presence marker denotes component selection feedback.
    // Preserve its authored highlight in Solid mode while ordinary surfaces
    // stay neutral clay and Material preview keeps its own shader path.
    let albedo=select(vec3<f32>(0.62,0.66,0.70),v.color,v.has_uv0<0.0);
    let view=normalize(camera.eye.xyz-v.position);
    let n=select(normalize(v.normal),-normalize(v.normal),dot(v.normal,view)<0.0);
    let nv=max(dot(n,view),0.000001);
    let rough=0.58; let a=rough*rough; let a2=a*a;
    let f0=vec3<f32>(0.04);
    let environment=albedo*camera.environment.rgb;
    var direct=vec3<f32>(0.0);
    for(var i:u32=0u; i<32u; i=i+1u) {
        if(i>=camera.light_count.x) { break; }
        let to_light=camera.light_positions[i].xyz-v.position;
        let distance_squared=dot(to_light,to_light);
        let epsilon=max(max(max(abs(v.position.x),abs(v.position.y)),abs(v.position.z))*0.0000009536743164,0.00001);
        if(distance_squared<=epsilon*epsilon || camera.light_colors_intensity[i].a==0.0) { continue; }
        let l=to_light/sqrt(distance_squared);
        let nl=max(dot(n,l),0.0);
        if(nl<=0.0) { continue; }
        let visibility=light_transmittance(v.position+n*epsilon,l,sqrt(distance_squared)-epsilon);
        if(visibility<=0.0) { continue; }
        let half_vector=l+view;
        let h=half_vector/max(length(half_vector),0.000000000001);
        let nh=max(dot(n,h),0.0); let vh=max(dot(view,h),0.000001);
        let denom=nh*nh*(a2-1.0)+1.0;
        let d=a2/max(3.14159265*denom*denom,0.000000000001);
        let gv=2.0*nv/(nv+sqrt(a2+(1.0-a2)*nv*nv));
        let gl=2.0*nl/(nl+sqrt(a2+(1.0-a2)*nl*nl));
        let f=f0+(vec3<f32>(1.0)-f0)*pow(1.0-vh,5.0);
        let spec=d*gv*gl*f/max(4.0*nv*nl,0.000000000001);
        let diffuse=(vec3<f32>(1.0)-f)*albedo/3.14159265;
        let light=camera.light_colors_intensity[i].rgb*camera.light_colors_intensity[i].a/distance_squared;
        direct+=(diffuse+spec)*nl*light*visibility;
    }
    let color=direct+environment*v.ambient_occlusion;
    return vec4<f32>(color/(color+vec3<f32>(1.0)),1.0);
}
@fragment fn fs_line(v:Output) -> @location(0) vec4<f32> {
    return vec4<f32>(v.color,1.0);
}
// Diagnose rasterized triangle winding, independently of interpolated normals,
// normal maps, lighting, material alpha, and transmission. World-space vertex
// order already includes object transforms and the evaluated modifier stack.
// Both sides write ordinary depth; the topology pass still supplies selection,
// hover, and source-cage outlines above these solid diagnostic colors.
@fragment fn fs_face_orientation(v:Output, @builtin(front_facing) front:bool) -> @location(0) vec4<f32> {
    let orientation=select(vec3<f32>(0.9,0.04,0.025),vec3<f32>(0.04,0.18,0.9),front);
    // A brightness cue preserves the diagnostic hue. Mixing the yellow active
    // face highlight here would turn back-face red orange after sRGB encoding.
    // The existing topology pass keeps gold selection outlines unchanged.
    let color=select(orientation,orientation*0.8,v.has_uv0<0.0);
    return vec4<f32>(color,1.0);
}
// X-ray is intentionally a lightweight session-only pass. It keeps the
// authored base color (and texture when present), but uses alpha blending and
// does not write depth so hidden surfaces remain visible for inspection.
@fragment fn fs_xray(v:Output) -> @location(0) vec4<f32> {
    if(v.blend_mode<0.5 && surface_alpha(v)<0.5){ discard; }
    let texel=textureSample(base_color_map,material_sampler,vec2<f32>(v.uv0.x,1.0-v.uv0.y)).rgb;
    let albedo=v.color*mix(vec3<f32>(1.0),texel,step(0.5,v.has_uv0));
    let tint=mix(albedo,vec3<f32>(0.72,0.78,0.9),0.25);
    return vec4<f32>(tint,0.38);
}
// Cavity/outline is drawn as a second object-topology pass. Keeping this as a
// separate entry point lets the normal line path remain unchanged when the
// effect is disabled.
@fragment fn fs_cavity(v:Output) -> @location(0) vec4<f32> {
    return vec4<f32>(v.color*vec3<f32>(0.28,0.30,0.34),1.0);
}
