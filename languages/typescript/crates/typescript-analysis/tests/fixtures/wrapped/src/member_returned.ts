// Row `member-returned` (D87 (2)): an arrow of a literal a function gives back is a def; one that does nothing is not.
declare function a(): void;
declare function b(): void;

export function make() {
  return {
    load: () => {
      a();
    },
    nested: {
      deep: () => {
        b();
      },
    },
    get: () => 1,
  };
}

export const makeSet = () => ({
  inc: () => {
    a();
  },
});
