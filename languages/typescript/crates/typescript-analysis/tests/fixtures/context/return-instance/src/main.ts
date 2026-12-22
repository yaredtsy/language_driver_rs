// return-instance: a call's value is what the callee returns (policy.md row `return-instance`)
interface Writer {
    write(): void;
}
class Csv implements Writer {
    write() {
        join();
    }
}
class Json implements Writer {
    write() {
        encode();
    }
}
declare function join(): void;
declare function encode(): void;
function pick(): Writer {
    return new Csv();
}
function main() {
    pick().write();
}
