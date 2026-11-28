export {};
function up() {}
function down() {}
abstract class Job { run() { this.step(); } abstract step(): void; }
class Upload extends Job { step() { up(); } }
class Download extends Job { step() { down(); } }
function main() { new Upload().run(); new Download().run(); }
