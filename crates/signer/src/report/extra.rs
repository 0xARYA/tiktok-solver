//! What the extra script reports: the same as the main script, but for a few answers, and much more of the graphics.

use serde_json::{Map, Value, json};

use super::{LOGIN, Subject, main};
use crate::build::ExtraScript;
use crate::device::{Adapter, Device, Graphics, WebGl2, WebGpu};

/// In the order the script lists them.
const WEBGPU_LIMITS: [&str; 34] = [
    "maxTextureDimension1D",
    "maxTextureDimension2D",
    "maxTextureDimension3D",
    "maxTextureArrayLayers",
    "maxBindGroups",
    "maxBindingsPerBindGroup",
    "maxDynamicUniformBuffersPerPipelineLayout",
    "maxDynamicStorageBuffersPerPipelineLayout",
    "maxSampledTexturesPerShaderStage",
    "maxSamplersPerShaderStage",
    "maxStorageBuffersInFragmentStage",
    "maxStorageBuffersInVertexStage",
    "maxStorageBuffersPerShaderStage",
    "maxStorageTexturesInFragmentStage",
    "maxStorageTexturesInVertexStage",
    "maxStorageTexturesPerShaderStage",
    "maxUniformBuffersPerShaderStage",
    "maxUniformBufferBindingSize",
    "maxStorageBufferBindingSize",
    "minUniformBufferOffsetAlignment",
    "minStorageBufferOffsetAlignment",
    "maxVertexBuffers",
    "maxBufferSize",
    "maxVertexAttributes",
    "maxVertexBufferArrayStride",
    "maxInterStageShaderVariables",
    "maxColorAttachments",
    "maxColorAttachmentBytesPerSample",
    "maxComputeWorkgroupStorageSize",
    "maxComputeInvocationsPerWorkgroup",
    "maxComputeWorkgroupSizeX",
    "maxComputeWorkgroupSizeY",
    "maxComputeWorkgroupSizeZ",
    "maxComputeWorkgroupsPerDimension",
];

/// The texture formats the script tries, in order: families, and the endings each comes in.
const TEXTURE_FORMATS: [(&[&str], &[&str]); 16] = [
    (&["r8"], &["unorm", "snorm", "uint", "sint"]),
    (&["r16"], &["uint", "sint", "float"]),
    (&["rg8"], &["unorm", "snorm", "uint", "sint"]),
    (&["r32", "rg16"], &["uint", "sint", "float"]),
    (
        &["rgba8"],
        &["unorm", "unorm-srgb", "snorm", "uint", "sint"],
    ),
    (&["bgra8"], &["unorm", "unorm-srgb"]),
    (&["rgb"], &["9e5ufloat", "10a2uint", "10a2unorm"]),
    (&["rg11b10"], &["ufloat"]),
    (&["rg32", "rgba16", "rgba32"], &["uint", "sint", "float"]),
    (
        &["depth"],
        &[
            "32float",
            "32float-stencil8",
            "24plus",
            "24plus-stencil8",
            "16unorm",
        ],
    ),
    (&["stencil8"], &[""]),
    (
        &["bc1-rgba-", "bc2-rgba-", "bc3-rgba-"],
        &["unorm", "unorm-srgb"],
    ),
    (&["bc4-r-", "bc5-rg-"], &["unorm", "snorm"]),
    (&["bc6h-rgb-"], &["ufloat", "float"]),
    (
        &["bc7-rgba-", "etc2-rgb8-", "etc2-rgb8a1-", "etc2-rgba8-"],
        &["unorm", "unorm-srgb"],
    ),
    (&["eac-r11", "eac-rg11"], &["unorm", "snorm"]),
];

pub fn describe(subject: &Subject, script: &ExtraScript) -> Map<String, Value> {
    let Subject {
        device,
        state,
        loading,
        collected,
        ..
    } = subject;
    let first: Value = serde_json::from_str(main::describe(subject).get()).expect("it is JSON");
    let mut report = first;

    report["tokenList"] = json!([state.ms_token]);
    report["window"]["indexDB"] = report["window"]["indexedDB"].take();
    report["screen"]["scrollbar"] = json!(1);

    let identity = &mut report["wID"];
    identity["aid"] = json!(LOGIN);
    identity["scmVersion"] = json!(script.scm_version);
    identity["seq"] = json!([1]);
    identity["index"] = json!(3);
    identity["timings"]["exScriptLoadedMs"] = json!(loading.extra_script_started);
    identity["timings"]["exInitMs"] = json!(4);
    identity["timings"]["exDeviceReportMs"] =
        json!(collected - loading.opened_at - loading.extra_script_started);
    identity["dFP"]["script"] = json!(117);
    identity["dFP"]["tE"] = json!(256);
    identity["webglEntropy"] = describe_graphics(device);

    let identity = identity.as_object_mut().expect("it is an object");
    for main_only in ["sri", "reqM"] {
        identity.remove(main_only);
    }
    for unanswered in [
        "stack",
        "wProps",
        "load",
        "dProps",
        "ucwd",
        "env",
        "perf",
        "notifyPerm",
        "token",
        "magic",
        "isf",
        "client",
    ] {
        identity.insert(unanswered.into(), Value::Null);
    }

    match report {
        Value::Object(sections) => sections,
        _ => unreachable!("the report is an object"),
    }
}

