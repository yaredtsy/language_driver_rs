function handler() {}
function fallback() {}
function d(cb: () => void = fallback) { cb(); }
function main(flag: boolean) { d(flag ? handler : undefined); }
