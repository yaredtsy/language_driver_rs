// return-hook: a custom hook, the returned function carries what it captured (policy.md row `return-hook`)
declare function flush(): void;
type Saver = { save: () => void };
function useSaver(onDone: () => void): Saver {
    const save = () => {
        onDone();
    };
    return { save };
}
function done() {
    flush();
}
function main() {
    const { save } = useSaver(done);
    save();
}
