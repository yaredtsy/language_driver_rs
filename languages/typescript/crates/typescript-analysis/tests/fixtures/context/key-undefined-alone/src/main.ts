function run(cb?: () => void) { cb?.(); }
function main(u: any) { run(); run(u); }
