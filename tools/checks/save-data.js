// For tools/checks/split-offline.json (tools/browser-check.mjs --init): the browser says the
// visitor saves data (navigator.connection.saveData), so the app fetches no lazy part in the
// background (examples/lam-asm/src/split.rs) and a page's part is fetched when it opens.
Object.defineProperty(Object.getPrototypeOf(navigator.connection), 'saveData', { get: () => true });
