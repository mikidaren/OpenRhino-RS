const path=require('node:path');if(!globalThis.crypto)globalThis.crypto=require('node:crypto').webcrypto;process.stdout.write(Buffer.from(require(path.resolve(process.argv[2])).run()));
