// Row `wrapped-call-row-off`: class 1 by its types, a written row says `same` returns something else (`flow = []`); `s()` stays as before W2.
import { same } from "wrapkit";

declare function a(): void;

export const s = same(() => { a(); });

export function callRowOff() { s(); }
