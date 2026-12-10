// Row `wrapped-call-row`: class 3 by its types, a written row (`stubs/wrapkit.toml`) says `cache` returns its argument; `c()` reaches the def `c`.
import { cache } from "wrapkit";

declare function a(): void;

export const c = cache(() => { a(); });

export function callRow() { c(); }
