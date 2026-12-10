import { fn } from "wrapkit";

declare function send(e: string): void;

export const record = fn("record")(function* (e: string) { send(e); });

export function main() {
  const o = { record };
  o.record("x");
  record("y");
}
