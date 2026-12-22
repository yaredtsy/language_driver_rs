// `make` is read for its value by `main`, so a request at depth 1 walks its body and does not draw it: its `later()` is not an edge of that graph.
declare const later: () => void;

function work(): void {}

function make(): () => void {
    later();
    return work;
}

export function main(): void {
    const made = make();
    made();
}
