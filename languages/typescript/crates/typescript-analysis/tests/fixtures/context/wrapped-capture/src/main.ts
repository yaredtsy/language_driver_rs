declare function wrap<A extends unknown[], R>(f: (...a: A) => R): (...a: A) => R;
declare function register(f: unknown): void;
interface Client {
    send(): void;
}
class Real implements Client {
    send() {}
}
function start(client: Client) {
    const record = wrap(() => {
        client.send();
    });
    register(record);
}
function main() {
    start(new Real());
}
