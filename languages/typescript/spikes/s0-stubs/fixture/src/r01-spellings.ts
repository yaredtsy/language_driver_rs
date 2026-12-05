// EXPECT (written before the first run), summary lines are: sites | package | file | name | depth | class | flags
//   5 | lib | Tools.d.ts | id | 0 | 1 | F0 N5 O0 H0 C0 M0 Y0 P0
// five spellings (namespace import, named, renamed, namespace re-export, deep module) of one declaration, one line.
import * as L from "lib";
import { id } from "lib";
import { id as same } from "lib";
import { ns } from "lib";
import { id as direct } from "lib/Tools";

const f = () => 1;
L.id(f);
id(f);
same(f);
ns.id(f);
direct(f);
