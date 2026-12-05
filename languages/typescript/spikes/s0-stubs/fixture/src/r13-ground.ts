// Spike 5, the ground. One open site per origin. Expected origin of each, written before the first run.
// Totals expected for r13-ground.ts (r13-ground-helper.ts has no site): 22 sites = 4 resolved by a project body (`local(1)`,
//   `new Plain()`, `ov(1)` through its implementation, `projectMaker()`) + 6 library by name (mkKey, Layer.succeed, wrapOpen, getFn,
//   getFnAsync, getRec) + 12 open, listed here.
// OPEN (expected origin, detail):
//   w(1)         wrapped      `lib/Ground wrapOpen`, class 3
//   api.record(1)   key-read  `src/r13-ground.ts:23 Analytics`
//   record(2)    key-read     `src/r13-ground.ts:23 Analytics`
//   f(3)         lib-result   `lib/Ground getFn`, class 3
//   g(4)         lib-result   `lib/Ground getFnAsync`, class 3
//   run()        lib-result   `lib/Ground getRec`, class 3   (a name taken out by a pattern)
//   h(5)         project-result   (base `.`)
//   cb(6)        parameter    `(x: number) => void`
//   run2()       parameter    (a name taken out by a pattern)
//   this.cb2()   this
//   fnConst(7)   import
//   t.go()       other        callee text `t.go`
import { getFn, getFnAsync, getRec, mkKey, wrapOpen } from "lib/Ground";
import * as Layer from "lib/Layer";
import { fnConst } from "./r13-ground-helper";

interface AnalyticsApi { record(x: number): void }
class Analytics extends mkKey<AnalyticsApi>("Analytics") {}
Layer.succeed(Analytics, { record: () => {} });

function local(x: number) { return x; }
local(1);
class Plain {}
new Plain();
function ov(x: string): void;
function ov(x: number): void;
function ov(x: any) {}
ov(1);

const w = wrapOpen(() => {});
w(1);

function* prog() {
  const api = yield* Analytics;
  api.record(1);
  const { record } = yield* Analytics;
  record(2);
}

const f = getFn();
f(3);
async function later() {
  const g = await getFnAsync();
  g(4);
}
const { run } = getRec();
run();

function projectMaker(): (x: number) => void { return () => {}; }
const h = projectMaker();
h(5);

function param(cb: (x: number) => void, { run2 }: { run2: () => void }) {
  cb(6);
  run2();
}

class Holder {
  cb2: () => void = () => {};
  m() { this.cb2(); }
}

fnConst(7);

const t: { go(): void } = null as any;
t.go();
