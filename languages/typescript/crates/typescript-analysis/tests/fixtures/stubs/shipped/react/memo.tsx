import { memo } from "react";

function Label(props: { text: string }) {
  return props.text;
}

const MemoLabel = memo(Label);

export const view = <MemoLabel text="a" />;
