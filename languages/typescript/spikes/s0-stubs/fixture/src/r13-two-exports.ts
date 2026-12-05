// 1c case 1: two exports declared with one type; the project calls only `a`.
// EXPECT (pairs `lib a`, `lib b`; counts climb / signatures / name):
//   lib a: 0 / 1 / 1      lib b: 0 / 1 / 0      (the site `a(1)` is matched by both pairs under "signatures", by `a` alone under "name")
// base: `a(1)` -> `lib a`          sig: `lib:index.d.ts:11`
import { a } from "lib";

a(1);
