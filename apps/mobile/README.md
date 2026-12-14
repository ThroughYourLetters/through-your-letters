# Mobile wrapper

Capacitor uses the web application built in `apps/web/dist`. Run
`pnpm --filter @ttl/web build` before syncing native projects.

`pnpm --filter @ttl/mobile type-check` checks the Capacitor configuration.
`pnpm --filter @ttl/mobile check:dependencies` tests template extraction.

A native release also needs a platform build, signing and a device test of
camera access, location permissions and offline upload replay. The repository
contains platform manifests. A web build alone cannot establish device support.
