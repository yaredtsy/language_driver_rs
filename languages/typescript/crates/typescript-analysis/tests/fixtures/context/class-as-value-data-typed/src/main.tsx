function encode() {}
class JsonWriter { constructor() { encode(); } }
function build(C: string) { return new (C as any)(); }
function main() { build(JsonWriter as any); }
