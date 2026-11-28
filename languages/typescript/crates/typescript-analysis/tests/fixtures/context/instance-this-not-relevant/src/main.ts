export {};
function log() {}
class Job { run() { log(); } }
class Upload extends Job {}
class Download extends Job {}
function main() { new Upload().run(); new Download().run(); }
