import { x } from "./a";
function y1() {}
export function other() {
    y1();
}
export const y: () => void = x ?? other;
