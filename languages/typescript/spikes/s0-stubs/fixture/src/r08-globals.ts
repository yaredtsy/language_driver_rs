// EXPECT
//   1 | typescript:lib | lib.es5.d.ts | JSON.stringify | 0 | 3 | F0 N1 O0 H0 C0 M0 Y0 P0 | typescript:lib JSON.stringify | typescript:lib JSON.stringify
//   1 | typescript:lib | lib.es5.d.ts | Array.map | 0 | 3 | F1 N0 O0 H0 C0 M0 Y0 P0 | typescript:lib Array.map | typescript:lib Array.map
const o = { a: 1 };
JSON.stringify(o);
[1, 2].map((x) => x);
// base (1c): `typescript:lib JSON.stringify`, `typescript:lib Array.map`
