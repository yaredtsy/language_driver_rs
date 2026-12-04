// Spike B fixture: the five cases of 07 §4, one interface each so the answers do not mix.
declare function memo<T>(f: T): T;

// case 1: a method of a class that `implements` the interface
interface W1 { write(x: number): void }
class JsonWriter implements W1 { write(x: number) { void x; } }
export function call1(w: W1) { w.write(1); }

// case 2: a property of an object literal with a type annotation
interface W2 { write(x: number): void }
export const w2: W2 = { write: (x) => { void x; } };
export function call2(w: W2) { w.write(2); }

// case 3: a property of an object literal passed where the interface is expected
interface W3 { write(x: number): void }
function use3(w: W3) { w.write(3); }
use3({ write(x) { void x; } });

// case 4: a shorthand property naming a wrapped function, in a type literal service (as `Analytics.of({ record, flush })`)
type S4 = { readonly record: (e: string) => boolean };
declare const S4: { of(s: S4): S4 };
const record = memo((e: string) => e.length > 0);
export const s4 = S4.of({ record });
export function call4(s: S4) { s.record("a"); }

// case 5: an object returned from a function whose return type is the interface
interface W5 { write(x: number): void }
export function make5(): W5 { return { write(x) { void x; } }; }
export function call5(w: W5) { w.write(5); }

// case 6 (extra): no implementation anywhere
interface W6 { write(x: number): void }
export function call6(w: W6) { w.write(6); }

// case 7 (extra): two implementations
interface W7 { write(x: number): void }
class A7 implements W7 { write(x: number) { void x; } }
const b7: W7 = { write(x) { void x; } };
export function call7(w: W7) { w.write(7); }
export { A7, b7 };
