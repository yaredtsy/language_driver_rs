function run(cb: (() => void) | false) { if (cb) cb(); }
function main(u: any) { run(false); run(u); }
