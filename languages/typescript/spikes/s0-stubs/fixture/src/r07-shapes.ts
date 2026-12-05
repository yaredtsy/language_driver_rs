// EXPECT
//   1 | lib | Dflt.d.ts | default | 0 | 1 | F0 N0 O0 H0 C0 M0 Y0 P0 | lib/Dflt default | lib/Dflt default
//   2 | react | index.d.ts | React.useCallback | 0 | 1 | F2 N0 O0 H0 C0 M0 Y0 P0 | react useCallback | react useCallback
import dflt from "lib/Dflt";
import React, { useCallback } from "react";

dflt(1);
React.useCallback(() => {}, []);
useCallback(() => {}, []);
// base (1c): `dflt` -> `lib/Dflt default`; `React.useCallback` and `useCallback` -> `react useCallback`
