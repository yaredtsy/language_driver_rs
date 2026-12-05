// Row `wrapped-nested`: a wrapped def inside a wrapped def inside a declared function; names open a scope (D79).
import { fn, wrap } from "wrapkit";

declare function a(): void;
declare function b(): void;
declare function c(): void;

export function outer() {
  const make = fn("make")(function* () {
    a();
    const send = wrap(() => {
      b();
      function helper() {
        c();
      }
      helper();
    });
  });
}
