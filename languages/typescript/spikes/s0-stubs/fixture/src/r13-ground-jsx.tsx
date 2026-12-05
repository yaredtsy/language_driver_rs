// Spike 5, JSX. EXPECT one open site: `<props.Icon />` origin parameter (leftmost name `props`).
// The `<Local />` element resolves to a function with a body: resolved, not printed.
function Local() { return null; }
function Outer(props: { Icon: () => null }) {
  return <props.Icon />;
}
<Local />;
