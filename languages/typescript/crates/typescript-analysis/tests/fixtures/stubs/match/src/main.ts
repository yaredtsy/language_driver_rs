// What the program holds of the libraries: `lib` (and through it `Tools`, `Hidden`, `Shared`) and `react`. `lib/Unused` is on disk and nothing imports it.
import { id, over } from "lib";
import { useCallback } from "react";

export const used = [id, over, useCallback];

// Calls whose callee a bundled-library row or a value's member row must name (S2 step 2).
import { toolbox } from "lib";

export const calls = [
  JSON.stringify({}),
  console.log("x"),
  Promise.resolve(1),
  Promise.resolve(1).then((x) => x),
  toolbox.run(),
];
