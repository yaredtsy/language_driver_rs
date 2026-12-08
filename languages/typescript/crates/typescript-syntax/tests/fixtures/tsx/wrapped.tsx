// W1 in a .tsx file: JSX is a call, `lazy(() => import(...))` is a call (so `Page` is a def), `React.forwardRef` is a callee with a namespace first.
import * as React from "react";
import { forwardRef, lazy, memo } from "react";

const Fwd = forwardRef((props: { n: number }, ref) => <div />);
const Page = lazy(() => import("./Page"));
const Qualified = React.forwardRef((props: {}, ref) => <span />);
// no element and no call: a scope, not a def
const Plain = memo(() => 1);

function Panel() {
  const Row = memo(() => <li />);
  return <Row />;
}