fn describe_graphics(device: &Device) -> Value {
    json!({
        "webgl1": describe_webgl(&device.graphics),
        "webgl2": describe_webgl2(&device.graphics, device.webgl2.as_ref()),
        "webgpu": describe_webgpu(device.webgpu.as_ref()),
        "webgl1Supported": 2,
        "webgl2Supported": yes_or_no(device.webgl2.is_some()),
        "webgpuSupported": yes_or_no(device.webgpu.is_some()),
    })
}

/// The extra script turns the numbers around: 2 is yes.
fn yes_or_no(answer: bool) -> u32 {
    if answer { 2 } else { 1 }
}

fn describe_webgl(graphics: &Graphics) -> Value {
    json!({
        "supported": 2,
        "vendor": graphics.vendor,
        "renderer": graphics.renderer,
        "version": graphics.version,
        "shadingLanguageVersion": graphics.shading_language_version,
        "extensions": graphics.extensions,
        "extensionCount": graphics.extensions.len(),
        "maxTextureSize": graphics.max_texture_size,
        "maxViewportDims": graphics.max_viewport,
        "maxVertexAttribs": graphics.max_vertex_attributes,
        "maxVertexUniformVectors": graphics.max_vertex_uniform_vectors,
        "maxVaryingVectors": graphics.max_varying_vectors,
        "maxFragmentUniformVectors": graphics.max_fragment_uniform_vectors,
        "maxRenderbufferSize": graphics.max_renderbuffer_size,
        "aliasedLineWidthRange": graphics.line_widths,
        "aliasedPointSizeRange": graphics.point_sizes,
    })
}

fn describe_webgl2(graphics: &Graphics, webgl2: Option<&WebGl2>) -> Value {
    let Some(webgl2) = webgl2 else {
        return json!({ "supported": 1, "extensions": [], "extensionCount": 0 });
    };

    json!({
        "supported": 2,
        "vendor": graphics.vendor,
        "renderer": graphics.renderer,
        "version": webgl2.version,
        "shadingLanguageVersion": webgl2.shading_language_version,
        "extensions": webgl2.extensions,
        "extensionCount": webgl2.extensions.len(),
        "max3DTextureSize": webgl2.max_3d_texture_size,
        "maxArrayTextureLayers": webgl2.max_array_texture_layers,
        "maxColorAttachments": webgl2.max_color_attachments,
        "maxDrawBuffers": webgl2.max_draw_buffers,
        "maxSamples": webgl2.max_samples,
        "maxUniformBlockSize": webgl2.max_uniform_block_size,
    })
}

fn describe_webgpu(webgpu: Option<&WebGpu>) -> Value {
    let formats = texture_formats();
    let Some(webgpu) = webgpu else {
        let nothing = describe_adapter(&Adapter::default());
        return json!({
            "supported": 1,
            "features": [],
            "limits": WEBGPU_LIMITS.map(|_| -1).to_vec(),
            "adapterInfo": nothing,
            "lowPowerAdapterInfo": nothing,
            "highPerformanceAdapterInfo": nothing,
            "isFallbackAdapter": 1,
            "powerPreference": ["N/A", "N/A", "N/A"],
            "textureFormats": vec![1; formats.len()],
            "wgslFeatures": [],
            "misc": {},
        });
    };

    let limit = |name| webgpu.limits.get(name).filter(|limit| **limit > 0);
    let supports = |format: &String| yes_or_no(webgpu.texture_formats.contains(format));

    json!({
        "supported": 2,
        "features": webgpu.features,
        "limits": WEBGPU_LIMITS.map(|name| limit(name).map_or(-1, |limit| *limit as i64)).to_vec(),
        "adapterInfo": describe_adapter(&webgpu.adapter),
        "lowPowerAdapterInfo": describe_adapter(&webgpu.low_power_adapter),
        "highPerformanceAdapterInfo": describe_adapter(&webgpu.high_performance_adapter),
        "isFallbackAdapter": yes_or_no(webgpu.is_fallback),
        "powerPreference": ["Available", "Available", "Available"],
        "textureFormats": formats.iter().map(supports).collect::<Vec<_>>(),
        "wgslFeatures": webgpu.language_features,
        "misc": { "preferredCanvasFormat": webgpu.preferred_canvas_format },
    })
}

/// No browser tells the last three.
fn describe_adapter(adapter: &Adapter) -> Value {
    json!({
        "vendor": adapter.vendor,
        "architecture": adapter.architecture,
        "device": adapter.device,
        "description": adapter.description,
        "backend": "",
        "type": "",
        "driver": "",
    })
}

fn texture_formats() -> Vec<String> {
    const ASTC_BLOCKS: [&str; 14] = [
        "4x4", "5x4", "5x5", "6x5", "6x6", "8x5", "8x6", "8x8", "10x5", "10x6", "10x8", "10x10",
        "12x10", "12x12",
    ];

    let common = TEXTURE_FORMATS.iter().flat_map(|(families, endings)| {
        families.iter().flat_map(|family| {
            endings
                .iter()
                .map(move |ending| format!("{family}{ending}"))
        })
    });
    let astc = ASTC_BLOCKS
        .iter()
        .flat_map(|block| ["unorm", "unorm-srgb"].map(|end| format!("astc-{block}-{end}")));
    let wide = ["unorm", "snorm"]
        .iter()
        .flat_map(|end| ["r16", "rg16", "rgba16"].map(|family| format!("{family}{end}")));

    common.chain(astc).chain(wide).collect()
}
