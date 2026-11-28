function run(cb: (() => void) | undefined) { cb?.(); }
function main(u: any, flag: boolean) { run(u); run(flag ? u : undefined); }
