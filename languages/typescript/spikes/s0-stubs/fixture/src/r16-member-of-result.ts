// 1c case 6: a member of what a library call returned.
// EXPECT pairs `lib Made.run` and `lib make`: climb / signatures / name = 1 / 1 / 1 each, with 0 `()`.
// base: `make()` -> `lib make`; `make().run()` -> `lib Made.run`        sig: lib:index.d.ts:19 and lib:index.d.ts:18
import { make } from "lib";

make().run();
