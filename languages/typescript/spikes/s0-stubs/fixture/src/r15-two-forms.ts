// 1c case 5: a function with two forms, both called in place (index.d.ts lines 15 and 16 are the two call signatures).
// EXPECT pairs `lib two`, `lib two()`: climb / signatures / name = 2 / 2 / 2 for each.
// base: `two("n")` -> `lib two`, `two("n")(() => {})` -> `lib two()`, `two(() => {})` -> `lib two`, `two(() => {})(1)` -> `lib two()`
// sig (each site's own resolved signature): `two("n")` lib:index.d.ts:15, `two(() => {})` lib:index.d.ts:16,
//   the outer call of the first lib:index.d.ts:15, the outer call of the second lib:index.d.ts:16
// forms table: name `lib two`: `()`=0: 2 sites, two sig lines (:15 x1, :16 x1); `()`=1: 2 sites, two sig lines (:15 x1, :16 x1). A name with forms.
import { two } from "lib";

two("n")(() => {});
two(() => {})(1);
