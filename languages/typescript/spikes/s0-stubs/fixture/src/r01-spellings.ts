// EXPECT (written before the first run), summary lines are: sites | package | file | name | depth | class | flags | row | row-by-name (written 2026-12-05, before the first run of the second route)
//   1 | lib | Hidden.d.ts | hid | 0 | 1 | F0 N1 O0 H0 C0 M0 Y0 P0 | lib hid | lib hid
//   5 | lib | Tools.d.ts | id | 0 | 1 | F0 N5 O0 H0 C0 M0 Y0 P0 | lib Tools.id,lib id,lib ns.id,lib/Tools id | lib Tools.id,lib id,lib ns.id,lib/Tools id
// five spellings (namespace import, named, renamed, namespace re-export, deep module) of one declaration, one line.
import * as L from "lib";
import { id, hid } from "lib";
import { id as same } from "lib";
import { ns } from "lib";
import { id as direct } from "lib/Tools";

const f = () => 1;
L.id(f);
id(f);
same(f);
ns.id(f);
direct(f);
hid(f);
// base (1c): `L.id(f)`, `id(f)`, `same(f)`, `ns.id(f)`, `direct(f)` -> `lib/Tools id`; `hid(f)` -> `?lib:Hidden.d.ts hid` (no known specifier resolves to Hidden.d.ts)
