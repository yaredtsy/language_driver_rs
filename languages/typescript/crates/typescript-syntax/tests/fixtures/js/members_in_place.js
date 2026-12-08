function returned() { return { load: () => { a(); } }; }
const concise = () => ({ inc: () => { a(); } });
function argument() { run({ onDone: () => { a(); } }); }
