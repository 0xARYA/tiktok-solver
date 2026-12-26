// Reads a `Device` from the browser it runs in, asking what TikTok's scripts ask.
// Usage: paste into the console of a normal tab on https://www.tiktok.com, then store the copied JSON.
(() => {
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

  function canvas() {
    const element = document.createElement("canvas");
    element.width = 48;
    element.height = 16;

    const context = element.getContext("2d");
    context.font = "14px serif";
    context.fillText("龘ฑภ경", 2, 12);
    context.shadowBlur = 2;
    // No canvas has these two. The scripts set them, so they are kept to compare the drawings.
    context.showOffsetX = 1;
    context.showColor = "lime";
    context.arc(8, 8, 8, 0, 2);
    context.stroke();

    return element.toDataURL();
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

  // The scripts describe a property by its value, or by `true` when it is an object or a function.
  function describe(owner, names) {
    const describeOne = (value) => {
      if (value == null) return false;
      return typeof value === "function" || typeof value === "object" ? true : value;
    };

    return Object.fromEntries(names.map((name) => [name, describeOne(owner[name])]));
  }

  function graphics() {
    const context = document.createElement("canvas").getContext("webgl", { stencil: true });
    if (!context) return { webgl: {}, gpu: "" };

    const parameter = (name) => context.getParameter(context[name]);
    const anisotropy = context.getExtension("EXT_texture_filter_anisotropic");
    const unmasked = context.getExtension("WEBGL_debug_renderer_info");
    const vendor = context.getParameter(unmasked.UNMASKED_VENDOR_WEBGL);
    const renderer = context.getParameter(unmasked.UNMASKED_RENDERER_WEBGL);

    return {
      webgl: {
        supportedExtensions: context.getSupportedExtensions() || [],
        antialias: context.getContextAttributes().antialias,
        blueBits: parameter("BLUE_BITS"),
        depthBits: parameter("DEPTH_BITS"),
        greenBits: parameter("GREEN_BITS"),
        maxAnisotropy: anisotropy ? context.getParameter(anisotropy.MAX_TEXTURE_MAX_ANISOTROPY_EXT) || 2 : null,
        maxCombinedTextureImageUnits: parameter("MAX_COMBINED_TEXTURE_IMAGE_UNITS"),
        maxCubeMapTextureSize: parameter("MAX_CUBE_MAP_TEXTURE_SIZE"),
        maxFragmentUniformVectors: parameter("MAX_FRAGMENT_UNIFORM_VECTORS"),
        maxRenderbufferSize: parameter("MAX_RENDERBUFFER_SIZE"),
        maxTextureImageUnits: parameter("MAX_TEXTURE_IMAGE_UNITS"),
        maxTextureSize: parameter("MAX_TEXTURE_SIZE"),
        maxVaryingVectors: parameter("MAX_VARYING_VECTORS"),
        maxVertexAttribs: parameter("MAX_VERTEX_ATTRIBS"),
        maxVertexTextureImageUnits: parameter("MAX_VERTEX_TEXTURE_IMAGE_UNITS"),
        maxVertexUniformVectors: parameter("MAX_VERTEX_UNIFORM_VECTORS"),
        shadingLanguageVersion: parameter("SHADING_LANGUAGE_VERSION"),
        stencilBits: parameter("STENCIL_BITS"),
        version: parameter("VERSION"),
        vendor,
        renderer,
      },
      gpu: `${vendor}/${renderer}`,
    };
  }

  function plugins() {
    const describePlugin = (plugin) => {
      const types = Array.from(plugin, (mime) => mime.type);
      return plugin.name + (plugin.version || "") + plugin.filename + types.join("");
    };

    const described = Array.from(navigator.plugins).slice(0, 5).map(describePlugin);
    return described.join("##").slice(0, 1024);
  }

  function info() {
    return JSON.stringify({
      navigator: describe(navigator, [
        "appCodeName", "appName", "platform", "product", "productSub", "hardwareConcurrency", "cpuClass",
        "maxTouchPoints", "oscpu", "vendor", "vendorSub", "doNotTrack", "vibrate", "credentials", "storage",
        "requestMediaKeySystemAccess", "bluetooth",
      ]),
      window: describe(window, [
        "Image", "innerHeight", "innerWidth", "screenX", "screenY", "isSecureContext", "devicePixelRatio", "toolbar",
        "locationbar", "ActiveXObject", "external", "mozRTCPeerConnection", "postMessage",
        "webkitRequestAnimationFrame", "BluetoothUUID", "netscape",
      ]),
      document: {
        ...describe(document, ["characterSet", "compatMode", "documentMode", "layers", "images"]),
        location: document.location.host,
      },
      ...graphics(),
      plugins: plugins(),
    });
  }

  const device = {
    user_agent: navigator.userAgent,
    canvas: canvas(),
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
    info: info(),
  };

  const json = JSON.stringify(device, null, 2);
  if (typeof copy === "function") copy(json);
  return json;
})();
