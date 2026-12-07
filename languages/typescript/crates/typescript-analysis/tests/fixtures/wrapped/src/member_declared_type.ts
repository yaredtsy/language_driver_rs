// Row `member-declared-type`: a call through a declared interface member stays unresolved; W1c does not claim it (S4 does).
declare function a(): void;

interface Loader {
  load(): void;
}

function makeL(): Loader {
  return {
    load: () => {
      a();
    },
  };
}

export function caller() {
  makeL().load();
}
