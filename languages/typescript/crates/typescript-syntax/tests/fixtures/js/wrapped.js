// W1 in a .js file: a name bound by `const { wrap } = require(...)` is bound at the top (a destructured name counts).
const { wrap } = require("lib");

const t = wrap(() => {
  run();
});

exports.u = wrap(() => {
  run();
});
