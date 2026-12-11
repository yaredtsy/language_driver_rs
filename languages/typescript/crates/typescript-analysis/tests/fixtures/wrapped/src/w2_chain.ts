// Row `wrapped-call-chain`: the names hold what no wrapper returned (`.bind(null)`, `("o")`); both calls stay as before W2.
import { id } from "wrapkit";

declare function a(): void;
declare function b(): void;

export const bound = id(() => { a(); }).bind(null);
export const curried = id((s: string) => () => { b(); })("o");

export function callChain() {
  bound();
  curried();
}
