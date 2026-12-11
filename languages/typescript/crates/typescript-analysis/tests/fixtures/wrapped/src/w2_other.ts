// Row `wrapped-call-other`: class 3, no row; `p(1)` stays as before W2.
import { program } from "wrapkit";

declare function a(): void;

export const p = program(function () { a(); });

export function callOther() { p(1); }
