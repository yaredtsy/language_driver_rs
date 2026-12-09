// What the program holds of the libraries: `lib` (and through it `Tools`, `Hidden`, `Shared`) and `react`. `lib/Unused` is on disk and nothing imports it.
import { id, over } from "lib";
import { useCallback } from "react";

export const used = [id, over, useCallback];
