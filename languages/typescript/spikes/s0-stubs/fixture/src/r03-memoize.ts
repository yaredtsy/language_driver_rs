// EXPECT
//   1 | lib | Tools.d.ts | memoize | 0 | R | F1 N0 O0 H1 C0 M0 Y0 P0
import { memoize } from "lib";

export const m = memoize(() => 1, []);
