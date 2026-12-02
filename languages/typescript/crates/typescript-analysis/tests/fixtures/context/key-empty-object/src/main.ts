function report(out: { errors?: string[] } | undefined) { out?.errors?.push("x"); }
function main(u: any, flag: boolean) { report({ errors: [] }); report({ errors: flag ? u : undefined }); report(u); }
