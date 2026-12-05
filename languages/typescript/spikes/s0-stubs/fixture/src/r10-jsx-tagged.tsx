// EXPECT
//   1 | lib | Tools.d.ts | Comp | 0 | 3 | F0 N0 O0 H0 C0 M0 Y0 P0
//   1 | lib | Tools.d.ts | tag | 0 | 3 | F0 N0 O0 H0 C0 M0 Y0 P0
import { Comp, tag } from "lib";

<Comp a={1} />;
tag`x${1}`;
