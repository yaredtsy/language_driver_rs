// Row `wrapped-by-name`: a name that holds a wrapped def hands it over (09 §2.2).
import { Analytics, fn, register, wrap } from "wrapkit";

declare function send(): void;
declare function flush(): void;

export function make() {
  const record = fn("record")(function* () {
    send();
  });
  const flushAll = wrap(() => {
    flush();
  });
  register(record);
  Analytics.of({ record, flush: flushAll });
  return record;
}
