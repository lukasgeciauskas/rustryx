// For tools/browser-check.mjs --init: the page as a browser without WebGPU sees it, so the web
// template loads the module with the WebGL2 fallback and wgpu draws with WebGL2. CI's Linux
// runners give headless Chrome WebGPU on SwiftShader's Vulkan, where GPUI's device is lost after
// the first frame (docs/KNOWN_ISSUES.md); cargo xtask outside-app --webgl checks the WebGL2 path.
Object.defineProperty(Navigator.prototype, 'gpu', { get: () => undefined, configurable: true });
