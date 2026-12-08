// Row `member-argument` (D87): an arrow in a literal that is an argument is not a def; its calls are the enclosing def's.
import { Analytics, register } from "wrapkit";

declare function a(): void;
declare function b(): void;

export function make() {
  register({
    onDone: () => {
      a();
    },
  });
  return Analytics.of({
    load: () => {
      b();
    },
  });
}
