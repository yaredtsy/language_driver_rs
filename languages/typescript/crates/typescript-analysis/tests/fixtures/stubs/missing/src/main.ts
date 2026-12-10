import { build, configure, datum, hidden, ident, open, register, Svc, written } from "pkg";
import { make } from "other";

function named() {}

configure(() => {}, {});
configure(() => {}, {});
register(named);
build(1)();
open(1).close();
written(() => {});
ident(() => {});
datum(1);
Svc.of(() => {});
hidden(() => {});
make().run(() => {});
