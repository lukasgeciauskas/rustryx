// For tools/browser-check.mjs --init: the page as a browser without WebGPU sees it, so the web
// template loads the module with the WebGL2 fallback and wgpu draws with WebGL2 from the start
// (cargo xtask outside-app --webgl). CI's Linux runners give headless Chrome WebGPU on
// SwiftShader's Vulkan, where the device is lost after the first frame and the page reloads onto
// WebGL2 (fork patch R72; --graphics-lost checks that).
Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined, configurable: true });
