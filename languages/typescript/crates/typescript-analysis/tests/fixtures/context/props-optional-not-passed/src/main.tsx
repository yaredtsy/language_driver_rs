function close() {}
function Dialog(props: { onClose: () => void; onOpen?: () => void }) { props.onClose(); props.onOpen?.(); return null; }
function main() { return <Dialog onClose={close} />; }
