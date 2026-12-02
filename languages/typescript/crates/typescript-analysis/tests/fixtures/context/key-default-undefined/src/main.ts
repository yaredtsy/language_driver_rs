function fallback() {}
function d(cb: () => void = fallback) { cb(); }
function main(u: any) { d(); d(u); }
