// For tools/browser-check.mjs --init (and tools/web-load.mjs --simulate webgpu-lost): the
// browser loses the WebGPU device a second after the app's first frame, as headless Chrome on
// SwiftShader's Vulkan does on CI's Linux runners (docs/KNOWN_ISSUES.md). Each device the page
// asks for gets a `lost` promise of this script's, settled with reason "unknown" as a real loss
// is; GPUI reads it when it makes the device. Only on the tab's first load: the page reloads onto
// WebGL2 (fork patch R72), and a second load has a device that stays.
(() => {
  if (!globalThis.GPUAdapter) return;
  let first = false;
  try {
    first = !sessionStorage.getItem('rustryx:lost-simulated');
    sessionStorage.setItem('rustryx:lost-simulated', '1');
  } catch {}
  if (!first) return;
  const real = GPUAdapter.prototype.requestDevice;
  GPUAdapter.prototype.requestDevice = async function (...args) {
    const device = await real.apply(this, args);
    let lose;
    const lost = new Promise((resolve) => { lose = resolve; });
    Object.defineProperty(device, 'lost', { get: () => lost, configurable: true });
    addEventListener('rustryx:first-frame', () => setTimeout(() => {
      lose({ reason: 'unknown', message: 'simulated: the device was lost (tools/checks/webgpu-lost-init.js)' });
    }, 1000), { once: true });
    return device;
  };
})();
