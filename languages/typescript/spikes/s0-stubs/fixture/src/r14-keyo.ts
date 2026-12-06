// the key of r14-members.ts whose only bind is in another file (r14-other-bind.ts)
import { mkSvc } from "lib/Svc";
export interface ApiO { helper(): void }
export class KeyO extends mkSvc<ApiO>("O") {}
