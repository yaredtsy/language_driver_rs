// Row `wrapped-call`: a call of a wrapped name stays what it was before W1 (W2 decides it, 09 §2.3).
import { fn } from "wrapkit";

declare function send(e: string): void;

export const record = fn("record")(function* (e: string) {
  send(e);
});

export function caller() {
  record("x");
}
