// EXPECT
//   1 | lib | index.d.ts | Svc.of | 0 | 3 | F0 N0 O0 H0 C0 M0 Y0 P0 | lib Svc.of | lib Svc.of
//   1 | lib | index.d.ts | Box.put | 0 | 3 | F0 N0 O0 H0 C0 M0 Y0 P0 | lib Box.put | lib Box.put
//   and one `no-declaration` (new Box(): a class with no written constructor has no signature declaration)
import { svc, Box } from "lib";

svc.of(1);
new Box().put(2);
// base (1c): `svc.of` -> `lib Svc.of`; `new Box().put` -> `lib Box.put`
