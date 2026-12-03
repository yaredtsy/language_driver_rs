function top() {}
function callee(cb: () => void) { top(); cb(); }
export function main() { callee(() => {}); }
