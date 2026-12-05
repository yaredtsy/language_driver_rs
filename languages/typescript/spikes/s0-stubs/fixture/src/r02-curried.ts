// EXPECT (the last column is row-by-name; `.` = the callee is a project value)
//   2 | lib | Tools.d.ts | keep | 0 | 3 | F0 N0 O0 H1 C1 M0 Y0 P0 | lib Tools.keep,lib keep,lib ns.keep,lib/Tools keep | lib Tools.keep,lib keep,lib ns.keep,lib/Tools keep
//   2 | lib | Tools.d.ts | keep | 1 | 2 | F1 N1 O0 H1 C0 M0 Y0 P0 | lib Tools.keep(),lib keep(),lib ns.keep(),lib/Tools keep() | .,lib Tools.keep(),lib keep(),lib ns.keep(),lib/Tools keep()
// the site `k(f)` has row `-` (its signature is the inner function type, not indexed) and row-by-name `.` (k is a project value).
import { keep } from "lib";

export const g = keep("x")((a: string) => {});

const f = (a: string) => {};
const k = keep("x");
k(f);
