// Spike 5b (sitting 2c): where does a read of a key end? EXPECTATIONS, written before the first run.
//
// Binds outside tests (7): Key x2 (both reach an object literal: direct `Key.of({…})`, and `make` given by name, through
//   `gen(function* () { return Key.of({…}) })`), KeyM x2 (literals), KeyN x1 (NOT FOLLOWED: a call of a project function, kind
//   CallExpression), KeyO x1 (in r14-other-bind.ts, a literal), KeyMk x1 (the `make` option, a literal).
//   By how far: 6 literal, 1 not followed (CallExpression).
// Members printed (16): Key bind 1 and Key bind 2 each: helper `name of a def`; num `name of a non-def` (VariableDeclaration, init
//   NumericLiteral); arrowIn `arrow in place`; wrapped `wrapped function in place`; meth `method`; ...base `other` (SpreadAssignment).
//   KeyM: `a` = `arrow in place` in the first bind, `name of a def` in the second. KeyO: helper `name of a def`. KeyMk: helper `name of a def`.
//   `def by D21 or D76`: none.
// Key-read sites (11) and where each ends:
//   k.helper()  name of a def        k.num()      name of a non-def     k.arrowIn()  arrow in place
//   k.wrapped() wrapped function in place         k.meth()    method
//   k.spread1() no such member (the spread is not expanded)            k.missing()  no such member
//   m.a()       mixed (arrow in place / name of a def)
//   o.helper()  no bind in the own file          n.helper()   bind value not followed
//   mk.helper() name of a def
// Totals: ends at a def (`name of a def` + `method`) = 3 (k.helper, k.meth, mk.helper); a non-def or a function in place: 3 (num, arrowIn,
//   wrapped); no such member 2; mixed 1; no bind in the own file 1; bind value not followed 1.
import { mkSvc, mkSvcMake, gen, fn } from "lib/Svc";
import * as Layer from "lib/Layer";
import { KeyO } from "./r14-keyo";

interface Api { helper(): void; num: number; arrowIn(): void; wrapped(): void; meth(): void; spread1(): void; missing(): void }
class Key extends mkSvc<Api>("Key") {}
const helper = () => {};
const num = 5;
const base = { spread1: () => {} };

Layer.succeed(
  Key,
  Key.of({
    helper,
    num,
    arrowIn: () => {},
    wrapped: fn("w")(function* () {}),
    meth() {},
    ...base,
  } as any),
);
const make = gen(function* () {
  return Key.of({
    helper,
    num,
    arrowIn: () => {},
    wrapped: fn("w")(function* () {}),
    meth() {},
    ...base,
  } as any);
});
Layer.effect(Key, make);

interface ApiM { a(): void }
class KeyM extends mkSvc<ApiM>("M") {}
const a = () => {};
Layer.succeed(KeyM, KeyM.of({ a: () => {} }));
Layer.succeed(KeyM, KeyM.of({ a }));

class KeyN extends mkSvc<ApiO>("N") {}
function makeIt(): ApiO { return { helper() {} }; }
Layer.succeed(KeyN, makeIt());

class KeyMk extends mkSvcMake<ApiO>()("Mk", { make: gen(function* () { return { helper }; }) }) {}

function* prog() {
  const k = yield* Key;
  k.helper();
  k.num();
  k.arrowIn();
  k.wrapped();
  k.meth();
  k.spread1();
  k.missing();
  const m = yield* KeyM;
  m.a();
  const o = yield* KeyO;
  o.helper();
  const n = yield* KeyN;
  n.helper();
  const mk = yield* KeyMk;
  mk.helper();
}
