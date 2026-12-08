// Row `wrapped-class-property`: a class property holding a wrapping call is a Method (D76) that nothing hands over, as an arrow field (D81).
import { wrap } from "wrapkit";

declare function save(): void;

export class Panel {
  handle = wrap(() => {
    save();
  });
}

export function build() {
  return new Panel();
}
