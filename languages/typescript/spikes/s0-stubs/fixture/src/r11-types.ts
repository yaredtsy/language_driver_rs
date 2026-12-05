// EXPECT: nothing (no call of a library function). The expressions Tag and program are what `resolve` asks about.
import type { Key } from "lib";
import type { Program } from "lib/Tools";

interface Sub extends Key {
  more: 1;
}
export const Tag: Sub = { key: "k", more: 1 };
export const program: Program<number> = { value: 1 };
