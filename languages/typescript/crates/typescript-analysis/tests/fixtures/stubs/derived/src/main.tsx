// The derived classes (S2 step 4): spike A's table of `engine/14-wrapped.md`, wrappers declared here (so every base is a name of the project).
// Each site's text is unique in this file: a test finds it by its text.

// ---- class 1: the parameter's type and the return type are the same type parameter
declare function memo<T>(f: T): T;
declare function useCallback<T extends Function>(callback: T, deps: readonly unknown[]): T;
// ---- class 2: both callable, same parameter lists
declare function debounce<A extends unknown[]>(f: (...a: A) => void): (...a: A) => void;
declare function typed(f: (a: string) => number): (a: string) => Promise<number>;
declare const Effect: {
  // shaped like effect 4's `Effect.fn(name)(body)`: the second call is an interface with call signatures
  fn(name: string): FnBody;
  gen<R>(body: () => Generator<never, R, never>): Program<R>;
};
interface Program<R> { readonly value: R }
interface FnBody {
  <Args extends Array<any>, R>(body: (...args: Args) => Generator<never, R, never>): (...args: Args) => Program<R>;
}
// ---- class 3: anything else
declare function watch(f: () => void): () => void;
declare function watchEffect(f: () => void): () => void;
declare function lazy<T>(loader: () => Promise<{ default: T }>): T;
declare function create<S>(init: (set: (s: S) => void, get: () => S) => S): () => S;
declare function forwardRef<P, R>(render: (props: P, ref: R) => unknown): (props: P) => unknown;
declare function plain(f: Function): Function;
// ---- curried
declare function wrapWith(opts: { name: string }): <A extends unknown[], R>(f: (...a: A) => R) => (...a: A) => R;
// ---- overloaded: the call's own overload is the one read
declare function over(f: () => void): () => void;
declare function over(f: (a: string) => void): (a: string) => void;
declare function over<T>(f: T, flag: boolean): T;
// ---- shapes that are not a call of a function
declare function first<T>(f: T): T;
declare function Holder<T>(props: T): T;
declare function tagged<T>(strings: T): T;

const f = (x: number) => x;
const g = () => {};

memo(f);
useCallback(f, []);
over(g, true);
over(g);
debounce((a: string, b: number) => { void a; void b; });
typed((a) => a.length);
wrapWith({ name: "c" })((a: string, n: number) => a.length + n);
Effect.fn("x")(function* (a: string) { void a; return 1; });
Effect.gen(function* () { return 2; });
watch(() => {});
watchEffect(() => {});
lazy(async () => ({ default: 1 }));
create((set, get) => { void set; return get(); });
forwardRef((props: { n: number }, ref: HTMLElement) => { void ref; return props.n; });
plain(f);

// a project's own wrapper
function mine<T>(x: T): T {
  return x;
}
mine(f);

// a JSX element and a tagged template of class-1 declarations: no class
<Holder a={1} />;
tagged`x`;

// a `new`
declare class Maker { constructor(f: () => void); }
new Maker(g);
