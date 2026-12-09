// The sites `Sem::row_at` is asked about (S2 step 3). Each site's text is unique in this file: a test finds it by its text.
import * as L from "lib";
import { id, keep, a, b, Box, Tools, Comp, tag } from "lib";
import { id as same } from "lib";
import { ns } from "lib";
import { id as direct } from "lib/Tools";
import { memo } from "react";
import { gone } from "not-installed";

const f = () => 1;

// five spellings of one function
L.id(f);
id(f);
same(f);
ns.id(f);
direct(f);

// curried: the inner call, the outer call, and the first call kept in a name
keep("x")((n: string) => {});
const k = keep("y");
k(f);

// two exports declared with one type
a(1);
b(1);

// the same function through other writings of the callee
Tools["id"](f);
declare const key: string;
Tools[key](f);
(Tools.id)(f);
Tools.id!(f);
(Tools.id as typeof Tools.id)(f);

// a tagged template and a JSX element
tag`x`;
<Comp a={1} />;

// a react function that the user's and the shipped rows both describe
memo(f);

// not calls of a row
new Box();
gone(1);
function mine<T>(x: T): T {
  return x;
}
mine(1);
