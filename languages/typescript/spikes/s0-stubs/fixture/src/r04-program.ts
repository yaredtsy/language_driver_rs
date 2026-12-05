// EXPECT
//   1 | lib | Tools.d.ts | program | 0 | 3 | F1 N0 O0 H1 C0 M0 Y0 P0 | lib Tools.program,lib ns.program,lib program,lib/Tools program | lib Tools.program,lib ns.program,lib program,lib/Tools program
import { program } from "lib";

export const p = program(function* () {
  return 1;
});
// base (1c): `program` -> `lib/Tools program`
