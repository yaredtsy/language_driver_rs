// 1c cases 2, 3, 7: a re-export under another name, a function taken out of an object, an element access.
// EXPECT pairs `lib/Tools id` and `lib same2` (one declaration, the function `id` of Tools.d.ts). Counts climb / signatures / name,
// for the whole fixture (r01 has 5 sites of `id`, all by a name; this file adds three):
//   lib/Tools id: 8 / 8 / 7      lib same2: 8 / 8 / 7
//   by the name the 7 are r01's five, `same2(f)`, and `Tools["id"](f)` IF the checker gives the symbol of a string literal in an
//   element access (my guess: it does; if it gives none the name count is 6 and the base of that site is `-`).
//   `id(f)` after `const { id } = Tools` is NOT matched by the name: held (name is a project variable), class 1 by the signature.
// base: `same2(f)` -> `lib/Tools id`; `id(f)` (the destructured one) -> `.`; `Tools["id"](f)` -> `lib/Tools id` (or `-`)
// sig: all three `lib:Tools.d.ts:1`
import { Tools, same2 } from "lib";

const f = () => 1;
same2(f);
const { id } = Tools;
id(f);
Tools["id"](f);
