// Reads a `Device` from the browser it runs in.
// Usage: paste into the console of a normal tab on https://www.tiktok.com, then store the copied JSON.
(async () => {
  // The console lends `copy` only until the first wait.
  const store = typeof copy === "function" ? copy : null;
  const agent = navigator.userAgent.toLowerCase();
  const platform = navigator.platform.toLowerCase();
  const includesAny = (text, words) => words.some((word) => text.includes(word));
  const attempt = (check) => {
    try {
      return Boolean(check());
    } catch {
      return false;
    }
  };

  // The small drawing goes into every signature, the colorful one into the device report.
  function signatureDrawing() {
    const element = document.createElement("canvas");
    element.width = 48;
    element.height = 16;

    const context = element.getContext("2d");
    context.font = "14px serif";
    context.fillText("龘ฑภ경", 2, 12);
    context.shadowBlur = 2;
    context.arc(8, 8, 8, 0, 2);
    context.stroke();

    return element.toDataURL();
  }

  function reportDrawing() {
    const element = document.createElement("canvas");
    element.width = 94;
    element.height = 31;

    const context = element.getContext("2d");
    const gradient = (line, stops) => {
      const made = context.createLinearGradient(...line);
      for (const [offset, color] of stops) made.addColorStop(offset, color);
      return made;
    };

    context.fillStyle = gradient([10, 0, 180, 1], [
      [0, "red"], [0.1, "white"], [0.2, "blue"], [0.3, "yellow"], [0.4, "purple"], [0.7, "orange"], [1, "magenta"],
    ]);
    context.fillRect(0, 10, 100, 6);

    context.beginPath();
    context.fillStyle = gradient([0, 0, 100, 100], [[0, "green"], [0.5, "yellow"], [0.7, "orange"], [1, "magenta"]]);
    context.arc(50, 10, 25, 0, 2 * Math.PI);
    context.stroke();

    context.fillStyle = "rgba(150, 32, 170, .97)";
    context.font = "12px Sans";
    context.textBaseline = "top";
    context.fillText("*+(}#?🐼 🎅", 18, 18);

    context.shadowBlur = 1;
    context.fillStyle = "rgba(47, 211, 69, .99)";
    context.font = "14px Sans";
    context.fillText("🐼OynG@%tp$", 3, 3);

    context.beginPath();
    context.arc(30, 10, 20, 0, 2 * Math.PI);
    context.strokeStyle = "rgba(255, 12, 220, 1)";
    context.stroke();

    return element.toDataURL("image/png");
  }

  function hooked() {
    const natives = [
      [document.createElement("canvas"), "toDataURL"],
      [navigator, "toString"],
      [document, "createElement"], [document, "getElementById"],
      [JSON, "stringify"], [JSON, "parse"],
      [window, "setInterval"], [window, "eval"], [window, "matchMedia"],
    ];
    const isReplaced = ([owner, name]) =>
      attempt(() => !owner[name].toString().replace(/\s*/g, "").includes("nativecode"));

    return natives.some(isReplaced) || navigator.plugins.toString() !== "[object PluginArray]";
  }

  function webdriver() {
    const own = Object.getOwnPropertyNames(navigator);
    const onWindow = [
      "_selenium", "callSelenium", "_Selenium_IDE_Recorder", "domAutomation", "domAutomationController",
      "__webdriverFunc", "webdriver", "__lastWatirAlert", "__lastWatirConfirm", "__lastWatirPrompt",
      "_WEBDRIVER_ELEM_CACHE",
    ];
    const onDocument = [
      "__webdriver_evaluate", "__selenium_evaluate", "__fxdriver_evaluate", "__driver_evaluate",
      "__webdriver_script_function", "__webdriver_script_func", "__webdriver_script_fn",
      "__webdriver_unwrapped", "__selenium_unwrapped", "__fxdriver_unwrapped", "__driver_unwrapped",
      "$chrome_asyncScriptInfo", "__$webdriverAsyncExecutor",
    ];

    return navigator.webdriver
      || own.includes("webdriver") || own.includes("languages")
      || attempt(() => window.chrome.runtime.connect && window.chrome.runtime.connect() === undefined)
      || onWindow.some((name) => window[name])
      || onDocument.some((name) => document[name])
      || Object.keys(document).some((name) => /\$[a-z]dc_/.test(name) && document[name].cache_);
  }

  function phantom() {
    return !(navigator.plugins instanceof PluginArray)
      || ["_phantom", "callPhantom", "__nightmare"].some((name) => name in window)
      || (!("Audio" in window) && "CanvasRenderingContext2D" in window);
  }

  function foreignDom() {
    return window.toString() !== "[object Window]"
      || !document.toString().includes("Document")
      || navigator.toString() !== "[object Navigator]"
      || agent.includes("jsdom")
      || history.toString() !== "[object History]";
  }

  function inconsistent() {
    const system = agent.includes("macintosh") ? "mac"
      : agent.includes("windows") ? "win"
      : includesAny(agent, ["android", "linux", "cros", "x11"]) ? "linux"
      : includesAny(agent, ["iphone", "ipad", "ipod"]) ? "ios" : "other";

    const apple = ["mac", "iphone", "ipad", "ipod"];
    const matching = { mac: apple, ios: apple, win: ["win"], linux: ["linux", "android", "pike"] };
    const known = ["win", "linux", ...apple];
    return system === "other" ? includesAny(platform, known) : !includesAny(platform, matching[system]);
  }

  function undetectedDriver() {
    const touch = Object.getOwnPropertyDescriptor(navigator, "maxTouchPoints");
    const isTouchReplaced = typeof touch?.get === "function";

    const isRttReplaced = attempt(() => typeof Object.getOwnPropertyDescriptor(navigator.connection, "rtt") === "object");

    const isProxied = attempt(() => {
      try {
        Date.prototype.toString.call(navigator);
      } catch (error) {
        return /[Pp]roxy\./.test(error.stack);
      }
    });

    return isTouchReplaced || isRttReplaced || isProxied;
  }

  function graphics() {
    const context = document.createElement("canvas").getContext("webgl", { stencil: true });
    const parameter = (name) => context.getParameter(context[name]);
    const anisotropy = context.getExtension("EXT_texture_filter_anisotropic");
    const unmasked = context.getExtension("WEBGL_debug_renderer_info");

    return {
      vendor: unmasked ? context.getParameter(unmasked.UNMASKED_VENDOR_WEBGL) : "",
      renderer: unmasked ? context.getParameter(unmasked.UNMASKED_RENDERER_WEBGL) : "",
      version: parameter("VERSION"),
      shading_language_version: parameter("SHADING_LANGUAGE_VERSION"),
      extensions: context.getSupportedExtensions(),
      antialias: context.getContextAttributes().antialias,
      blue_bits: parameter("BLUE_BITS"),
      green_bits: parameter("GREEN_BITS"),
      depth_bits: parameter("DEPTH_BITS"),
      stencil_bits: parameter("STENCIL_BITS"),
      max_anisotropy: anisotropy && context.getParameter(anisotropy.MAX_TEXTURE_MAX_ANISOTROPY_EXT),
      max_combined_texture_image_units: parameter("MAX_COMBINED_TEXTURE_IMAGE_UNITS"),
      max_cube_map_texture_size: parameter("MAX_CUBE_MAP_TEXTURE_SIZE"),
      max_fragment_uniform_vectors: parameter("MAX_FRAGMENT_UNIFORM_VECTORS"),
      max_renderbuffer_size: parameter("MAX_RENDERBUFFER_SIZE"),
      max_texture_image_units: parameter("MAX_TEXTURE_IMAGE_UNITS"),
      max_texture_size: parameter("MAX_TEXTURE_SIZE"),
      max_varying_vectors: parameter("MAX_VARYING_VECTORS"),
      max_vertex_attributes: parameter("MAX_VERTEX_ATTRIBS"),
      max_vertex_texture_image_units: parameter("MAX_VERTEX_TEXTURE_IMAGE_UNITS"),
      max_vertex_uniform_vectors: parameter("MAX_VERTEX_UNIFORM_VECTORS"),
      max_viewport: [...parameter("MAX_VIEWPORT_DIMS")],
      line_widths: [...parameter("ALIASED_LINE_WIDTH_RANGE")],
      point_sizes: [...parameter("ALIASED_POINT_SIZE_RANGE")],
    };
  }

  function webgl2() {
    const context = document.createElement("canvas").getContext("webgl2");
    if (!context) return null;

    const parameter = (name) => context.getParameter(context[name]);
    return {
      version: parameter("VERSION"),
      shading_language_version: parameter("SHADING_LANGUAGE_VERSION"),
      extensions: context.getSupportedExtensions(),
      max_3d_texture_size: parameter("MAX_3D_TEXTURE_SIZE"),
      max_array_texture_layers: parameter("MAX_ARRAY_TEXTURE_LAYERS"),
      max_color_attachments: parameter("MAX_COLOR_ATTACHMENTS"),
      max_draw_buffers: parameter("MAX_DRAW_BUFFERS"),
      max_samples: parameter("MAX_SAMPLES"),
      max_uniform_block_size: parameter("MAX_UNIFORM_BLOCK_SIZE"),
    };
  }

  async function webgpu() {
    const adapter = await navigator.gpu?.requestAdapter();
    if (!adapter) return null;

    const describe = (adapter) => ({
      vendor: adapter?.info.vendor ?? "",
      architecture: adapter?.info.architecture ?? "",
      device: adapter?.info.device ?? "",
      description: adapter?.info.description ?? "",
    });
    const preferring = (powerPreference) => navigator.gpu.requestAdapter({ powerPreference });
    const device = await adapter.requestDevice();

    const limits = {};
    for (const name in device.limits) {
      if (typeof device.limits[name] === "number") limits[name] = device.limits[name];
    }

    return {
      adapter: describe(adapter),
      low_power_adapter: describe(await preferring("low-power")),
      high_performance_adapter: describe(await preferring("high-performance")),
      is_fallback: Boolean(adapter.isFallbackAdapter ?? adapter.info.isFallbackAdapter),
      features: [...adapter.features],
      language_features: [...(navigator.gpu.wgslLanguageFeatures ?? [])],
      limits,
      texture_formats: textureFormats().filter((format) => attempt(() => {
        const usage = GPUTextureUsage.TEXTURE_BINDING;
        device.createTexture({ size: [1, 1, 1], format, usage }).destroy();
        return true;
      })),
      preferred_canvas_format: navigator.gpu.getPreferredCanvasFormat(),
    };
  }

  function textureFormats() {
    const combine = (families, endings) => families.flatMap((family) => endings.map((ending) => family + ending));
    const blocks = ["4x4", "5x4", "5x5", "6x5", "6x6", "8x5", "8x6", "8x8", "10x5", "10x6", "10x8", "10x10", "12x10", "12x12"];

    return [
      ...combine(["r8", "rg8", "rgba8", "eac-r11", "eac-rg11", "bc4-r-", "bc5-rg-", "r16", "rg16", "rgba16"], ["unorm", "snorm"]),
      ...combine(["r8", "rg8", "rgba8", "r16", "rg16", "rgba16", "r32", "rg32", "rgba32"], ["uint", "sint"]),
      ...combine(["r16", "rg16", "rgba16", "r32", "rg32", "rgba32"], ["float"]),
      // The script spells these with a hyphen WebGPU does not know, so they never count as supported.
      ...combine(["bc1-rgba-", "bc2-rgba-", "bc3-rgba-", "bc7-rgba-"], ["unorm", "unorm-srgb"]),
      ...combine(blocks.map((block) => `astc-${block}-`), ["unorm", "unorm-srgb"]),
      "rgba8unorm-srgb", "bgra8unorm", "bgra8unorm-srgb", "rgb9e5ufloat", "rgb10a2uint", "rgb10a2unorm", "rg11b10ufloat",
      "bc6h-rgb-ufloat", "bc6h-rgb-float", "depth16unorm", "depth24plus", "depth24plus-stencil8", "depth32float",
      "depth32float-stencil8", "stencil8",
    ];
  }

  // Asked of an empty frame, because the page adds names of its own.
  function globals() {
    const frame = document.createElement("iframe");
    frame.style.display = "none";
    document.body.appendChild(frame);

    const names = Object.getOwnPropertyNames(frame.contentWindow);
    const functions = names.filter((name) => typeof frame.contentWindow[name] === "function").length;
    frame.remove();

    return { names, functions, eval_length: eval.toString().length };
  }

  function interfaces() {
    const looked = {
      navigator: ["vibrate", "credentials", "storage", "requestMediaKeySystemAccess", "bluetooth"],
      window: [
        "Image", "toolbar", "locationbar", "external", "mozRTCPeerConnection", "postMessage",
        "webkitRequestAnimationFrame", "BluetoothUUID", "netscape", "localStorage", "sessionStorage", "indexedDB",
        "chrome", "InstallTrigger", "StyleMedia", "ApplePaySession",
      ],
    };

    return Object.entries(looked).flatMap(([owner, names]) =>
      names.filter((name) => window[owner][name] != null).map((name) => `${owner}.${name}`));
  }

  function plugins() {
    return Array.from(navigator.plugins, (plugin) => ({
      name: plugin.name,
      file_name: plugin.filename,
      media_types: Array.from(plugin, ({ type, suffixes }) => ({ name: type, suffixes })),
    }));
  }

  // A font is installed if it changes the size of a text.
  function fonts() {
    const generic = ["monospace", "sans-serif", "serif"];
    const known = [
      "Trebuchet MS", "Wingdings", "Sylfaen", "Segoe UI", "Constantia", "SimSun-ExtB", "MT Extra", "Gulim",
      "Leelawadee", "Tunga", "Meiryo", "Vrinda", "CordiaUPC", "Aparajita", "IrisUPC", "Palatino", "Colonna MT",
      "Playbill", "Jokerman", "Parchment", "MS Outlook", "Tw Cen MT", "OPTIMA", "Futura", "AVENIR", "Arial Hebrew",
      "Savoye LET", "Castellar", "MYRIAD PRO",
    ];
    const size = (family) => {
      const text = document.createElement("span");
      text.innerHTML = "mmmmmmmmmmlli";
      text.style.fontSize = "72px";
      text.style.fontFamily = family;

      document.body.appendChild(text);
      const measured = `${text.offsetWidth}x${text.offsetHeight}`;
      text.remove();
      return measured;
    };

    return known.filter((font) => generic.some((family) => size(`${font},${family}`) !== size(family)));
  }

  function audioTypes() {
    const codecs = {
      aac: ["", "aac"], flac: ["", "flac"],
      mp4: ["", "mp4a.40", "mp4a.40.2", "mp4a.40.4", "mp4a.40.5", "mp4a.40.29", "mp4a.6B", "Opus", "flac"],
      mpeg: ["", "mp3"], ogg: ["", "vorbis"], opus: ["", "opus"], wave: ["0", "1"], wav: ["", "1"],
      webm: ["", "vorbis", "opus"], "3gpp": ["", "amr"], "3gpp2": ["", "amr-wb"], ac3: ["", "ac-3"],
      amr: ["", "amr-nb"], aiff: ["", "pcm"], basic: ["", "1"], midi: ["", "midi"], mod: ["", "mod"], mp2: ["", "mp2"],
      "x-aiff": ["", "pcm"], "x-flac": ["", "flac"], "x-wav": ["", "1"], "x-ms-wma": ["", "wma"], "x-pn-wav": ["2"],
    };
    const types = Object.entries(codecs).flatMap(([format, names]) =>
      names.map((codec) => (codec ? `audio/${format}; codecs="${codec}"` : `audio/${format}`)));

    const player = document.createElement("audio");
    return Object.fromEntries(types.map((type) => [type, player.canPlayType(type)]));
  }

  async function permissions() {
    const names = [
      "geolocation", "notifications", "push", "midi", "camera", "microphone", "speaker", "device-info",
      "background-sync", "bluetooth", "persistent-storage", "ambient-light-sensor", "accelerometer", "gyroscope",
      "magnetometer", "clipboard", "accessibility-events", "clipboard-read", "clipboard-write", "payment-handler",
    ];
    const ask = async (name) => {
      try {
        return [name, (await navigator.permissions.query({ name })).state];
      } catch ({ message }) {
        return [name, message.includes("is not a valid enum value") ? "invalid" : "failed"];
      }
    };

    return Object.fromEntries(await Promise.all(names.map(ask)));
  }

  async function battery() {
    if (!navigator.getBattery) return null;

    const { charging, level, chargingTime, dischargingTime } = await navigator.getBattery();
    const seconds = (time) => (Number.isFinite(time) ? time : null);
    return {
      is_charging: charging,
      percent: Math.round(100 * level),
      seconds_to_full: seconds(chargingTime),
      seconds_to_empty: seconds(dischargingTime),
    };
  }

  const { calendar, locale, numberingSystem, timeZone } = Intl.DateTimeFormat().resolvedOptions();

  // Drawn once; a second draw tells whether the browser adds noise.
  const reportDraw = reportDrawing();

  const device = {
    user_agent: navigator.userAgent,
    canvas: {
      signature_drawing: signatureDrawing(),
      report_drawing: reportDraw,
      is_stable: reportDraw === reportDrawing(),
    },
    checks: {
      hooked: attempt(hooked),
      // The scripts can only tell private windows of old Safari, Firefox and Internet Explorer.
      incognito: false,
      webdriver: attempt(webdriver),
      phantom: attempt(phantom),
      node: attempt(() => typeof process === "object" && process.title === "node"),
      // Set while developer tools print to the console, so a harvest cannot measure it.
      debugger: false,
      foreign_dom: attempt(foreignDom),
      local_page: /^(file|http:\/\/localhost|https?:\/\/([0-9]{1,3}(\.[0-9]{1,3}){3}|[a-f0-9]{1,4}(:[a-f0-9]{1,4}){7}))/.test(location.href),
      inconsistent: attempt(inconsistent),
      undetected_driver: attempt(undetectedDriver),
    },
    navigator: {
      app_code_name: navigator.appCodeName,
      app_name: navigator.appName,
      app_version: navigator.appVersion,
      build_id: navigator.buildID,
      do_not_track: navigator.doNotTrack,
      operating_system: navigator.oscpu,
      platform: navigator.platform,
      product: navigator.product,
      product_sub: navigator.productSub,
      vendor: navigator.vendor,
      vendor_sub: navigator.vendorSub,
      device_memory: navigator.deviceMemory,
      hardware_concurrency: navigator.hardwareConcurrency,
      max_touch_points: navigator.maxTouchPoints,
      languages: navigator.languages,
      has_pdf_viewer: navigator.pdfViewerEnabled,
      has_cookies: navigator.cookieEnabled,
      round_trip_milliseconds: navigator.connection?.rtt,
    },
    screen: {
      width: screen.width,
      height: screen.height,
      available_width: screen.availWidth,
      available_height: screen.availHeight,
      color_depth: screen.colorDepth,
      pixel_depth: screen.pixelDepth,
      orientation: screen.orientation.type,
    },
    window: {
      left: window.screenX,
      top: window.screenY,
      width: window.outerWidth,
      height: window.outerHeight,
      page_width: window.innerWidth,
      page_height: window.innerHeight,
      body_width: document.body.clientWidth,
      body_height: document.body.clientHeight,
      pixel_ratio: window.devicePixelRatio,
      has_location_bar: window.locationbar.visible,
    },
    input: {
      can_hover: matchMedia("(hover: hover)").matches,
      pointer: ["fine", "coarse", "none"].find((kind) => matchMedia(`(any-pointer: ${kind})`).matches),
      has_touch_events: attempt(() => document.createEvent("TouchEvent")),
      has_touch_handlers: "ontouchstart" in window,
    },
    graphics: graphics(),
    webgl2: webgl2(),
    webgpu: await webgpu(),
    globals: globals(),
    interfaces: interfaces(),
    plugins: plugins(),
    fonts: fonts(),
    audio_types: audioTypes(),
    permissions: await permissions(),
    locale: {
      name: locale,
      calendar,
      numbering_system: numberingSystem,
      time_zone: timeZone,
      utc_offset_hours: Math.floor(-new Date().getTimezoneOffset() / 60),
    },
    battery: await battery(),
  };

  const json = JSON.stringify(device, null, 2);
  store?.(json);
  return json;
})();
