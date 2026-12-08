// Row `wrapped-jsx`: `Fwd` is a def, drawn `[Passed]` in `Page`; `<Fwd />` stays the external `forwardRef()`, a library-made function (as before W1).
import { forwardRef } from "wrapkit";

declare function measure(): number;

export function Page() {
  const Fwd = forwardRef((props: { n: number }, ref: unknown) => {
    measure();
    return <div />;
  });
  return <Fwd n={1} />;
}
