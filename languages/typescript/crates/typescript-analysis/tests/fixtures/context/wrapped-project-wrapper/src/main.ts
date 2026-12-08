declare function check(req: string): void;
declare function audit(req: string): void;
function withAuth(handler: (req: string) => void): (req: string) => void {
    return (req) => {
        check(req);
        handler(req);
    };
}
function routes() {
    const GET = withAuth((req) => {
        audit(req);
    });
    return GET;
}
