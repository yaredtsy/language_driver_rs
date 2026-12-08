// Row `member-call` (D87, D21 (6)): a call the engine resolves to a member written in place reaches it.
declare function a(): void;

function makeA() {
  return {
    load: () => {
      a();
    },
  };
}

export function caller() {
  makeA().load();
}
