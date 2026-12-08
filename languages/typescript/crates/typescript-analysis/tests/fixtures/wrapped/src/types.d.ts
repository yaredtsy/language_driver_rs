// The JSX names `fwd.tsx` and `wrapkit`'s `forwardRef` use: no React in this project.
declare namespace JSX {
  interface Element {}
  interface IntrinsicElements {
    [name: string]: any;
  }
}
