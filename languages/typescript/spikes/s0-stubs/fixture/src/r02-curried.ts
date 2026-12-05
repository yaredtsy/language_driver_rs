// EXPECT
//   1 | lib | Tools.d.ts | keep | 0 | 3 | F0 N0 O0 H0 C1 M0 Y0 P0
//   1 | lib | Tools.d.ts | keep | 1 | 2 | F1 N0 O0 H1 C0 M0 Y0 P0
import { keep } from "lib";

export const g = keep("x")((a: string) => {});
