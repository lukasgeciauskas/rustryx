// React as the plugins use it outside a renderer: effects run at once.
module.exports = {
  useEffect(f) { const t = f(); if (typeof t === 'function') globalThis.__teardowns.push(t); },
  useLayoutEffect(f) { const t = f(); if (typeof t === 'function') globalThis.__teardowns.push(t); },
  useMemo(f) { return f(); },
  useRef(v) { return {current: v}; },
  useState(v) { return [typeof v === 'function' ? v() : v, () => {}]; },
  useCallback(f) { return f; },
  useId() { return 'id'; },
};
