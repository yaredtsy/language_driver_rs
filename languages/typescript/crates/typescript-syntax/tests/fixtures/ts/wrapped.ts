// W1 (D76-D80): a function written inside the call that a name holds. One case per row of
// docs/03-typescript/13-wrapped-functions/08-w1-the-outline.md §5. `wrap`, `ns`, ... are bound at the top of the file, so filter (b) holds.

import { wrap, wrapWith, create, ns, match, each, useCallback, useStore } from "./lib";

declare function run(...args: unknown[]): unknown;
declare const dep: unknown;
declare const item: unknown;
declare const items: unknown[];

// the plain shapes: a call, a method call on a call, a call of a call
const a = wrap(() => {
  run();
});
const b = ns.fn("b")(function* () {
  yield* run();
});
const c = ns
  .gen(function* () {
    run();
  })
  .pipe(ns.tag("c"));
// something after the function
const d = wrap(() => {
  run();
}, [dep]);
// the wrapper text drops argument lists and type arguments
const withOptions = wrapWith({ retries: 2 })(() => {
  run();
});
const withTypes = create<number>()(() => {
  run();
});
// an anonymous function expression counts as the function
const expression = wrap(function () {
  run();
});
// a nested function counts for (c)
const deferred = wrap(() => () => run());
// two holders in one statement: the range is the declarator
const m1 = wrap(() => {
    run();
  }),
  m2 = wrap(() => {
    run();
  });

// nested wrappers, and a wrapper inside a declared function
const x = wrap(() => {
  const e = wrap(() => {
    run();
  });
});
function outer() {
  const f = wrap(() => {
    run();
  });
}

// what is inside a wrapped function is named under it (D79)
const y = wrap(() => {
  run();
  function inner() {}
  const arrow = () => {};
});

// (c) fails: no call, new, JSX, template, await or yield. No def `pick`, but its holder still opens a scope
function Panel() {
  const pick = useCallback(() => {
    const fmt = (x: number) => x;
    return fmt;
  }, []);
}
// the same with a marker: a def without (c) (D78)
function Marked() {
  /**
   * The picker.
   * ID: pick-1
   */
  const pick = useCallback(() => {
    const fmt = (x: number) => x;
    return fmt;
  }, []);
}
// a marker and nothing in the body
/**
 * ID: sel-1
 */
const sel = useCallback(() => item, [item]);
// a marker above an ordinary wrapped holder
/**
 * ID: wrapped-1
 */
const marked = wrap(() => {
  run();
});
// (c) fails, no marker: a scope and no def
const quiet = useStore((s: { tasks: unknown }) => s.tasks);
const nothing = wrap(() => 1);

// D21's arrow opens a scope (D80)
const api = {
  load: () => {
    function h() {}
  },
};
// a wrapped function as a property of a `const` literal
const api2 = {
  load: wrap(() => {
    run();
  }),
};
const tree = {
  tasks: {
    update: wrap(() => {
      run();
    }),
  },
};
// a class property
class C {
  handle = wrap(() => {
    run();
  });
  quiet = useStore(() => 1);
}

// a named function expression is a def by its own name: `named`, and no `g`
const g = wrap(function named() {
  run();
});

// no shape: two functions, the function is not first, await, yield, parentheses, `as`, `satisfies`, a property read
const h = match(
  () => run(1),
  () => run(2),
);
const i = each(items, (x) => run(x));
async function* awaiting() {
  const j = await wrap(async () => {
    run();
  });
  const k = yield* wrap(() => {
    run();
  });
}
const z = wrap(() => {
  run();
}).length;
const l = (wrap(() => {
  run();
}));
const l2 = wrap(() => {
  run();
}) as unknown;
const l3 = wrap(() => {
  run();
}) satisfies unknown;

// no shape: the callee is not bound at the top of the file (a local, a global)
function locals(rows: number[]) {
  const m = rows.filter((r) => run(r));
}
const n = setTimeout(() => run(), 1);

// no shape: not a `const` with a plain name
let p = wrap(() => {
  run();
});
var q = wrap(() => {
  run();
});
const { r } = wrap(() => {
  run();
});
// no shape: the function is an argument of an argument
const s = a.pipe(ns.map((x: number) => run(x)));
