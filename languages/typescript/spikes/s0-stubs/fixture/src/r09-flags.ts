// EXPECT
//   6 | lib | Tools.d.ts | tap | 0 | 1 | F0 N1 O1 H2 C0 M1 Y2 P1 | lib Tools.tap,lib ns.tap,lib tap,lib/Tools tap | lib Tools.tap,lib ns.tap,lib tap,lib/Tools tap
//   1 | lib | Tools.d.ts | lazy | 0 | 3 | F0 N0 O0 H0 C1 M0 Y0 P0 | lib Tools.lazy,lib lazy,lib ns.lazy,lib/Tools lazy | lib Tools.lazy,lib lazy,lib ns.lazy,lib/Tools lazy
//   1 | lib | Tools.d.ts | lazy | 1 | 3 | F0 N0 O0 H0 C0 M0 Y0 P0 | lib Tools.lazy(),lib lazy(),lib ns.lazy(),lib/Tools lazy() | lib Tools.lazy(),lib lazy(),lib ns.lazy(),lib/Tools lazy()
//   1 | lib | Tools.d.ts | sink | 0 | 3 | F0 N0 O0 H0 C0 M0 Y0 P0 | lib Tools.sink,lib ns.sink,lib sink,lib/Tools sink | lib Tools.sink,lib ns.sink,lib sink,lib/Tools sink
//   1 | typescript:lib | lib.es5.d.ts | Number.toFixed | 0 | 3 | F0 N0 O0 H0 C0 M0 Y0 P0 | typescript:lib Number.toFixed | typescript:lib Number.toFixed
import { tap, lazy, sink } from "lib";

class K {}
export const o = tap({ a: 1 });
export async function main() {
  const a = await tap(1);
  lazy(1)();
  tap(K);
  tap(2).toFixed();
  sink(tap(3));
  return a;
}
export function* g2() {
  yield* tap([1]);
}
// base (1c): the six `tap` -> `lib/Tools tap`; `lazy(1)` -> `lib/Tools lazy`, `lazy(1)()` -> `lib/Tools lazy()`; `sink` -> `lib/Tools sink`; `typescript:lib Number.toFixed`
