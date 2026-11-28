export {};
function base() {}
function sub() {}
function made() {}
class Base { m() { base(); } static make() { made(); } }
class Sub extends Base { m() { super.m(); sub(); } }
function main() { new Sub().m(); Base.make(); }
