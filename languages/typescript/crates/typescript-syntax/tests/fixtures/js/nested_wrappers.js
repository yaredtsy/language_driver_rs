// W1c step 2 (D88), the cases JavaScript can write.

import { create, forwardRef, inner, memo, mw, of, wrap, other } from "./lib";

const s = create()(
  mw(
    inner((set) => ({
      inc: () => {
        run();
      },
    })),
  ),
);

const C = memo(
  forwardRef((p, r) => {
    run();
  }),
);

const w = wrap(() => {
  run();
}, other(() => run()));

const a2 = wrap(x, inner(() => run()));

const q = mw(inner(() => 1));

function make() {
  return of({
    run: mw(
      inner(function* () {
        run();
      }),
    ),
  });
}
