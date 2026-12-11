// Row `wrapped-call-kept`: class 2, curried `keep("n")(body)`; `k("x")` reaches the def `k`.
import { keep } from "wrapkit";

declare function a(): void;

export const k = keep("n")(function (x: string) { a(); });

export function callKept() { k("x"); }
