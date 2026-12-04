// Spike A fixture: one line per row of docs/03-typescript/13-wrapped-functions/07 §3, wrappers declared here.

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
  <Args extends Array<any>, R, A>(body: (...args: Args) => Generator<never, R, never>, pipe: (p: Program<R>) => A): (...args: Args) => A;
}
// ---- class 3: anything else
declare function watch(f: () => void): () => void;
declare function watchEffect(f: () => void): () => void;
declare function lazy<T>(loader: () => Promise<{ default: T }>): T;
declare function create<S>(init: (set: (s: S) => void, get: () => S) => S): () => S;
declare function forwardRef<P, R>(render: (props: P, ref: R) => unknown): (props: P) => unknown;

// ---- curried and chained shapes
declare function wrapWith(opts: { name: string }): <A extends unknown[], R>(f: (...a: A) => R) => (...a: A) => R;
declare function chain<A extends unknown[], R>(f: (...a: A) => R): { pipe(...ops: unknown[]): (...a: A) => R };

// ---- overloaded wrapper: which overload does the call choose?
declare function over(f: () => void): () => void;
declare function over(f: (a: string) => void): (a: string) => void;
declare function over<T>(f: T, flag: boolean): T;

// ---- the memo question: identity type through a named function expression, an arrow, and a control that is not identity
declare function plain(f: Function): Function;
declare function plainCallable(f: (a: number) => number): (a: number) => number;

export const memoNamed = memo(function MemoNamed(a: number) { return a + 1; });
export const memoArrow = memo((a: number) => a + 1);
export const useCb = useCallback((x: number) => x * 2, []);
export const deb = debounce((a: string, b: number) => { void a; void b; });
export const typedFn = typed((a) => a.length);
export const effFn = Effect.fn("x")(function* (a: string) { void a; return 1; });
export const effFnPipe = Effect.fn("y")(function* (a: string) { void a; return 1; }, (p) => p.value);
export const effGen = Effect.gen(function* () { return 2; });
export const watcher = watch(() => {});
export const stop = watchEffect(() => {});
export const Page = lazy(() => import("./lazy-target.ts"));
export const useStore = create((set, get) => { void set; return get(); });
export const Fwd = forwardRef((props: { n: number }, ref: HTMLElement) => { void ref; return props.n; });
export const curried = wrapWith({ name: "c" })((a: string, n: number) => a.length + n);
export const chained = chain((a: string) => a.length).pipe(1, 2);
export const over1 = over(() => {});
export const over2 = over((a: string) => { void a; });
export const over3 = over((a: number) => { void a; }, true);
export const ctlPlain = plain(function ctlPlainFn(a: number) { return a; });
export const ctlCallable = plainCallable(function ctlCallableFn(a: number) { return a; });

// ---- not collected: no function in place as the first argument of a call on the spine
export const notWrapped = memo(memoNamed);
export const second = Effect.fn("z")(function* () { return 3; }).length;

// ---- uses: what the checker says a call of the holder reaches
memoNamed(1);
memoArrow(1);
useCb(1);
deb("a", 1);
effFn("a");
curried("a", 1);
ctlPlain(1);
ctlCallable(1);
stop();
over1();
