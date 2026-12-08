import { forwardRef } from "react";

function Field(props: { name: string }, ref: { current: unknown }) {
  return props.name;
}

const FieldWithRef = forwardRef(Field);

export const view = <FieldWithRef name="a" />;
