import { of, run, use, wrap } from "wrapkit";

declare function a(): void;
declare const x: number;
declare const c: boolean;
declare const d: object;

// a wrapped member of a literal that no `const` holds (D87 (1))
export function wrappedMember() {
  return of({
    run: wrap(function* () {
      a();
    }),
  });
}

// an arrow of a returned literal (D87 (2))
export function returnedArrow() {
  return {
    load: () => {
      a();
    },
  };
}

// the body of an arrow without braces
export const conciseSet = (set: unknown) => ({
  inc: () => {
    a();
  },
});

// through `as`, `satisfies` and parentheses
export function throughAs() {
  return {
    viaAs: () => {
      a();
    },
  } as const;
}
export function throughSatisfies() {
  return {
    viaSat: () => {
      a();
    },
  } satisfies object;
}
export function throughParens() {
  return {
    viaParen: () => {
      a();
    },
  };
}

// a nested literal
export function nestedLiteral() {
  return {
    nested: {
      deep: () => {
        a();
      },
    },
  };
}

// a body that does nothing: a scope and no def
export function nothingDone() {
  return { get: () => x };
}

// the same with a marker: a def (D78)
export function markedNothing() {
  return {
    /**
     * The getter.
     * ID: member-marked
     */
    get: () => x,
  };
}

// not given back: an argument, an argument of a returned call, an array element, a branch
export function argumentLiteral() {
  run({
    onDone: () => {
      a();
    },
  });
  return use({
    fn: () => {
      a();
    },
  });
}
export function arrayElement() {
  return [{ run: () => a() }];
}
export function branch() {
  return c ? { f: () => a() } : d;
}

// a def inside a new def is named under it
export function localsInside() {
  return {
    load: () => {
      function h() {}
      h();
    },
  };
}

// one key twice in one function
export function sameKeyTwice() {
  if (c) return { dup: () => { a(); } };
  return { dup: () => { a(); } };
}

// a new def written before an existing def of the same qualname
export function twin() {
  if (c) return { dup: () => { a(); } };
  return {
    dup() {
      a();
    },
  };
}

// under an unnamed function at the top of a file: the bare key
use(() => {
  return {
    topKey: () => {
      a();
    },
  };
});
