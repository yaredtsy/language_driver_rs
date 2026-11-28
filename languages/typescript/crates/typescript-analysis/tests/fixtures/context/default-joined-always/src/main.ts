function handler() {}
function fallback() {}
function d(cb: () => void = fallback) { cb(); }
function main() { d(handler); }
