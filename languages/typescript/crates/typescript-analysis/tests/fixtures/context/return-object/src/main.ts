// return-object: a callee that returns an object of its local functions (policy.md row `return-object`)
declare function store(): void;
type Api = { save: () => void };
function makeApi(): Api {
    const save = () => {
        store();
    };
    return { save };
}
function main() {
    const api = makeApi();
    api.save();
}
