// Row `wrapped-jsx-row`: `memo` has a row in `stubs/wrapkit.toml`; `<Row />` reaches the def `Row`.
import { memo } from "wrapkit";

declare function a(): void;

export const Row = memo((props: { n: number }) => { a(); return <div />; });

export function List() { return <Row n={1} />; }
