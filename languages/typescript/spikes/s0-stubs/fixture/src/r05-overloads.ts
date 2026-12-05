// EXPECT: one line, both overloads' sites in it, the class column names both classes
//   3 | lib | Tools.d.ts | over | 0 | 1/3 | F0 N1 O0 H0 C0 M0 Y0 P0
import { over } from "lib";

const f2 = () => 1;
over("s");
over(1);
over(f2, true);
