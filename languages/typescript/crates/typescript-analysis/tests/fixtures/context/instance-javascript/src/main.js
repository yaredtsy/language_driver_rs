function encode() {}
class JsonWriter { write() { encode(); } }
function emit(w) { w.write(); }
function main() { emit(new JsonWriter()); }
