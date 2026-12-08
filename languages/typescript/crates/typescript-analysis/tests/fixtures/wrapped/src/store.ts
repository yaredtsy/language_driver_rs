// Row `wrapped` (D76): a function written inside the call a name holds is a def, handed over where it is written.
import { fn } from "wrapkit";

declare function send(e: string): void;
declare function hash(s: string): string;

export function setup() {
  const record = fn("record")(function* (e: string) {
    send(hash(e));
  });
}
