import { fn, id } from "wrapkit";

declare function send(e: string): void;

export const record = fn("record")(function* (e: string) { send(e); return 1; });

export function main() {
  const o = { record };
  o.record("x");
  record("y");
}

declare function save(): void;

export class Panel {
  load = id(() => { save(); });
  run() {
    const f = this.load;
    f();
    this.load();
  }
}
