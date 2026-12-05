// EXPECT
//   1 | lib | Tools.d.ts | Comp | 0 | 3 | F0 N0 O0 H0 C0 M0 Y0 P0 | lib Comp,lib Tools.Comp,lib ns.Comp,lib/Tools Comp | lib Comp,lib Tools.Comp,lib ns.Comp,lib/Tools Comp
//   1 | lib | Tools.d.ts | tag | 0 | 3 | F0 N0 O0 H0 C0 M0 Y0 P0 | lib Tools.tag,lib ns.tag,lib tag,lib/Tools tag | lib Tools.tag,lib ns.tag,lib tag,lib/Tools tag
import { Comp, tag } from "lib";

<Comp a={1} />;
tag`x${1}`;
// base (1c): `Comp` -> `lib/Tools Comp`; `tag` -> `lib/Tools tag`
