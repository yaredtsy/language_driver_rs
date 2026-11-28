export {};
function base() {}
function sub() {}
class Base { constructor() { this.setup(); } setup() { base(); } }
class Sub extends Base { constructor() { super(); } setup() { sub(); } }
function main() { new Sub(); }
