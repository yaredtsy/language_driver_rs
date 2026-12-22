import { y } from "./b";
function x1() {}
export function work() {
    x1();
}
export const x: () => void = y ?? work;
