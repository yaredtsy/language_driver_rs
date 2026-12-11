// Row `wrapped-call-member`: a wrapped property of a `const` literal (D21); `api.load()` reaches the def.
import { id } from "wrapkit";

declare function a(): void;

export const api = { load: id(() => { a(); }) };

export function callMember() { api.load(); }
