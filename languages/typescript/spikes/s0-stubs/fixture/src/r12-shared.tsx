// EXPECT: one signature declaration (Comp's call signature), two exports. Summary line (row and row-by-name are unions):
//   2 | lib | Shared.d.ts | Comp | 0 | 3 | F0 N0 O0 H0 C0 M0 Y0 P0 | lib A,lib B | lib A,lib B
// per site: `<A a={1} />` row `lib A,lib B`, row-by-name `lib A`; `<B b={1} />` row `lib A,lib B`, row-by-name `lib B`.
import { A, B } from "lib";

<A a={1} />;
<B b={1} />;
// base (1c): `<A/>` -> `?lib:Shared.d.ts A`, `<B/>` -> `?lib:Shared.d.ts B` (no known specifier resolves to Shared.d.ts)
// 1c totals expected on the fixture: base ? = 3 sites (hid, A, B); held = 2 sites (k(f) class 2, destructured id(f) class 1)
