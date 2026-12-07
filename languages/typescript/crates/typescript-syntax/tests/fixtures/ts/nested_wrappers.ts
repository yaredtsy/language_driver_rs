// W1c step 2 (D88): a wrapper inside a wrapper names its function too. `create`, `mw`, ... are bound at the top of the file, so filter (b) holds.

import { create, forwardRef, inner, memo, mw, of, wrap, other } from "./lib";

declare function run(...args: unknown[]): unknown;
declare const x: unknown;
interface S {
  inc(): void;
}

// three levels: a call of a call's result takes a wrapper that takes a wrapper
const s = create<S>()(
  mw(
    inner((set: unknown) => ({
      inc: () => {
        run();
      },
    })),
  ),
);

// two levels
const C = memo(
  forwardRef((p: unknown, r: unknown) => {
    run();
  }),
);

// an existing def inside the function is renamed under the holder
const L = mw(
  inner(() => {
    function h() {}
    run();
  }),
);

// today's reading wins: the direct function is the carrier, the other call carries nothing the direct reading counts
const w = wrap(() => {
  run();
}, other(() => run()));

// not argument 0 of its call
const a2 = wrap(x, inner(() => run()));

// two carriers
const a3 = wrap(
  inner(() => run()),
  inner(() => run()),
);

// an inner callee not bound at the top of the file
function f(local: any) {
  const a4 = wrap(local(() => run()));
}

// under parentheses, under `as`
const a5 = wrap((inner(() => run())));
const a6 = wrap(inner(() => run()) as any);

// nothing done: a scope, no def
const q = mw(inner(() => 1));

/** ID: marked */
const qm = mw(inner(() => 1));

// a class property
class C2 {
  handle = mw(
    inner(() => {
      run();
    }),
  );
}

// a member of a returned literal (D87 (1))
function make() {
  return of({
    run: mw(
      inner(function* () {
        run();
      }),
    ),
  });
}
