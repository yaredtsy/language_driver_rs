import { create, inner, mw } from "storekit";

declare function save(n: number): void;

interface Count {
  n: number;
  inc: () => void;
}

export const useCount = create<Count>()(mw(inner((set) => ({ n: 0, inc: () => { save(1); } }))));

export function Panel() { const inc = useCount((s) => s.inc); inc(); }
