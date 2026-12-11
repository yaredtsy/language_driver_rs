// Row `wrapped-call-nested`: a wrapper inside a wrapper (D88); every wrapper is asked, so `C()` reaches the def and `D(2)` does not.
import { id, memo, program } from "wrapkit";

declare function a(): void;
declare function b(): void;

export const C = memo(id((p: { n: number }) => { a(); }));
export const D = memo(program(function () { b(); }));

export function callNested() {
  C({ n: 1 });
  D(2);
}
