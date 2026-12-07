// Row `member-wrapped` (D87 (1)): a wrapped member of a literal that no `const` holds is a def.
import { Analytics, fn } from "wrapkit";

declare function send(e: string): void;

export function make() {
  return Analytics.of({
    run: fn("run")(function* (e: string) {
      send(e);
    }),
  });
}
