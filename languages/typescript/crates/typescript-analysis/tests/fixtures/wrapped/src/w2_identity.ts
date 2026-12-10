// Row `wrapped-call-identity`: class 1, `id<T>(f: T): T`; `f()` reaches the def `f`.
import { id } from "wrapkit";

declare function a(): void;

export const f = id(() => { a(); });

export function callIdentity() { f(); }
